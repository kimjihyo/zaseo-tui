//! Snapshots of the screen. After changing how something looks, run
//! `cargo insta review`, or `INSTA_UPDATE=always cargo test`.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Position;
use ratatui::text::Span;
use serde_json::{Value, json};
use zaseo_editor::{Cell, Event as EditorEvent, GridChange, Highlight};
use zaseo_paseo::{Event as PaseoEvent, Request};
use zaseo_repo::{
    Change, ChangedFile, Commit, FileMatches, GraphCell, GraphColor, GraphRow, History, LineMatch,
    RefBadge, SearchResults, Stack, StackBranch,
};
use zaseo_shell::Event as ShellEvent;

use super::*;
use crate::state::app::tests::{Driver, file_diff, pull_request};
use crate::state::event::{Event, LoadedPicture, Mouse, MouseKind, Timer};
use crate::state::job::{Effect, Job, Outcome};
use crate::state::pictures::{Grid, PixelSize, Placement};

struct Screen {
    driver: Driver,
    view: View,
    terminal: Terminal<TestBackend>,
}

impl Screen {
    fn new(width: u16, height: u16) -> Self {
        let mut screen = Self {
            driver: Driver::connected(),
            view: View::default(),
            terminal: Terminal::new(TestBackend::new(width, height)).unwrap(),
        };
        screen.driver.send(Event::Resize { width, height });
        screen
    }

    fn draw(&mut self) -> String {
        self.terminal
            .draw(|frame| self.view.draw(&mut self.driver.app, frame))
            .unwrap();
        let buffer = self.terminal.backend().buffer();
        let rows: Vec<String> = buffer
            .area
            .rows()
            .map(|row| {
                let mut hidden = 0;
                let mut text = String::new();
                for position in row.positions() {
                    let symbol = buffer[position].symbol();
                    if hidden > 0 {
                        hidden -= 1;
                        continue;
                    }
                    hidden = Span::raw(symbol).width().saturating_sub(1);
                    text.push_str(symbol);
                }
                text.trim_end().to_string()
            })
            .collect();
        rows.join("\n")
    }

    /// Where a text is on the screen.
    fn find(&mut self, text: &str) -> Position {
        let drawn = self.draw();
        for (y, row) in (0..).zip(drawn.lines()) {
            if let Some((before, _)) = row.split_once(text) {
                let x = u16::try_from(Span::raw(before).width()).unwrap();
                return Position::new(x, y);
            }
        }
        panic!("`{text}` is not in\n{drawn}");
    }

    fn click(&mut self, text: &str) {
        let at = self.find(text);
        self.mouse(MouseKind::Press, at);
        self.mouse(MouseKind::Release, at);
    }

    fn mouse(&mut self, kind: MouseKind, at: Position) {
        self.driver.send(Event::Mouse(Mouse {
            kind,
            column: at.x,
            row: at.y,
        }));
    }

    /// Drags from the start of one text to the last cell of another and
    /// returns what that copied.
    fn drag(&mut self, from: &str, to: &str) -> Option<String> {
        let start = self.find(from);
        let mut end = self.find(to);
        end.x += u16::try_from(Span::raw(to).width()).unwrap() - 1;
        self.mouse(MouseKind::Press, start);
        self.draw();
        self.mouse(MouseKind::Drag, end);
        self.draw();
        self.mouse(MouseKind::Release, end);
        self.copied()
    }

    /// What the next draw copies.
    fn copied(&mut self) -> Option<String> {
        self.draw();
        let effects = self.driver.app.after_draw();
        effects.into_iter().find_map(|effect| match effect {
            Effect::Copy(text) => Some(text),
            _ => None,
        })
    }

    fn is_marked(&mut self, text: &str) -> bool {
        let at = self.find(text);
        self.terminal.backend().buffer()[at].bg == theme::TEXT_SELECTION
    }

    fn timeline(&mut self, items: &[Value]) {
        let entries: Vec<Value> = (1..)
            .zip(items)
            .map(|(seq, item)| json!({"item": item, "seqEnd": seq}))
            .collect();
        let page = serde_json::from_value(json!({
            "agentId": "chat", "direction": "tail", "epoch": "e", "entries": entries,
        }));
        let page = PaseoEvent::Timeline(page.unwrap());
        self.driver.send(Event::Paseo(page));
    }

    fn root_event(&mut self, make: impl FnOnce(std::path::PathBuf) -> Event) {
        let root = self.driver.app.root_path.clone();
        self.driver.send(make(root));
    }

