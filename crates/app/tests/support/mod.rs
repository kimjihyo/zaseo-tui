//! Runs the real program on a pseudo-terminal, against a stand-in daemon, and
//! reads its screen the way a person would.

use std::fs::Permissions;
use std::io::{Read as _, Write};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde_json::json;
use tempfile::TempDir;
use zaseo_paseo::testing::{FakeDaemon, agent, workspace};
use zaseo_repo::testing::TestRepo;

const COLUMNS: u16 = 180;
const ROWS: u16 = 40;
const WAIT: Duration = Duration::from_secs(10);

type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

pub(crate) struct Zaseo {
    pub(crate) daemon: FakeDaemon,
    pub(crate) repo: TestRepo,
    pub(crate) home: TempDir,
    screen: Arc<Mutex<vt100::Parser>>,
    output: Arc<Mutex<Vec<u8>>>,
    writer: SharedWriter,
    child: Box<dyn Child + Send + Sync>,
    _master: Box<dyn MasterPty + Send>,
}

impl Zaseo {
    /// Starts in a repository with one commit and one changed file.
    pub(crate) async fn start() -> Self {
        Self::start_with_shell("exec /bin/sh \"$@\"").await
    }

    /// Starts with a script in place of the user's shell.
    pub(crate) async fn start_with_shell(script: &str) -> Self {
        let repo = TestRepo::new();
        repo.commit("first commit", &[("src/main.txt", "alpha\nneedle\n")]);
        repo.write("src/main.txt", "alpha\nneedle\nadded\n");
        let daemon = FakeDaemon::start().await;
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config/zaseo");
        std::fs::create_dir_all(&config).unwrap();
        let address = daemon.config().address;
        let settings = format!(
            "[paseo]\naddress = \"{address}\"\nstarts_daemon = false\n\
             [editor]\nhas_language_servers = false\n[terminal]\nshell = \"/bin/sh\"\n"
        );
        std::fs::write(config.join("config.toml"), settings).unwrap();
        let shell = home.path().join("shell");
        std::fs::write(&shell, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&shell, Permissions::from_mode(0o755)).unwrap();
        let mut zaseo = Self::spawn(daemon, repo, home);
        zaseo.answer_daemon().await;
        zaseo
    }

