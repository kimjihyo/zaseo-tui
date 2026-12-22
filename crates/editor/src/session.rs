use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command as Process, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use rmpv::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::grid::{CursorShape, GridChange};
use crate::outbox::{Kind, Outbox};
use crate::value::{field, flag, line, map, size, text};
use crate::{
    Command, CommentMark, DiffBuffer, Direction, Event, LineKind, Place, PlaceList, Position,
};

const MINIMUM_VERSION: (u32, u32) = (0, 13);

const REQUEST: u64 = 0;
const RESPONSE: u64 = 1;
const NOTIFICATION: u64 = 2;

const SYMBOLS: &str = "symbols";
const WORKSPACE_SYMBOLS: &str = "workspace_symbols";
const PROBLEMS: &str = "problems";
const REFERENCES: &str = "references";

/// Neovim answers requests while it is still loading its configuration.
const ANNOUNCE_READY: &str = "autocmd VimEnter * call rpcnotify(1, 'zaseo', 'ready')";

#[derive(Debug, Clone)]
pub struct Options {
    pub program: String,
    /// Where [`crate::install_config`] wrote the bundled configuration.
    pub config: PathBuf,
    pub root: PathBuf,
    /// Language servers and parsers that `script/setup` installed.
    pub tools: PathBuf,
    /// Whether to start language servers.
    pub has_language_servers: bool,
    pub width: u16,
    pub height: u16,
    pub environment: Vec<(String, String)>,
}

/// Which command a response answers.
#[derive(Debug, Clone, Copy)]
enum Question {
    Nothing,
    Move(Direction),
    Selection,
}

type Questions = Arc<Mutex<HashMap<u64, Question>>>;

/// One Neovim process. It ends when this is dropped.
#[derive(Debug)]
pub struct Session {
    child: Child,
    outgoing: Sender<Value>,
    questions: Questions,
    outbox: Outbox,
    next_id: u64,
}

impl Session {
    pub fn start(options: &Options) -> Result<(Self, UnboundedReceiver<Event>)> {
        let mut child = Process::new(&options.program)
            .args(["--embed", "-n", "-u"])
            .arg(options.config.join("init.lua"))
            .args(["--cmd", ANNOUNCE_READY])
            .current_dir(&options.root)
            .env("NVIM_APPNAME", "zaseo/nvim")
            .env("ZASEO_CONFIG", &options.config)
            .env("ZASEO_TOOLS", &options.tools)
            .env(
                "ZASEO_LSP",
                if options.has_language_servers {
                    "1"
                } else {
                    "0"
                },
            )
            .envs(options.environment.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("starting {}", options.program))?;
        let stdin = child.stdin.take().context("opening Neovim's input")?;
        let stdout = child.stdout.take().context("opening Neovim's output")?;
        let (outgoing, to_write) = channel();
        let (events, receiver) = unbounded_channel();
        let questions = Questions::default();
        let outbox = Outbox::new(outgoing.clone());
        std::thread::spawn(move || write_messages(stdin, &to_write));
        let reader = Reader {
            events,
            questions: questions.clone(),
            outbox: outbox.clone(),
            changes: Vec::new(),
            shapes: Vec::new(),
        };
        std::thread::spawn(move || reader.run(stdout));
        let mut session = Self {
            child,
            outgoing,
            questions,
            outbox,
            next_id: 0,
        };
        session.request(
            "nvim_ui_attach",
            vec![
                options.width.max(1).into(),
                options.height.max(1).into(),
                map([("rgb", true.into()), ("ext_linegrid", true.into())]),
            ],
        );
        Ok((session, receiver))
    }

    /// Sends keys in Neovim's notation, like `<C-w>`.
    pub fn input(&mut self, keys: &str) {
        self.post(Kind::Input, "nvim_input", vec![keys.into()]);
    }

    pub fn paste(&mut self, text: &str) {
        let arguments = vec![text.into(), true.into(), (-1).into()];
        self.post(Kind::Input, "nvim_paste", arguments);
    }

    /// `button` is `left`, `right`, `middle` or `wheel`; `action` is `press`,
    /// `drag`, `release`, or a direction for the wheel.
    pub fn mouse(&mut self, button: &str, action: &str, row: u16, column: u16) {
        let arguments = vec![
            button.into(),
            action.into(),
            "".into(),
            0.into(),
            row.into(),
            column.into(),
        ];
        self.post(Kind::Input, "nvim_input_mouse", arguments);
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.request(
            "nvim_ui_try_resize",
            vec![width.max(1).into(), height.max(1).into()],
        );
    }