    fn fill_editor(&mut self, lines: &[&str]) {
        let (width, height) = self.driver.app.root.editor.size.unwrap();
        let mut changes = vec![
            GridChange::Resize {
                width: width.into(),
                height: height.into(),
            },
            GridChange::Highlight(
                1,
                Highlight {
                    is_bold: true,
                    ..Highlight::default()
                },
            ),
            GridChange::Cursor { row: 1, column: 2 },
        ];
        changes.extend(lines.iter().enumerate().map(|(row, line)| {
            GridChange::Line {
                row,
                column: 0,
                cells: line
                    .chars()
                    .flat_map(|character| {
                        let text = character.to_string();
                        // Neovim leaves the other half of a wide one empty.
                        let rest = Span::raw(&text).width().saturating_sub(1);
                        std::iter::once(text).chain(std::iter::repeat_n(String::new(), rest))
                    })
                    .map(|text| Cell {
                        text: text.into(),
                        highlight: 1,
                    })
                    .collect(),
            }
        }));
        self.root_event(|root| Event::Editor {
            root,
            event: EditorEvent::Redraw(changes),
        });
    }
}

fn conversation() -> Vec<Value> {
    let shell = json!({
        "type": "tool_call", "callId": "t1", "name": "Bash", "status": "completed",
        "detail": {"type": "shell", "command": "cargo test", "output": "42 passed"},
    });
    vec![
        json!({"type": "user_message", "text": "테스트를 돌려줘", "messageId": "u"}),
        json!({"type": "reasoning", "text": "I should run the tests."}),
        shell,
        json!({
            "type": "assistant_message", "messageId": "a",
            "text": "All **42** tests pass:\n\n- `state`\n- `view`",
        }),
    ]
}

#[test]
fn the_whole_window() {
    let mut screen = Screen::new(170, 32);
    screen
        .driver
        .directory("", &[("src", true), ("README.md", false)]);
    screen.driver.status(&[("README.md", Change::Modified)]);
    screen.timeline(&conversation());
    screen.fill_editor(&[" README.md ", "1 # Alpha", "1 한글"]);
    insta::assert_snapshot!(screen.draw());
}

#[test]
fn a_chat_with_open_tools_and_a_request() {
    let mut screen = Screen::new(80, 30);
    screen.driver.press("ctrl-a z");
    screen.timeline(&conversation());
    screen.driver.agent(json!({
        "status": "running",
        "pendingPermissions": [{"id": "p", "name": "Bash", "input": {"command": "rm -r target"}}],
        "lastUsage": {"contextWindowMaxTokens": 200, "contextWindowUsedTokens": 150},
    }));
    screen.click("Shell cargo test");
    screen.click("● Shell cargo test");
    insta::assert_snapshot!(screen.draw());
}

fn says(id: &str, text: &str) -> Value {
    json!({"type": "assistant_message", "messageId": id, "text": text})
}

fn long_work() -> Vec<Value> {
    let call = |id: &str, name: &str, status: &str, detail: Value| {
        json!({
            "type": "tool_call", "callId": id, "name": name, "status": status, "detail": detail,
        })
    };
    let shell = |id: &str, status: &str| {
        let detail = json!({"type": "shell", "command": format!("make {id}"), "output": "ok"});
        call(id, "Bash", status, detail)
    };
    let edit = json!({"type": "edit", "filePath": "src/a.rs", "unifiedDiff": "+new"});
    vec![
        json!({"type": "user_message", "text": "Fix it", "messageId": "u1"}),
        says("a1", "I'll look first."),
        shell("one", "completed"),
        shell("two", "failed"),
        says("a2", "Now the fix."),
        call("three", "Edit", "completed", edit),
        says("a3", "It is fixed."),
        json!({"type": "user_message", "text": "And the rest", "messageId": "u2"}),
        says("a4", "On it."),
        shell("four", "completed"),
        shell("five", "running"),
    ]
}

#[test]
fn work_folds_until_it_is_opened() {
    let mut screen = Screen::new(60, 34);
    screen.driver.press("ctrl-a z");
    screen.timeline(&long_work());
    screen.driver.agent(json!({"status": "running"}));
    insta::assert_snapshot!("work_folded", screen.draw());
    screen.click("Edited 1 file and ran 2");
    screen.click("Ran 2 commands");
    insta::assert_snapshot!("work_opened", screen.draw());
}