    fn spawn(daemon: FakeDaemon, repo: TestRepo, home: TempDir) -> Self {
        let size = PtySize {
            rows: ROWS,
            cols: COLUMNS,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system().openpty(size).unwrap();
        let child = pair
            .slave
            .spawn_command(command(&daemon, repo.path(), home.path()))
            .unwrap();
        let screen = Arc::new(Mutex::new(vt100::Parser::new(ROWS, COLUMNS, 0)));
        let output = Arc::<Mutex<Vec<u8>>>::default();
        let writer: SharedWriter = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let mut reader = pair.master.try_clone_reader().unwrap();
        std::thread::spawn({
            let (screen, writer, seen) = (screen.clone(), writer.clone(), output.clone());
            move || {
                let mut buffer = vec![0; 64 * 1024];
                while let Ok(count @ 1..) = reader.read(&mut buffer) {
                    let output = &buffer[..count];
                    // The question every terminal answers: what are you?
                    if output.windows(3).any(|bytes| bytes == b"\x1b[c") {
                        writer.lock().unwrap().write_all(b"\x1b[?62c").unwrap();
                    }
                    screen.lock().unwrap().process(output);
                    seen.lock().unwrap().extend_from_slice(output);
                }
            }
        });
        Self {
            daemon,
            repo,
            home,
            screen,
            output,
            writer,
            child,
            _master: pair.master,
        }
    }

    async fn answer_daemon(&mut self) {
        let request = self.daemon.next_request("fetch_workspaces_request").await;
        let directory = self.repo.path().to_str().unwrap();
        let entries = [workspace("demo-space", directory)];
        self.daemon.respond(
            &request,
            "fetch_workspaces_response",
            json!({"entries": entries, "pageInfo": {}}),
        );
        let request = self.daemon.next_request("fetch_agents_request").await;
        let entries = [json!({"agent": agent("demo-chat", "demo-space")})];
        self.daemon.respond(
            &request,
            "fetch_agents_response",
            json!({"entries": entries, "pageInfo": {}}),
        );
    }

    pub(crate) fn contents(&self) -> String {
        self.screen.lock().unwrap().screen().contents()
    }

    pub(crate) fn type_text(&self, text: &str) {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(text.as_bytes()).unwrap();
        writer.flush().unwrap();
    }

    /// The key mappings the program last asked iTerm2 for.
    pub(crate) fn iterm_mappings(&self) -> serde_json::Value {
        const START: &str = "\x1b]1337;SetProfileProperty=Keyboard Map=";
        let output = self.output.lock().unwrap();
        let output = String::from_utf8_lossy(&output);
        let (_, mappings) = output.rsplit_once(START).unwrap();
        let mappings = mappings.split('\x07').next().unwrap();
        let mappings = base64::engine::general_purpose::STANDARD.decode(mappings);
        serde_json::from_slice(&mappings.unwrap()).unwrap()
    }

    /// Waits for an escape sequence, which doesn't show on the screen.
    pub(crate) async fn receive(&self, sequence: &str) {
        self.wait_until(sequence, |_| {
            let output = self.output.lock().unwrap();
            String::from_utf8_lossy(&output).contains(sequence)
        })
        .await;
    }

    /// Presses a key by iTerm2's name for it, as iTerm2 would pass it on.
    pub(crate) fn press_in_iterm(&self, name: &str) {
        let mappings = self.iterm_mappings();
        let sequence = mappings[name]["Text"].as_str().unwrap();
        self.type_text(&format!("\x1b{sequence}"));
    }

    /// Presses the mouse on the start of a text and moves it to its end,
    /// without letting go: that would replace the clipboard.
    pub(crate) fn drag_over(&self, text: &str) {
        let (row, column) = self.find(text);
        let end = column + u16::try_from(text.len()).unwrap() - 1;
        self.type_text(&format!("\x1b[<0;{};{}M", column + 1, row + 1));
        self.type_text(&format!("\x1b[<32;{};{}M", end + 1, row + 1));
    }

    /// The row and column of an ASCII text.
    fn find(&self, text: &str) -> (u16, u16) {
        let screen = self.screen.lock().unwrap();
        let screen = screen.screen();
        let is_at = |row: u16, column: u16| {
            (column..).zip(text.chars()).all(|(column, character)| {
                let cell = screen.cell(row, column);
                cell.is_some_and(|cell| cell.contents() == character.to_string())
            })
        };
        (0..ROWS)
            .flat_map(|row| (0..COLUMNS).map(move |column| (row, column)))
            .find(|(row, column)| is_at(*row, *column))
            .unwrap()
    }

    /// Waits until a text has another background than the cell before it.
    pub(crate) async fn see_marked(&self, text: &str) {
        let (row, column) = self.find(text);
        self.wait_until(&format!("{text} marked"), |_| {
            let screen = self.screen.lock().unwrap();
            let color = |column| screen.screen().cell(row, column).unwrap().bgcolor();
            color(column) != color(column - 1)
        })
        .await;
    }

    /// Waits for a text to show up.
    pub(crate) async fn see(&self, text: &str) {
        self.wait_until(text, |screen| screen.contains(text)).await;
    }

    pub(crate) async fn no_longer_see(&self, text: &str) {
        self.wait_until(&format!("no {text}"), |screen| !screen.contains(text))
            .await;
    }

    /// Waits until a file of the project has these contents.
    pub(crate) async fn see_file(&self, path: &str, contents: &str) {
        let file = self.repo.path().join(path);
        self.wait_until(&format!("{path} with {contents:?}"), |_| {
            std::fs::read_to_string(&file).is_ok_and(|current| current == contents)
        })
        .await;
    }

    async fn wait_until(&self, goal: &str, is_reached: impl Fn(&str) -> bool) {
        let started = Instant::now();
        loop {
            let contents = self.contents();
            if is_reached(&contents) {
                return;
            }
            assert!(
                started.elapsed() < WAIT,
                "waited for `{goal}` in\n{contents}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub(crate) async fn wait_for_exit(&mut self) -> bool {
        let started = Instant::now();
        while started.elapsed() < WAIT {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.success();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("still running:\n{}", self.contents());
    }
}

impl Drop for Zaseo {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn command(daemon: &FakeDaemon, directory: &Path, home: &Path) -> CommandBuilder {
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_zaseo"));
    command.arg(directory);
    command.cwd(directory);
    command.env("TERM", "xterm-256color");
    command.env("PASEO_HOME", daemon.config().home);
    command.env("SHELL", home.join("shell"));
    command.env("LC_TERMINAL", "iTerm2");
    command.env("LC_TERMINAL_VERSION", "3.7.9");
    command.env_remove("TMUX");
    for (variable, name) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_CACHE_HOME", "cache"),
    ] {
        command.env(variable, home.join(name));
    }
    command
}
