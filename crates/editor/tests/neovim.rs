//! Drives a real Neovim with the bundled configuration.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use zaseo_editor::{
    Command, CommentMark, DiffBuffer, DiffLine, Direction, Event, Grid, LineKind, Options,
    Position, Session, install_config,
};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Editor {
    session: Session,
    events: UnboundedReceiver<Event>,
    grid: Grid,
    directory: tempfile::TempDir,
}

impl Editor {
    fn start(files: &[(&str, &str)]) -> Self {
        let directory = tempfile::tempdir().unwrap();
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
async fn quitting_is_reported() {
    let mut editor = Editor::start(&[]);
    editor.session.input(":qa!<CR>");
    editor
        .next_matching(|event, _| matches!(event, Event::Exited).then_some(()))
        .await;
}