#[test]
fn a_picture_takes_the_place_of_its_name_once_it_is_loaded() {
    let mut screen = Screen::new(60, 24);
    screen.driver.press("ctrl-a z");
    let cell = PixelSize {
        width: 10,
        height: 20,
    };
    screen.driver.send(Event::CellSize(Some(cell)));
    let text = "Before\n\n- ![The page](shots/page.png)\n- ![Gone](/none.png)\n\nAfter";
    screen.timeline(&[says("a", text)]);
    screen.find("• ▣ The page");
    let path = screen.driver.app.root_path.join("shots/page.png");
    let gone = std::path::PathBuf::from("/none.png");
    let effects = screen.driver.app.after_draw();
    let wanted = [path.clone(), gone.clone()].map(Effect::LoadPicture);
    assert_eq!(effects, wanted);

    let picture = LoadedPicture {
        size: PixelSize {
            width: 40,
            height: 60,
        },
        png: vec![1],
    };
    screen.driver.effects.clear();
    screen.driver.send(Event::PictureLoaded {
        path: path.clone(),
        picture: Some(picture.clone()),
    });
    let kept = [Effect::KeepPicture { id: 1, picture }];
    assert_eq!(screen.driver.effects, kept);
    screen.driver.send(Event::PictureLoaded {
        path: gone,
        picture: None,
    });
    let start = screen.find("\u{10eeee}");
    assert_eq!(screen.find("Before").x + 2, start.x);
    assert_eq!(screen.find("▣ Gone (not available)").y, start.y + 3);
    let cells = screen.draw().matches('\u{10eeee}').count();
    assert_eq!(cells, 4 * 3);
    let grid = Grid {
        columns: 4,
        rows: 3,
    };
    let placed = screen.driver.app.pictures.take_placements();
    assert_eq!(placed, [Placement { id: 1, grid }]);

    screen.driver.effects.clear();
    screen.click("\u{10eeee}");
    assert_eq!(screen.driver.effects, [Effect::OpenPicture(path)]);
}

#[test]
fn older_messages_load_until_they_fill_the_view() {
    let mut screen = Screen::new(60, 34);
    let page = |direction: &str, seq: u64, has_older: bool, items: &[Value]| {
        let entries: Vec<Value> = items
            .iter()
            .map(|item| json!({"item": item, "seqEnd": 90}))
            .collect();
        let page = serde_json::from_value(json!({
            "agentId": "chat", "direction": direction, "epoch": "e", "entries": entries,
            "startCursor": {"epoch": "e", "seq": seq}, "hasOlder": has_older,
        }));
        Event::Paseo(PaseoEvent::Timeline(page.unwrap()))
    };
    screen.driver.send(page("tail", 50, true, &long_work()));
    screen.draw();
    let effects = screen.driver.app.after_draw();
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::Paseo(Request::FetchTimelineBefore { seq: 50, .. })]
        ),
        "{effects:?}"
    );
    assert_eq!(screen.driver.app.after_draw(), []);
    let more: Vec<Value> = (0..30)
        .map(|number| says(&format!("m{number}"), "More."))
        .collect();
    screen.driver.send(page("before", 20, true, &more));
    screen.draw();
    assert_eq!(screen.driver.app.after_draw(), []);
}

#[test]
fn opening_and_finishing_work_leaves_the_text_in_place() {
    let mut items = long_work();
    items.extend((0..30).map(|number| says(&number.to_string(), &format!("Part {number}."))));
    let mut screen = Screen::new(60, 16);
    screen.driver.press("ctrl-a z");
    screen.timeline(&items);
    screen.driver.agent(json!({"status": "running"}));
    screen.draw();
    screen.driver.press("ctrl-a k");
    screen.driver.press("g g");
    let turn = "Edited 1 file and ran 2";
    let row = screen.find(turn).y;
    for _ in 0..2 {
        screen.click(turn);
        assert_eq!(screen.find(turn).y, row);
    }

    screen.driver.agent(json!({"status": "idle"}));
    assert_eq!(screen.find(turn).y, row);
    screen.driver.agent(json!({"status": "running"}));
    screen.draw();
    screen.driver.press("G");
    screen.draw();
    screen.driver.press("2 0 k");
    screen.find("Part 17.");
    screen.driver.agent(json!({"status": "idle"}));
    screen.find("Part 29.");
}