    pub fn run(&mut self, command: Command) {
        match command {
            Command::Open {
                path,
                position,
                is_preview,
            } => self.switch(
                "open",
                vec![path.into(), position_value(position), is_preview.into()],
                Question::Nothing,
            ),
            Command::ShowDiff { diff, is_preview } => self.switch(
                "show_diff",
                vec![diff_value(diff), is_preview.into()],
                Question::Nothing,
            ),
            Command::UpdateDiff(diff) => {
                self.call("update_diff", vec![diff_value(diff)], Question::Nothing);
            }
            Command::Move(direction) => {
                let key = match direction {
                    Direction::Left => "h",
                    Direction::Down => "j",
                    Direction::Up => "k",
                    Direction::Right => "l",
                };
                self.switch("move", vec![key.into()], Question::Move(direction));
            }
            Command::AskSelection => self.call("selection", Vec::new(), Question::Selection),
            Command::ShowComments(marks) => {
                let marks = marks.into_iter().map(comment_value).collect();
                self.call(
                    "show_comments",
                    vec![Value::Array(marks)],
                    Question::Nothing,
                );
            }
            Command::Refresh => self.call("refresh", Vec::new(), Question::Nothing),
            Command::GoTo(position) => self.switch(
                "go_to",
                vec![position_value(Some(position))],
                Question::Nothing,
            ),
            Command::SaveAs(path) => self.switch("save_as", vec![path.into()], Question::Nothing),
            Command::List(list) => {
                let (kind, query) = match list {
                    PlaceList::Symbols => (SYMBOLS, String::new()),
                    PlaceList::WorkspaceSymbols { query } => (WORKSPACE_SYMBOLS, query),
                    PlaceList::Problems => (PROBLEMS, String::new()),
                    PlaceList::References => (REFERENCES, String::new()),
                };
                let arguments = vec![kind.into(), query.into()];
                self.call("list_places", arguments, Question::Nothing);
            }
            Command::Run(name) => {
                let keys = format!("<Cmd>lua require('zaseo.commands').run('{name}')<CR>");
                self.post(Kind::Request, "nvim_input", vec![keys.into()]);
            }
        }
    }

    fn call(&mut self, function: &str, arguments: Vec<Value>, question: Question) {
        self.call_as(Kind::Request, function, arguments, question);
    }

    /// Calls what changes the file or window that keys go to.
    fn switch(&mut self, function: &str, arguments: Vec<Value>, question: Question) {
        self.call_as(Kind::Switch, function, arguments, question);
    }

    fn call_as(&mut self, kind: Kind, function: &str, arguments: Vec<Value>, question: Question) {
        let code = format!("return require('zaseo.bridge').{function}(...)");
        let arguments = vec![code.into(), Value::Array(arguments)];
        let (id, message) = self.message("nvim_exec_lua", arguments, question);
        self.outbox.send(id, kind, message);
    }

    fn post(&mut self, kind: Kind, method: &str, arguments: Vec<Value>) {
        let (id, message) = self.message(method, arguments, Question::Nothing);
        self.outbox.send(id, kind, message);
    }

    /// Sends what has nothing to do with the order of the rest.
    fn request(&mut self, method: &str, arguments: Vec<Value>) {
        let (_, message) = self.message(method, arguments, Question::Nothing);
        // The writer is gone only once Neovim exited, which has its own event.
        self.outgoing.send(message).ok();
    }

    fn message(&mut self, method: &str, arguments: Vec<Value>, question: Question) -> (u64, Value) {
        let id = self.next_id;
        self.next_id += 1;
        self.questions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, question);
        let message = vec![
            REQUEST.into(),
            id.into(),
            method.into(),
            Value::Array(arguments),
        ];
        (id, Value::Array(message))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn position_value(position: Option<Position>) -> Value {
    position.map_or(Value::Nil, |position| {
        map([
            ("line", position.line.into()),
            ("column", position.column.into()),
        ])
    })
}

fn diff_value(diff: DiffBuffer) -> Value {
    let lines = diff
        .lines
        .into_iter()
        .map(|line| {
            let kind = match line.kind {
                LineKind::Context => "context",
                LineKind::Added => "added",
                LineKind::Removed => "removed",
                LineKind::Gap => "gap",
            };
            map([
                ("kind", kind.into()),
                ("line", line.file_line.into()),
                ("text", line.text.into()),
            ])
        })
        .collect();
    map([
        ("key", diff.key.into()),
        ("title", diff.title.into()),
        ("path", diff.path.into()),
        ("lines", Value::Array(lines)),
    ])
}

fn comment_value(mark: CommentMark) -> Value {
    map([
        ("path", mark.path.into()),
        ("line", mark.line.into()),
        ("text", mark.text.into()),
    ])
}

fn write_messages(stdin: ChildStdin, messages: &Receiver<Value>) {
    let mut stdin = BufWriter::new(stdin);
    for message in messages {
        let is_written =
            rmpv::encode::write_value(&mut stdin, &message).is_ok() && stdin.flush().is_ok();
        if !is_written {
            break;
        }
    }
}

struct Reader {
    events: UnboundedSender<Event>,
    questions: Questions,
    outbox: Outbox,
    /// Held back until Neovim says the screen is consistent.
    changes: Vec<GridChange>,
    shapes: Vec<CursorShape>,
}

impl Reader {
    fn run(mut self, stdout: ChildStdout) {
        let mut stdout = BufReader::new(stdout);
        while let Ok(message) = rmpv::decode::read_value(&mut stdout) {
            self.read(&message);
        }
        self.send(Event::Exited);
    }

