//! Drives a real Neovim with the bundled configuration.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::Path;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use zaseo_editor::{
    Command, CommentMark, DiffBuffer, DiffLine, Direction, Event, Grid, LineKind, Options,
    PlaceList, Position, Session, install_config,
};

const TIMEOUT: Duration = Duration::from_secs(5);

struct Editor {
    session: Session,
    events: UnboundedReceiver<Event>,
    grid: Grid,
    directory: tempfile::TempDir,
}

impl Editor {
    fn start(files: &[(&str, &str)]) -> Self {
        Self::start_with(files, &[])
    }

    /// Also takes files for beside the root, where the user's own setup is.
    fn start_with(files: &[(&str, &str)], beside: &[(&str, &str)]) -> Self {
        let directory = tempfile::tempdir().unwrap();
        for (name, content) in beside {
            let path = directory.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let root = directory.path().join("root");
        std::fs::create_dir(&root).unwrap();
        for (name, content) in files {
            std::fs::write(root.join(name), content).unwrap();
        }
        let config = directory.path().join("config");
        install_config(&config).unwrap();
        let environment = ["CONFIG", "DATA", "STATE", "CACHE"]
            .map(|kind| {
                let home = directory.path().join(kind).display().to_string();
                (format!("XDG_{kind}_HOME"), home)
            })
            .to_vec();
        let (session, events) = Session::start(&Options {
            program: "nvim".into(),
            config,
            root,
            tools: directory.path().join("tools"),
            has_language_servers: false,
            width: 60,
            height: 12,
            environment,
        })
        .unwrap();
        Self {
            session,
            events,
            grid: Grid::default(),
            directory,
        }
    }

    fn root(&self) -> std::path::PathBuf {
        self.directory.path().join("root")
    }

    async fn next_matching<T>(&mut self, find: impl Fn(&Event, &Grid) -> Option<T>) -> T {
        let search = async {
            loop {
                let event = self.events.recv().await.expect("Neovim is still running");
                assert!(!matches!(event, Event::Failed(_)), "{event:?}");
                if let Event::Redraw(changes) = &event {
                    for change in changes.clone() {
                        self.grid.apply(change);
                    }
                }
                if let Some(found) = find(&event, &self.grid) {
                    return found;
                }
            }
        };
        let result = tokio::time::timeout(TIMEOUT, search).await;
        result.unwrap_or_else(|_| panic!("timed out; the screen shows:\n{}", self.grid.text()))
    }

    async fn sees(&mut self, text: &str) {
        if !self.grid.text().contains(text) {
            self.next_matching(|_, grid| grid.text().contains(text).then_some(()))
                .await;
        }
    }

    async fn no_longer_sees(&mut self, text: &str) {
        if self.grid.text().contains(text) {
            self.next_matching(|_, grid| (!grid.text().contains(text)).then_some(()))
                .await;
        }
    }

    async fn selection(&mut self) -> Option<(String, u32, u32)> {
        self.session.run(Command::AskSelection);
        self.next_matching(|event, _| match event {
            Event::Selection {
                path,
                first_line,
                last_line,
            } => Some(Some((path.clone(), *first_line, *last_line))),
            Event::NoSelection => Some(None),
            _ => None,
        })
        .await
    }

    /// Runs a command written `@name`, or types keys.
    fn press(&mut self, step: &'static str) {
        match step.strip_prefix('@') {
            Some(name) => self.session.run(Command::Run(name)),
            None => self.session.input(step),
        }
    }

    fn open(&mut self, path: &str, position: Option<Position>, is_preview: bool) {
        self.session.run(Command::Open {
            path: path.into(),
            position,
            is_preview,
        });
    }
}

fn diff() -> DiffBuffer {
    let line = |kind, file_line, text: &str| DiffLine {
        kind,
        file_line,
        text: text.into(),
    };
    DiffBuffer {
        key: "worktree/a.txt".into(),
        title: "a.txt (diff)".into(),
        path: "a.txt".into(),
        lines: vec![
            line(LineKind::Context, 1, "one"),
            line(LineKind::Removed, 2, "before"),
            line(LineKind::Added, 2, "after"),
            line(LineKind::Gap, 9, ""),
            line(LineKind::Added, 9, "last"),
        ],
    }
}

#[tokio::test]
async fn keys_typed_right_after_opening_a_file_go_to_it() {
    let mut editor = Editor::start(&[("a.txt", "alpha\n"), ("b.txt", "beta\ngamma\n")]);
    editor.open("a.txt", None, false);
    editor.sees("alpha").await;
    // Meanwhile the next requests pile up.
    editor.session.input(":lua vim.uv.sleep(300)<CR>");
    editor.open("b.txt", None, false);
    editor.session.input("dd:w<CR>");
    editor
        .next_matching(|event, _| matches!(event, Event::Saved).then_some(()))
        .await;
    let read = |name: &str| std::fs::read_to_string(editor.root().join(name)).unwrap();
    assert_eq!(
        (read("a.txt"), read("b.txt")),
        ("alpha\n".into(), "gamma\n".into())
    );
}

#[tokio::test]
async fn it_edits_and_saves_a_file() {
    let mut editor = Editor::start(&[("a.txt", "one\ntwo\n")]);
    editor.open("a.txt", Some(Position { line: 2, column: 1 }), false);
    editor.sees("two").await;
    editor.session.input("A!jk:w<CR>");
    editor
        .next_matching(|event, _| matches!(event, Event::Saved).then_some(()))
        .await;
    let saved = std::fs::read_to_string(editor.root().join("a.txt")).unwrap();
    assert_eq!(saved, "one\ntwo!\n");
}

#[tokio::test]
async fn unsaved_files_are_counted_and_keys_in_hangul_still_work() {
    let mut editor = Editor::start(&[("a.txt", "one\ntwo\n")]);
    editor.open("a.txt", None, false);
    editor.sees("two").await;
    editor.session.input("ㅓㅇㅇ");
    let count = editor
        .next_matching(|event, _| match event {
            Event::UnsavedCount(count) => Some(*count),
            _ => None,
        })
        .await;
    assert_eq!(count, 1);
    editor.no_longer_sees("two").await;
}

#[tokio::test]
async fn a_preview_gives_way_to_the_next_until_it_is_kept() {
    let mut editor = Editor::start(&[("a.txt", "aa\n"), ("b.txt", "bb\n"), ("c.txt", "cc\n")]);
    editor.open("a.txt", None, true);
    editor.sees("a.txt").await;
    editor.no_longer_sees("untitled").await;
    editor.open("b.txt", None, true);
    editor.sees("b.txt").await;
    editor.no_longer_sees(" a.txt").await;
    editor.open("b.txt", None, false);
    editor.open("c.txt", None, true);
    editor.sees("c.txt").await;
    editor.sees("b.txt").await;
    editor.session.input("<Tab>");
    editor.sees("bb").await;
}

#[tokio::test]
async fn a_diff_leads_to_the_line_it_shows() {
    let mut editor = Editor::start(&[("a.txt", "one\nafter\n3\n4\n5\n6\n7\n8\nlast\n")]);
    editor.session.run(Command::ShowDiff {
        diff: diff(),
        is_preview: true,
    });
    editor.sees("before").await;
    assert_eq!(editor.selection().await, Some(("a.txt".into(), 2, 2)));
    editor.session.input("]c");
    assert_eq!(editor.selection().await, Some(("a.txt".into(), 9, 9)));
    editor.session.input("<CR>");
    editor.sees("8").await;
    assert_eq!(editor.selection().await, Some(("a.txt".into(), 9, 9)));
}

#[tokio::test]
async fn an_open_diff_updates_in_place_and_a_closed_one_stays_closed() {
    let mut editor = Editor::start(&[("a.txt", "one\n")]);
    let updated = |text: &str| {
        let mut updated = diff();
        for line in &mut updated.lines {
            line.text = text.to_string();
        }
        Command::UpdateDiff(updated)
    };
    editor.session.run(updated("too early"));
    editor.session.run(Command::ShowDiff {
        diff: diff(),
        is_preview: true,
    });
    editor.sees("before").await;
    editor.session.run(updated("fresh"));
    editor.sees("fresh").await;
    editor.no_longer_sees("before").await;
}

#[tokio::test]
async fn a_visual_selection_gives_its_lines_in_order() {
    let mut editor = Editor::start(&[("a.txt", "one\ntwo\nthree\n")]);
    assert_eq!(editor.selection().await, None);
    editor.open("a.txt", Some(Position { line: 3, column: 1 }), false);
    editor.sees("three").await;
    editor.session.input("Vk");
    assert_eq!(editor.selection().await, Some(("a.txt".into(), 2, 3)));
}

#[tokio::test]
async fn moving_past_the_last_split_says_so() {
    let mut editor = Editor::start(&[]);
    editor.session.input(":vsplit<CR>");
    let mut answers = Vec::new();
    for direction in [Direction::Right, Direction::Left, Direction::Left] {
        editor.session.run(Command::Move(direction));
        let answer = editor
            .next_matching(|event, _| match event {
                Event::Moved { did_move, .. } => Some(*did_move),
                _ => None,
            })
            .await;
        answers.push(answer);
    }
    assert_eq!(answers, [false, true, false]);
}

#[tokio::test]
async fn comments_show_beside_their_lines() {
    let mut editor = Editor::start(&[("a.txt", "one\ntwo\n")]);
    editor.open("a.txt", None, false);
    editor.sees("two").await;
    editor.session.run(Command::ShowComments(vec![CommentMark {
        path: "a.txt".into(),
        line: 1,
        text: "please rename".into(),
    }]));
    editor.sees("please rename").await;
    editor.session.run(Command::ShowComments(Vec::new()));
    editor.no_longer_sees("please rename").await;
}

#[tokio::test]
async fn a_file_changed_on_disk_is_reloaded() {
    let mut editor = Editor::start(&[("a.txt", "before\n")]);
    editor.open("a.txt", None, false);
    editor.sees("before").await;
    write_later(&editor.root().join("a.txt"), "changed on disk\n");
    editor.session.run(Command::Refresh);
    editor.sees("changed on disk").await;
}

/// Neovim compares modification times to the second on some file systems.
fn write_later(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(later).unwrap();
}

#[tokio::test]
async fn what_the_editor_waits_for_is_told_until_it_is_over() {
    let mut editor = Editor::start(&[]);
    editor
        .session
        .input(":lua Finish = require('zaseo.activity').begin('Finding')<CR>:sleep 1m<CR>");
    let activity = |event: &Event, _: &Grid| match event {
        Event::Activity(activity) => Some(activity.clone()),
        _ => None,
    };
    let shown = editor.next_matching(activity).await;
    assert_eq!(shown.as_deref(), Some("Finding"));
    editor.session.input(":lua Finish()<CR>");
    assert_eq!(editor.next_matching(activity).await, None);
}

#[tokio::test]
async fn quitting_is_reported() {
    let mut editor = Editor::start(&[]);
    editor.session.input(":qa!<CR>");
    editor
        .next_matching(|event, _| matches!(event, Event::Exited).then_some(()))
        .await;
}

/// What keys and commands, as in `@save`, make of a file.
const EDITS: &[(&str, &str, &[&str], &str)] = &[
    (
        "delete a line",
        "a\nb\nc\n",
        &["j", "@delete_line"],
        "a\nc\n",
    ),
    (
        "delete selected lines",
        "a\nb\nc\n",
        &["Vj", "@delete_line"],
        "c\n",
    ),
    (
        "delete while typing",
        "a\nb\n",
        &["i", "@delete_line", "x"],
        "xb\n",
    ),
    (
        "move down",
        "a\nb\nc\n",
        &["@move_line_down", "@move_line_down"],
        "b\nc\na\n",
    ),
    (
        "move up",
        "a\nb\nc\n",
        &["G", "@move_line_up", "x"],
        "a\n\nb\n",
    ),
    (
        "stop at the edge",
        "a\nb\n",
        &["@move_line_up", "x"],
        "\nb\n",
    ),
    (
        "move a selection",
        "a\nb\nc\n",
        &["Vj", "@move_line_down", "d"],
        "c\n",
    ),
    (
        "copy down",
        "a\nb\n",
        &["@copy_line_down", "Ax"],
        "a\nax\nb\n",
    ),
    ("copy up", "a\nb\n", &["@copy_line_up", "Ax"], "ax\na\nb\n"),
    (
        "insert below",
        "ab\nc\n",
        &["i", "@insert_line_below", "x"],
        "ab\nx\nc\n",
    ),
    (
        "insert above",
        "ab\nc\n",
        &["@insert_line_above", "x"],
        "x\nab\nc\n",
    ),
    ("indent", "ab\n", &["A", "@indent", "x"], "  abx\n"),
    ("outdent", "  ab\n    c\n", &["Vj", "@outdent"], "ab\n  c\n"),
    (
        "undo while typing",
        "ab\n",
        &["A", "x", "@undo", "y"],
        "aby\n",
    ),
    ("redo", "ab\n", &["x", "@undo", "@redo"], "b\n"),
    (
        "trim",
        "a  \nb\t\n",
        &["@trim_trailing_whitespace"],
        "a\nb\n",
    ),
    ("bracket", "(a)\n", &["@go_to_bracket", "x"], "(a\n"),
    ("select everything", "a\nb\n", &["@select_all", "cx"], "x\n"),
    (
        "select lines",
        "a\nb\nc\n",
        &["@select_line", "@select_line", "d"],
        "c\n",
    ),
    (
        "change the next occurrences",
        "foo bar\nx foo\nfood\nfoo\n",
        &[
            "@add_next_occurrence",
            "@add_next_occurrence",
            "@add_next_occurrence",
            "cy",
        ],
        "y bar\nx y\nyd\nfoo\n",
    ),
    (
        "change every occurrence",
        "a/b c\na/b\nA/b\n",
        &["v2l", "@select_all_occurrences", "cy"],
        "y c\ny\nA/b\n",
    ),
    (
        "cursors below",
        "a\nb\nc\n",
        &["@add_cursor_below", "@add_cursor_below", "Ax"],
        "ax\nbx\ncx\n",
    ),
    (
        "find the next",
        "a b\na c\n",
        &["wv", "@find", "<CR>x"],
        "a \na c\n",
    ),
    (
        "find again",
        "a\nb\na\na\n",
        &["/a<CR>", "@find_next", "x"],
        "a\nb\na\n\n",
    ),
    (
        "find backwards",
        "a\nb\na\na\n",
        &["/a<CR>", "@find_previous", "x"],
        "\nb\na\na\n",
    ),
    (
        "replace",
        "foo foo\nfoo\n",
        &["@replace", "x<CR>ay"],
        "x x\nx\n",
    ),
    ("shift selects", "abc\n", &["i<S-Right>", "cx"], "xc\n"),
    (
        "mac keys",
        "one two\n",
        &["A<M-BS>x<D-Left>y<D-Right>z"],
        "yone xz\n",
    ),
    (
        "select to the end",
        "one two\n",
        &["w<S-D-Right>d"],
        "one \n",
    ),
    ("cmd keys type nothing", "a\n", &["A<D-y><D-k>b"], "ab\n"),
];

#[tokio::test]
async fn commands_edit_in_every_mode() {
    let mut editor = Editor::start(&[]);
    let mut wrong = Vec::new();
    for (index, (name, before, steps, after)) in EDITS.iter().enumerate() {
        let file = format!("{index}.txt");
        let path = editor.root().join(&file);
        std::fs::write(&path, before).unwrap();
        editor.open(&file, Some(Position { line: 1, column: 1 }), false);
        editor.sees(&format!(" {file} ")).await;
        for step in *steps {
            editor.press(step);
        }
        editor.session.input("<Esc>");
        editor.press("@save");
        editor
            .next_matching(|event, _| matches!(event, Event::Saved).then_some(()))
            .await;
        let result = std::fs::read_to_string(&path).unwrap();
        if &result != after {
            wrong.push(format!("{name}: {result:?} instead of {after:?}"));
        }
        editor.press("@close_tab");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn comments_toggle_in_the_files_language() {
    let mut editor = Editor::start(&[("a.lua", "one\ntwo\n")]);
    editor.open("a.lua", None, false);
    editor.sees("two").await;
    editor.press("Vj");
    editor.press("@toggle_comment");
    editor.sees("-- two").await;
    editor.press("@toggle_comment");
    editor.sees("-- one").await;
    editor.press("k");
}

#[tokio::test]
async fn closed_tabs_come_back() {
    let mut editor = Editor::start(&[("a.txt", "aa\naaa\n"), ("b.txt", "bb\n")]);
    editor.open("a.txt", Some(Position { line: 2, column: 1 }), false);
    editor.open("b.txt", None, false);
    editor.sees("bb").await;
    editor.press("@last_used_tab");
    editor.sees("aaa").await;
    editor.press("@close_tab");
    editor.no_longer_sees("aaa").await;
    editor.press("@reopen_tab");
    editor.sees("aaa").await;
    assert_eq!(editor.selection().await, Some(("a.txt".into(), 2, 2)));
    editor.press("@close_all_tabs");
    editor.sees("untitled").await;
}

#[tokio::test]
async fn closing_a_changed_file_asks_first() {
    let mut editor = Editor::start(&[("a.txt", "aa\n"), ("b.txt", "bb\n")]);
    editor.open("a.txt", None, false);
    editor.sees("aa").await;
    editor.press("Ax<Esc>");
    editor.press("@close_tab");
    editor.sees("Save the changes to a.txt?").await;
    editor.press("c");
    editor.no_longer_sees("Save the changes").await;
    editor.sees("aax").await;
    editor.press("@close_tab");
    editor.sees("Save the changes").await;
    editor.press("s");
    editor.sees("untitled").await;
    let saved = std::fs::read_to_string(editor.root().join("a.txt")).unwrap();
    assert_eq!(saved, "aax\n");
}

#[tokio::test]
async fn a_new_file_asks_for_its_name() {
    let mut editor = Editor::start(&[]);
    editor.sees("untitled").await;
    editor.press("@new_file");
    editor.press("ihello<Esc>");
    editor.press("@save");
    editor
        .next_matching(|event, _| matches!(event, Event::NameNeeded).then_some(()))
        .await;
    editor.session.run(Command::SaveAs("new name.txt".into()));
    editor
        .next_matching(|event, _| matches!(event, Event::Saved).then_some(()))
        .await;
    editor.sees(" new name.txt ").await;
    let saved = std::fs::read_to_string(editor.root().join("new name.txt")).unwrap();
    assert_eq!(saved, "hello\n");
}

#[tokio::test]
async fn problems_are_listed_with_their_place() {
    let mut editor = Editor::start(&[("a.txt", "one\ntwo\n")]);
    editor.open("a.txt", None, false);
    editor.sees("two").await;
    editor.press(
        ":lua vim.diagnostic.set(vim.api.nvim_create_namespace('x'), 0, \
         {{lnum=1,col=1,message='bad',severity=1}})<CR>",
    );
    editor.sees("bad").await;
    editor.session.run(Command::List(PlaceList::Problems));
    let places = editor
        .next_matching(|event, _| match event {
            Event::Places { places, .. } => Some(places.clone()),
            _ => None,
        })
        .await;
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].name, "bad");
    assert_eq!(places[0].path, "a.txt");
    assert_eq!(places[0].position, Position { line: 2, column: 2 });
}

/// Answers in the editor itself. Like real servers, it only asks to be called
/// after a dot, takes a while, sends its list in parts, and adds an import once
/// an item is accepted.
const SERVER: &str = r#"
local edit = { newText = "import x\n", range = { start = { line = 0, character = 0 }, ["end"] = { line = 0, character = 0 } } }
local ITEMS = {
  { label = "misusedState", kind = 3, sortText = "1" },
  { label = "useEffect", kind = 3, additionalTextEdits = { edit } },
  { label = "useState", kind = 3, additionalTextEdits = { edit } },
}
vim.g.asked = 0
local id = 0
local canceled = {}
vim.api.nvim_create_autocmd("FileType", { pattern = "lua", callback = function()
  vim.lsp.start({ name = "fake", cmd = function()
    return {
      request = function(method, _, callback, finish)
        id = id + 1
        local mine = id
        if method == "initialize" then
          callback(nil, { capabilities = { completionProvider = { triggerCharacters = { "." } } } })
        elseif method == "textDocument/completion" then
          vim.g.asked = vim.g.asked + 1
          vim.defer_fn(function()
            finish(mine)
            if not canceled[mine] then
              callback(nil, { isIncomplete = true, items = ITEMS })
            end
          end, 50)
        else
          callback(nil, nil)
        end
        return true, mine
      end,
      notify = function(method, params)
        if method == "$/cancelRequest" then
          canceled[params.id] = true
        end
        return true
      end,
      is_closing = function() return false end,
      terminate = function() end,
    }
  end })
end })
"#;

#[tokio::test]
async fn a_server_suggests_while_a_word_is_typed() {
    let own = "CONFIG/zaseo/nvim/init.lua";
    let mut editor = Editor::start_with(&[("a.lua", "\n")], &[(own, SERVER)]);
    editor.open("a.lua", None, false);
    editor.sees("a.lua").await;
    editor.press("iuse");
    editor.sees("misusedState Function").await;
    editor.press("St");
    editor.no_longer_sees("useEffect").await;
    editor.press("<CR>()");
    editor.sees("import x").await;
    editor.sees("useState()").await;
    editor.press("<CR>u");
    editor.sees("useEffect").await;
    editor.press("<Down><Tab>!");
    editor.sees("useState!").await;
    editor.press("<CR>u,");
    tokio::time::sleep(Duration::from_millis(150)).await;
    editor.press("<CR>end");
    editor.sees("u,").await;
    editor.sees("end").await;
}

#[tokio::test]
async fn words_of_the_file_are_suggested_without_a_server() {
    let mut editor = Editor::start(&[("a.lua", "elephant\n"), ("a.md", "elephant\n")]);
    editor.open("a.lua", None, false);
    editor.sees("elephant").await;
    editor.press("oele");
    editor
        .next_matching(|_, grid| (grid.text().matches("elephant").count() == 2).then_some(()))
        .await;
    editor.press("<Tab>!");
    editor.sees("elephant!").await;
}