#[test]
fn a_working_agent_shimmers_in_the_chat_and_the_workspace_list() {
    let mut screen = Screen::new(170, 24);
    screen.timeline(&conversation());
    screen.driver.agent(json!({"status": "running"}));
    let workspace = json!({
        "id": "beta", "projectId": "project", "projectDisplayName": "Project",
        "workspaceDirectory": "/beta", "name": "beta", "status": "running",
    });
    let workspace = serde_json::from_value(workspace).unwrap();
    screen
        .driver
        .send(Event::Paseo(PaseoEvent::WorkspaceChanged(workspace)));
    insta::assert_snapshot!(screen.draw());
    for text in ["Working", "beta", "First chat"] {
        let position = screen.find(text);
        let mut colors = std::collections::HashSet::new();
        for step in 0..20 {
            screen.driver.app.shimmer_step = step;
            screen.draw();
            colors.insert(screen.terminal.backend().buffer()[position].fg);
        }
        assert!(colors.len() > 3, "{text}: {colors:?}");
    }
}

#[test]
fn the_editor_says_what_it_waits_for() {
    let mut screen = Screen::new(170, 24);
    let activity = "Finding the definition · Indexing 45%";
    let event = EditorEvent::Activity(Some(activity.to_string()));
    screen.driver.editor(event);
    let drawn = screen.draw();
    assert!(
        drawn.contains(&format!(" Editor ◌ {activity}… ")),
        "{drawn}"
    );
    screen.driver.editor(EditorEvent::Activity(None));
    assert!(!screen.draw().contains('◌'));
}

#[test]
fn the_selected_workspace_has_a_button_to_archive_it() {
    let mut screen = Screen::new(170, 24);
    screen.click("×");
    let drawn = screen.draw();
    assert!(drawn.contains("Archive alpha and its chats?"), "{drawn}");
    screen.driver.press("n");
    let archiving = serde_json::from_value(json!({
        "id": "alpha", "projectId": "project", "workspaceDirectory": "/alpha", "name": "alpha",
        "archivingAt": "2026-01-01T00:00:00Z",
    }));
    let archiving = PaseoEvent::WorkspaceChanged(archiving.unwrap());
    screen.driver.send(Event::Paseo(archiving));
    assert!(screen.draw().contains("archiving…"));
}

#[test]
fn the_border_between_two_panes_follows_the_mouse() {
    // Both cells of the border can be held.
    for column in [31, 32] {
        let mut screen = Screen::new(170, 24);
        let at = |x| Position::new(x, 10);
        screen.draw();
        let border = |screen: &mut Screen| screen.find("┌ alpha").x;
        let editor = screen.find("┌ Editor").x;
        assert_eq!(border(&mut screen), 32);
        screen.mouse(MouseKind::Press, at(column));
        screen.mouse(MouseKind::Drag, at(column + 7));
        assert_eq!(border(&mut screen), 39);
        let lit = screen.terminal.backend().buffer()[at(39)].fg;
        assert_eq!(lit, theme::BORDER_FOCUSED);
        screen.driver.effects.clear();
        screen.mouse(MouseKind::Release, at(column + 3));
        assert!(screen.driver.effects.contains(&Effect::SaveState));
        screen.mouse(MouseKind::Drag, at(60));
        assert_eq!(border(&mut screen), 35, "it was let go");
        assert_eq!(screen.find("┌ Editor").x, editor);
    }
}

#[test]
fn dragging_over_a_chat_copies_the_text_as_it_was_written() {
    let mut screen = Screen::new(170, 30);
    let user = json!({"type": "user_message", "text": "Please look at the 한글 text that is long", "messageId": "u"});
    let reply = "First **paragraph** goes over the edge of the pane.\n\n- one\n- two\n\n```\nlet a = 1;\n    b();\n```\n\nThe end.";
    screen.timeline(&[user, says("a", reply)]);

    let whole = screen.drag("Please", "The end.");
    let expected = "Please look at the 한글 text that is long\n\nFirst paragraph goes over the edge of the pane.\n\n• one\n• two\n\nlet a = 1;\n    b();\n\nThe end.";
    assert_eq!(whole.as_deref(), Some(expected));
    assert!(screen.is_marked("one"));
    assert!(!screen.is_marked("▌"), "only the text itself");

    assert_eq!(
        screen
            .drag("one", "Please")
            .as_deref()
            .map(|text| text.lines().count()),
        Some(5)
    );
    assert_eq!(
        screen.drag("paragraph", "goes").as_deref(),
        Some("paragraph goes")
    );
    assert!(!screen.is_marked("First"));
    screen.driver.press("ctrl-a h ctrl-cmd-i");
    screen.driver.press("cmd-c");
    assert_eq!(screen.copied().as_deref(), Some("paragraph goes"));
    assert_eq!(screen.copied(), None, "once");

    screen.click("First");
    assert!(!screen.is_marked("paragraph"));
    assert_eq!(screen.copied(), None);
}