    fn send(&self, event: Event) {
        self.events.send(event).ok();
    }

    fn read(&mut self, message: &Value) {
        let parts = message.as_array().map(Vec::as_slice).unwrap_or_default();
        match parts {
            [kind, id, error, result] if kind.as_u64() == Some(RESPONSE) => {
                self.read_response(id.as_u64(), error, result);
            }
            [kind, name, arguments] if kind.as_u64() == Some(NOTIFICATION) => {
                let arguments = arguments.as_array().map(Vec::as_slice).unwrap_or_default();
                match name.as_str() {
                    Some("redraw") => self.redraw(arguments),
                    Some("zaseo") => self.notify(arguments),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn redraw(&mut self, entries: &[Value]) {
        for entry in entries {
            let name = entry.as_array().and_then(|entry| text(entry.first()));
            if name == Some("flush") {
                let changes = std::mem::take(&mut self.changes);
                self.send(Event::Redraw(changes));
            } else {
                GridChange::parse(entry, &mut self.changes, &mut self.shapes);
            }
        }
    }

    fn read_response(&self, id: Option<u64>, error: &Value, result: &Value) {
        if let Some(id) = id {
            self.outbox.answered(id);
        }
        let question = id.and_then(|id| {
            self.questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id)
        });
        if !error.is_nil() {
            let message = error
                .as_array()
                .and_then(|error| text(error.get(1)))
                .unwrap_or("Neovim couldn't do that");
            self.send(Event::Failed(first_line(message)));
            return;
        }
        match question {
            Some(Question::Move(direction)) => self.send(Event::Moved {
                direction,
                did_move: result.as_bool().unwrap_or(false),
            }),
            Some(Question::Selection) => self.send(selection(result)),
            Some(Question::Nothing) | None => {}
        }
    }

    fn notify(&self, arguments: &[Value]) {
        let details = arguments.get(1).unwrap_or(&Value::Nil);
        let event = match text(arguments.first()) {
            Some("active_file") => Event::ActiveFile {
                path: text(field(details, "path")).map(str::to_string),
                open_count: size(field(details, "open_count")),
            },
            Some("unsaved") => Event::UnsavedCount(size(field(details, "count"))),
            Some("saved") => Event::Saved,
            Some("activity") => Event::Activity(text(field(details, "text")).map(str::to_string)),
            Some("unnamed") => Event::NameNeeded,
            Some("places") => match places(details) {
                Some(event) => event,
                None => return,
            },
            Some("ready") => return self.outbox.became_ready(),
            Some("failed") => Event::Failed(first_line(
                text(field(details, "message")).unwrap_or_default(),
            )),
            _ => return,
        };
        self.send(event);
    }
}

fn selection(result: &Value) -> Event {
    match text(field(result, "path")) {
        Some(path) if !flag(result, "is_scratch") => Event::Selection {
            path: path.to_string(),
            first_line: line(field(result, "first_line")),
            last_line: line(field(result, "last_line")),
        },
        _ => Event::NoSelection,
    }
}

fn places(details: &Value) -> Option<Event> {
    let list = match text(field(details, "kind"))? {
        SYMBOLS => PlaceList::Symbols,
        WORKSPACE_SYMBOLS => PlaceList::WorkspaceSymbols {
            query: text(field(details, "query"))?.to_string(),
        },
        PROBLEMS => PlaceList::Problems,
        REFERENCES => PlaceList::References,
        _ => return None,
    };
    let places = field(details, "places").and_then(Value::as_array);
    let places = places.into_iter().flatten().filter_map(place).collect();
    Some(Event::Places { list, places })
}

fn place(value: &Value) -> Option<Place> {
    let string = |name| text(field(value, name)).map(str::to_string);
    Some(Place {
        name: string("name")?,
        detail: string("detail")?,
        path: string("path")?,
        position: Position {
            line: line(field(value, "line")),
            column: line(field(value, "column")),
        },
    })
}

fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().to_string()
}

/// Whether a Neovim new enough for the bundled configuration is installed.
pub fn check_program(program: &str) -> Result<()> {
    let output = Process::new(program)
        .arg("--version")
        .output()
        .with_context(|| format!("`{program}` isn't installed; run script/setup"))?;
    let version = String::from_utf8_lossy(&output.stdout);
    let is_supported = parse_version(&version).is_some_and(|version| version >= MINIMUM_VERSION);
    anyhow::ensure!(is_supported, "zaseo needs Neovim 0.13 or newer");
    Ok(())
}

fn parse_version(output: &str) -> Option<(u32, u32)> {
    let version = output.lines().next()?.strip_prefix("NVIM v")?;
    let mut parts = version.split(['.', '-']);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(
            parse_version(
                "NVIM v0.13.0
Build"
            ),
            Some((0, 13))
        );
        assert_eq!(parse_version("NVIM v0.12.0-dev-12+g"), Some((0, 12)));
        assert_eq!(parse_version("vim"), None);
    }
}