#[test]
fn a_fold_opens_on_a_click_but_not_on_a_drag() {
    let mut screen = Screen::new(60, 34);
    screen.driver.press("ctrl-a z");
    screen.timeline(&long_work());
    screen.driver.agent(json!({"status": "idle"}));
    let folded = screen.draw();
    let fold = folded.lines().find_map(|row| row.split_once("▸ "));
    let fold = fold.unwrap().1.trim_end_matches(['│', ' ']).to_string();
    assert_eq!(screen.drag(&fold, &fold).as_deref(), Some(fold.as_str()));
    assert!(screen.draw().contains(&format!("▸ {fold}")));
    screen.click(&fold);
    assert!(screen.draw().contains(&format!("▾ {fold}")));
}

#[test]
fn holding_the_mouse_above_the_text_scrolls_and_selects_on() {
    let mut screen = Screen::new(60, 20);
    screen.driver.press("ctrl-a z");
    let text: Vec<String> = (1..=60).map(|line| format!("Line {line}.")).collect();
    screen.timeline(&[says("a", &text.join("\n\n"))]);
    let start = screen.find("Line 60.");
    screen.mouse(MouseKind::Press, start);
    screen.driver.effects.clear();
    screen.mouse(MouseKind::Drag, Position::new(start.x, 0));
    let is_timer = |effect: &Effect| {
        matches!(
            effect,
            Effect::After {
                timer: Timer::DragScroll,
                ..
            }
        )
    };
    for _ in 0..30 {
        assert_eq!(
            screen
                .driver
                .effects
                .iter()
                .filter(|it| is_timer(it))
                .count(),
            1
        );
        screen.driver.effects.clear();
        screen.draw();
        screen.driver.send(Event::Timer(Timer::DragScroll));
    }
    screen.draw();
    screen.mouse(MouseKind::Release, Position::new(start.x, 0));
    let copied = screen.copied().unwrap();
    assert!(copied.lines().count() > 35, "{copied}");
    assert!(copied.ends_with("Line 59.\n\nL"), "{copied}");
    screen.driver.effects.clear();
    screen.driver.send(Event::Timer(Timer::DragScroll));
    assert!(!screen.driver.effects.iter().any(is_timer), "it is over");
}

#[test]
fn the_mouse_selects_in_the_chat_input() {
    let mut screen = Screen::new(170, 24);
    screen.driver.press("ctrl-cmd-i");
    screen.driver.type_text("some words here");
    assert_eq!(
        screen.drag("words", "words"),
        None,
        "typing goes on over it"
    );
    assert!(screen.is_marked("word"));
    assert!(!screen.is_marked("some"));
    let copied = screen.driver.press("cmd-c");
    assert!(copied.contains(&Effect::Copy("word".into())), "{copied:?}");
    screen.click("some");
    screen.driver.type_text("X");
    screen.find("Xsome words here");
}

#[test]
fn the_selection_shows_in_every_kind_of_input() {
    for open in [
        "ctrl-cmd-i",
        "ctrl-a /",
        "ctrl-a g i",
        "ctrl-a e a",
        "cmd-p",
    ] {
        let mut screen = Screen::new(170, 24);
        screen.driver.press(open);
        screen.driver.type_text("zebra");
        for (key, is_marked) in [("cmd-a", true), ("right", false)] {
            screen.driver.press(key);
            let position = screen.find("zebra");
            let background = screen.terminal.backend().buffer()[position].bg;
            assert_eq!(background == theme::TEXT_SELECTION, is_marked, "{open}");
        }
    }
}

#[test]
fn a_question_with_several_answers() {
    let mut screen = Screen::new(80, 24);
    screen.driver.press("ctrl-a z");
    screen.driver.agent(json!({"pendingPermissions": [
        {"id": "p", "name": "AskUserQuestion", "input": {"questions": [{
            "question": "Which panes?", "header": "Panes", "multiSelect": true,
            "options": [{"label": "Chat", "description": "Talk"}, {"label": "Editor"}],
        }]}}
    ]}));
    screen.click("Editor");
    insta::assert_snapshot!(screen.draw());
}

#[test]
fn the_git_panel() {
    let mut screen = Screen::new(170, 24);
    screen.driver.press("ctrl-a g");
    screen.driver.status(&[
        ("src/deep/changed.rs", Change::Modified),
        ("gone.rs", Change::Deleted),
        ("new.rs", Change::Untracked),
    ]);
    screen.driver.press("i");
    screen.driver.type_text("feat: 새 기능");
    insta::assert_snapshot!(screen.draw());
}

fn history() -> History {
    let cell = |glyph, color| GraphCell { glyph, color };
    let commit = |sha: &str, subject: &str, badges: Vec<RefBadge>| Commit {
        sha: sha.repeat(8),
        parents: vec!["parent".into()],
        author: "Someone".into(),
        time: 0,
        subject: subject.into(),
        badges,
        tags: vec!["v1".into()],
        graph: GraphRow {
            cells: vec![cell('●', GraphColor::Local), cell(' ', GraphColor::Local)],
            cells_below: vec![cell('│', GraphColor::Local), cell(' ', GraphColor::Local)],
        },
    };
    let badge = RefBadge {
        name: "main".into(),
        color: GraphColor::Local,
    };
    History {
        commits: vec![
            commit("ab", "Second", vec![badge]),
            commit("cd", "First", Vec::new()),
        ],
        has_more: false,
    }
}

#[test]
fn the_commit_history() {
    let mut screen = Screen::new(170, 16);
    screen.driver.press("ctrl-a g tab");
    screen.driver.finish(Outcome::History(history()));
    screen.driver.press("o");
    screen.driver.finish(Outcome::CommitFiles {
        sha: "ab".repeat(8),
        files: vec![ChangedFile {
            path: "src/a.rs".into(),
            change: Change::Added,
        }],
    });
    insta::assert_snapshot!(screen.draw());
}

fn stack_branch(name: &str, number: u64) -> StackBranch {
    StackBranch {
        name: name.into(),
        is_current: number == 2,
        is_merged: false,
        is_draft: false,
        needs_rebase: number == 1,
        number: Some(number),
    }
}

#[test]
fn the_pull_request_and_its_stack() {
    let mut screen = Screen::new(170, 20);
    screen.driver.press("ctrl-a r");
    let mut overview = pull_request(2);
    overview.stack = Some(Stack {
        trunk: "main".into(),
        branches: vec![stack_branch("bottom", 1), stack_branch("topic", 2)],
    });
    screen.driver.finish(Outcome::PullRequest(Ok(overview)));
    insta::assert_snapshot!("pull_request", screen.draw());

    screen.driver.press("o");
    screen.driver.finish(Outcome::PullRequestFiles {
        number: 2,
        files: vec![file_diff("src/view/a.rs"), file_diff("src/view/b.rs")],
    });
    screen.driver.press("j j space");
    insta::assert_snapshot!("pull_request_files", screen.draw());
}

fn search(screen: &mut Screen) {
    screen.driver.press("ctrl-a /");
    screen.driver.type_text("ne");
    let timers: Vec<_> = screen
        .driver
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::After { timer, .. } => Some(*timer),
            _ => None,
        })
        .collect();
    for timer in timers {
        screen.driver.send(Event::Timer(timer));
    }
    let generation = screen
        .driver
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Job {
                job: Job::Search { generation, .. },
                ..
            } => Some(*generation),
            _ => None,
        });
    let line = LineMatch {
        line: 3,
        text: "    let a = needle;".into(),
        highlights: vec![12..14],
    };
    screen.driver.finish(Outcome::Search {
        generation: generation.unwrap(),
        result: Ok(SearchResults {
            files: vec![FileMatches {
                path: "src/a.rs".into(),
                lines: vec![line],
            }],
            is_limited: true,
        }),
    });
}

#[test]
fn the_search_panel() {
    let mut screen = Screen::new(170, 16);
    search(&mut screen);
    insta::assert_snapshot!(screen.draw());
    let found = screen.find("needle");
    let backend = screen.terminal.backend();
    assert_eq!(backend.buffer()[found].bg, theme::SEARCH_MATCH);
}

#[test]
fn the_file_finder_and_the_help() {
    let mut screen = Screen::new(100, 24);
    screen.driver.press("ctrl-a p");
    let files = ["src/a.rs", "src/b.rs"].map(String::from).to_vec();
    screen.driver.finish(Outcome::Files(files));
    screen.driver.type_text("b");
    insta::assert_snapshot!("file_finder", screen.draw());
    screen.driver.press("esc ctrl-a ?");
    insta::assert_snapshot!("help", screen.draw());
}

#[test]
fn a_found_file_shows_its_name_first_and_what_matched() {
    let mut screen = Screen::new(100, 24);
    screen.driver.editor(EditorEvent::ActiveFile {
        path: Some("src/main.rs".into()),
        open_count: 1,
    });
    screen.driver.press("cmd-p");
    let deep = format!("{}/ProfileForm.tsx", ["directory"; 12].join("/"));
    let files = vec![deep, "docs/profile.md".into(), "src/main.rs".into()];
    screen.driver.finish(Outcome::Files(files));
    insta::assert_snapshot!("recent_files", screen.draw());

    screen.driver.type_text("pro");
    screen.draw();
    let selected = screen.find("profile.md");
    let other = screen.find("ProfileForm.tsx");
    let buffer = screen.terminal.backend().buffer();
    assert_eq!(buffer[selected].bg, theme::PICKED);
    assert_eq!(buffer[selected].fg, theme::PICKED_TEXT);
    assert_eq!(buffer[other].bg, theme::WIDGET);
    assert_eq!(buffer[other].fg, theme::ACCENT);
    let unmatched = Position::new(other.x + 3, other.y);
    assert_eq!(buffer[unmatched].fg, theme::TEXT);
}

#[test]
fn commands_are_listed_with_their_shortcuts() {
    let mut screen = Screen::new(100, 14);
    screen.driver.press("cmd-P");
    screen.driver.type_text("copy");
    insta::assert_snapshot!("commands", screen.draw());
}

#[test]
fn the_terminal_shows_the_shells_output() {
    let mut screen = Screen::new(120, 24);
    screen.driver.press("ctrl-`");
    screen.root_event(|root| Event::Shell {
        root,
        event: ShellEvent::Output(b"$ ls\r\n\x1b[31mred\x1b[0m \xed\x95\x9c\r\n$ ".to_vec()),
    });
    let red = screen.find("red");
    let cursor = screen.find("$ ls");
    let backend = screen.terminal.backend_mut();
    assert_eq!(backend.buffer()[red].fg, theme::ansi(1));
    backend.assert_cursor_position(Position::new(cursor.x + 2, cursor.y + 2));
}

#[test]
fn the_cursor_follows_what_is_typed() {
    let mut screen = Screen::new(120, 24);
    screen.driver.type_text("한글");
    let start = screen.find("한글");
    let backend = screen.terminal.backend_mut();
    backend.assert_cursor_position(Position::new(start.x + 4, start.y));
}

#[test]
fn everything_shown_can_be_clicked() {
    let mut screen = Screen::new(170, 24);
    screen
        .driver
        .directory("", &[("src", true), ("a.rs", false)]);
    screen.click("beta");
    assert_eq!(screen.driver.app.root_path.to_str(), Some("/beta"));
    screen.click("alpha");
    assert_eq!(screen.driver.app.root_path.to_str(), Some("/alpha"));
    screen.click("Search");
    assert_eq!(screen.driver.app.panel, Panel::Search);
    screen.click("Git");
    screen.click("History");
    assert_eq!(
        screen.driver.app.root.git_tab,
        crate::state::root::GitTab::Commits
    );
    screen.click("chat panel editor");
    assert!(!screen.draw().contains("Message the agent"));
}

#[test]
fn long_histories_scroll_and_say_how_much_is_below() {
    let mut screen = Screen::new(80, 20);
    screen.driver.press("ctrl-a z");
    let text: Vec<String> = (0..100).map(|line| format!("line {line}")).collect();
    let text = text.join("\n\n");
    screen.timeline(&[json!({"type": "assistant_message", "messageId": "a", "text": text})]);
    assert!(screen.draw().contains("line 99"));
    screen.driver.press("esc ctrl-u");
    let drawn = screen.draw();
    assert!(!drawn.contains("line 99"), "{drawn}");
    assert!(drawn.contains(" more"), "{drawn}");
}

#[test]
fn no_window_is_too_small_to_draw() {
    let scenes: [fn(&mut Screen); 10] = [
        |screen| screen.timeline(&conversation()),
        |screen| {
            screen.driver.press("ctrl-a g i");
            screen.driver.type_text("long message that wraps");
        },
        |screen| {
            screen.driver.press("ctrl-a g tab");
            screen.driver.finish(Outcome::History(history()));
        },
        |screen| {
            screen.driver.press("ctrl-a r");
            screen
                .driver
                .finish(Outcome::PullRequest(Ok(pull_request(1))));
        },
        search,
        |screen| drop(screen.driver.press("ctrl-a p")),
        |screen| drop(screen.driver.press("ctrl-a ?")),
        |screen| drop(screen.driver.press("ctrl-a N down enter")),
        |screen| drop(screen.driver.press("ctrl-`")),
        |screen| {
            screen.driver.agent(json!({"pendingPermissions": [
                {"id": "p", "name": "Bash", "input": {"command": "ls"}}
            ]}));
        },
    ];
    for scene in scenes {
        let mut screen = Screen::new(170, 24);
        scene(&mut screen);
        for (width, height) in [
            (1, 1),
            (3, 2),
            (10, 4),
            (25, 6),
            (60, 8),
            (100, 3),
            (300, 80),
        ] {
            screen.terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            screen.driver.send(Event::Resize { width, height });
            screen.draw();
        }
    }
}

#[test]
fn a_new_workspace_waits_for_its_first_message() {
    let mut screen = Screen::new(140, 24);
    screen.driver.press("ctrl-a N enter enter enter");
    let shown = screen.draw();
    assert!(shown.contains("In Project on a new branch"), "{shown}");
    assert!(shown.contains("esc goes back"), "{shown}");
    screen.driver.type_text("hi");
    screen.driver.press("enter");
    let shown = screen.draw();
    assert!(shown.contains("Creating the workspace…"), "{shown}");
}

#[test]
fn the_workspace_list_shows_the_state_of_the_pull_request() {
    let mut screen = Screen::new(180, 24);
    let mut row = |pull_request: Value| {
        let workspace = json!({
            "id": "alpha", "projectId": "project", "projectDisplayName": "Project",
            "workspaceDirectory": "/alpha", "name": "alpha",
            "diffStat": {"additions": 12, "deletions": 3},
            "githubRuntime": {"pullRequest": pull_request},
        });
        let workspace = serde_json::from_value(workspace).unwrap();
        let changed = PaseoEvent::WorkspaceChanged(workspace);
        screen.driver.send(Event::Paseo(changed));
        let shown = screen.draw();
        let row = shown.lines().find(|line| line.contains("· alpha")).unwrap();
        let cells = row.split('│').nth(1).unwrap();
        let end = cells.split("alpha").nth(1).unwrap();
        end.trim_end_matches('×').trim().to_string()
    };
    assert_eq!(row(json!({"number": 7, "state": "open"})), "#7 Open");
    assert_eq!(
        row(json!({"number": 7, "state": "open", "isDraft": true})),
        "#7 Draft"
    );
    assert_eq!(row(json!({"state": "merged"})), "Merged");
    assert_eq!(row(json!({"state": "closed"})), "Closed");
    assert_eq!(row(Value::Null), "", "changes alone don't show");
}

#[test]
fn the_composer_stands_out_from_the_messages() {
    let mut screen = Screen::new(180, 24);
    screen.timeline(&conversation());
    for keys in ["ctrl-a l", "ctrl-a h"] {
        screen.driver.press(keys);
        let hint = screen.find("Message the agent");
        let buffer = screen.terminal.backend().buffer();
        let background = |row: u16| buffer[(hint.x, row)].bg;
        assert_eq!(background(hint.y - 2), theme::BACKGROUND, "{keys}");
        let composer = [hint.y - 1, hint.y, hint.y + 1].map(background);
        assert_eq!(composer, [theme::COMPOSER; 3], "{keys}");
    }
}

#[test]
fn a_project_stands_out_from_its_workspaces() {
    let mut screen = Screen::new(180, 24);
    let row = screen.find("▾ Project").y;
    let backgrounds = |screen: &Screen, row: u16| {
        let buffer = screen.terminal.backend().buffer();
        [2, 27].map(|column| buffer[(column, row)].bg)
    };
    assert_eq!(backgrounds(&screen, row), [theme::GROUP; 2], "all across");
    assert_ne!(backgrounds(&screen, row + 1), [theme::GROUP; 2]);
    screen.driver.press("ctrl-a h g g");
    screen.draw();
    assert_eq!(backgrounds(&screen, row), [theme::SELECTED; 2]);
}
