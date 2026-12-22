//! Drives the app with events the way a user and the outside world would.

use std::path::PathBuf;

use serde_json::json;
use zaseo_editor::{
    Command, Direction as EditorDirection, Event as EditorEvent, Place, PlaceList, Position,
};
use zaseo_paseo::{Event as PaseoEvent, Page, PermissionResponse, Request, WorkspaceSource};
use zaseo_repo::{
    Change, ChangedFile, Commit, DiffLine, DiffLineKind, Entry, FileDiff, FileMatches, GraphRow,
    History, LineMatch, PullRequest, PullRequestOverview, ReplaceTarget, SearchResults, Staging,
    Status, StatusEntry,
};

use super::*;
use crate::input::keymap::BINDINGS;
use crate::state::action::Action;
use crate::state::event::{Mouse, MouseKind};
use crate::state::job::{DiffSource, Outcome};
use crate::state::overlay::{Picker, PickerKind};
use crate::state::panes::Direction;

pub struct Driver {
    pub app: App,
    pub effects: Vec<Effect>,
}

impl Driver {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let mut app = App::new(Startup {
            root: "/alpha".into(),
            session_id: "test".into(),
            ..Startup::default()
        });
        let effects = app.handle(Event::Resize {
            width: 200,
            height: 50,
        });
        Self { app, effects }
    }

    /// Connected, with two workspaces and a chat in the first.
    pub fn connected() -> Self {
        let mut driver = Self::new();
        driver.send(Event::Paseo(PaseoEvent::Connected));
        driver.send(Event::Paseo(PaseoEvent::Workspaces(Page {
            entries: ["alpha", "beta"]
                .map(|id| {
                    serde_json::from_value(json!({
                        "id": id, "projectId": "project", "projectDisplayName": "Project",
                        "workspaceDirectory": format!("/{id}"), "name": id,
                    }))
                    .unwrap()
                })
                .to_vec(),
            is_first: true,
            next_cursor: None,
        })));
        driver.agent(json!({}));
        driver.effects.clear();
        driver
    }

    pub fn agent(&mut self, extra: serde_json::Value) {
        let mut agent = json!({
            "id": "chat", "provider": "claude", "cwd": "/alpha", "workspaceId": "alpha",
            "title": "First chat", "createdAt": "1",
        });
        for (key, value) in extra.as_object().unwrap() {
            agent[key] = value.clone();
        }
        let agent = serde_json::from_value(agent).unwrap();
        self.send(Event::Paseo(PaseoEvent::AgentChanged(agent)));
    }

    pub fn send(&mut self, event: Event) {
        let effects = self.app.handle(event);
        self.effects.extend(effects);
    }

    /// Presses keys separated by spaces and returns only what they caused.
    pub fn press(&mut self, keys: &str) -> Vec<Effect> {
        self.effects.clear();
        for name in keys.split(' ') {
            self.send(Event::Key(Key::parse(name).unwrap()));
        }
        std::mem::take(&mut self.effects)
    }

    pub fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.send(Event::Key(Key::plain(crate::input::key::Code::Char(
                character,
            ))));
        }
    }

    pub fn finish(&mut self, outcome: Outcome) {
        let root = self.app.root_path.clone();
        self.send(Event::Job { root, outcome });
    }

    pub(crate) fn editor(&mut self, event: EditorEvent) {
        let root = self.app.root_path.clone();
        self.send(Event::Editor { root, event });
    }

    pub fn status(&mut self, entries: &[(&str, Change)]) {
        let entries = entries
            .iter()
            .map(|(path, change)| StatusEntry {
                path: path.to_string(),
                change: *change,
                staging: Staging::Unstaged,
            })
            .collect();
        self.finish(Outcome::Status(Some(Status {
            branch: Some("main".into()),
            entries,
            ..Status::default()
        })));
    }

    pub fn directory(&mut self, directory: &str, entries: &[(&str, bool)]) {
        let entries = entries
            .iter()
            .map(|(path, is_directory)| Entry {
                path: path.to_string(),
                is_directory: *is_directory,
                is_ignored: false,
            })
            .collect();
        self.finish(Outcome::Directory {
            directory: directory.into(),
            entries,
        });
    }

    fn focus(&self) -> Focus {
        self.app.panes.focus()
    }
}

pub fn file_diff(path: &str) -> FileDiff {
    FileDiff {
        path: path.into(),
        change: Change::Modified,
        is_binary: false,
        additions: 1,
        deletions: 0,
        lines: vec![DiffLine {
            kind: DiffLineKind::Added,
            new_line: 1,
            text: "new".into(),
        }],
    }
}

pub fn pull_request(number: u64) -> PullRequestOverview {
    let pull_request: PullRequest = serde_json::from_value(json!({
        "number": number, "title": "Add things", "state": "OPEN",
        "url": format!("https://github.com/owner/repo/pull/{number}"),
        "headRefName": "topic", "baseRefName": "main",
        "additions": 12, "deletions": 3, "changedFiles": 2,
    }))
    .unwrap();
    PullRequestOverview {
        pull_request: Some(pull_request),
        ..PullRequestOverview::default()
    }
}

fn jobs(effects: &[Effect]) -> Vec<Job> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Job { job, .. } => Some(job.clone()),
            _ => None,
        })
        .collect()
}

fn requests(effects: &[Effect]) -> Vec<Request> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Paseo(request) => Some(request.clone()),
            _ => None,
        })
        .collect()
}

fn commands(effects: &[Effect]) -> Vec<Command> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Editor {
                call: EditorCall::Command(command),
                ..
            } => Some(command.clone()),
            _ => None,
        })
        .collect()
}

fn opened(effects: &[Effect]) -> Vec<(String, bool)> {
    commands(effects)
        .into_iter()
        .filter_map(|command| match command {
            Command::Open {
                path, is_preview, ..
            } => Some((path, is_preview)),
            _ => None,
        })
        .collect()
}

fn text(effects: &[Effect]) -> String {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Editor {
                call: EditorCall::Input(keys),
                ..
            } => Some(keys.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn it_starts_the_editor_at_its_panes_size() {
    let driver = Driver::new();
    let size = driver.app.root.editor.size.unwrap();
    assert!(driver.effects.contains(&Effect::StartEditor {
        root: "/alpha".into(),
        width: size.0,
        height: size.1,
    }));
}

#[test]
fn leader_moves_between_panes_even_with_the_korean_input_source() {
    let mut driver = Driver::connected();
    assert_eq!(driver.focus(), Focus::Composer);
    driver.press("ctrl-a h");
    assert_eq!(driver.focus(), Focus::Workspaces);
    driver.press("ctrl-a ㅣ");
    assert_eq!(driver.focus(), Focus::History);
    driver.press("ctrl-a l");
    assert_eq!(driver.focus(), Focus::Panel);
}

#[test]
fn an_unfinished_sequence_expires() {
    let mut driver = Driver::connected();
    let effects = driver.press("ctrl-a");
    let Some(Effect::After { timer, .. }) = effects.first() else {
        panic!("no timer in {effects:?}");
    };
    driver.send(Event::Timer(*timer));
    driver.press("h");
    assert_eq!(driver.focus(), Focus::Composer);
}

#[test]
fn the_editor_gets_every_key_but_the_leader() {
    let mut driver = Driver::connected();
    driver.app.panes.focus_on(Focus::Editor);
    assert_eq!(text(&driver.press("i ctrl-p esc")), "i<C-p><Esc>");
    assert_eq!(text(&driver.press("ctrl-a ctrl-a")), "<C-a>");
}

#[test]
fn leaving_the_editor_waits_for_its_own_splits() {
    let mut driver = Driver::connected();
    driver.app.panes.focus_on(Focus::Editor);
    let effects = driver.press("ctrl-a h");
    assert_eq!(commands(&effects), [Command::Move(EditorDirection::Left)]);
    assert_eq!(driver.focus(), Focus::Editor);
    let mut answer = |did_move| {
        driver.send(Event::Editor {
            root: "/alpha".into(),
            event: EditorEvent::Moved {
                direction: EditorDirection::Left,
                did_move,
            },
        });
        driver.focus()
    };
    assert_eq!(answer(true), Focus::Editor);
    assert_eq!(answer(false), Focus::Panel);
}

#[test]
fn opening_a_workspace_switches_every_panel_and_keeps_the_old_state() {
    let mut driver = Driver::connected();
    driver.directory("", &[("a.rs", false)]);
    driver.app.panes.focus_on(Focus::Workspaces);
    let effects = driver.press("j enter");
    assert_eq!(driver.app.root_path, PathBuf::from("/beta"));
    assert!(effects.contains(&Effect::Watch {
        root: "/beta".into()
    }));
    assert!(jobs(&effects).contains(&Job::LoadStatus));
    assert!(!driver.app.root.project.is_loaded());
    assert_eq!(driver.focus(), Focus::Composer);
    driver.app.panes.focus_on(Focus::Workspaces);
    driver.press("k o");
    assert!(driver.app.root.project.is_loaded());
}

#[test]
fn a_late_result_for_another_directory_is_not_shown() {
    let mut driver = Driver::connected();
    driver.send(Event::Job {
        root: "/beta".into(),
        outcome: Outcome::Files(vec!["x".into()]),
    });
    driver.send(Event::Job {
        root: "/beta".into(),
        outcome: Outcome::Directory {
            directory: String::new(),
            entries: Vec::new(),
        },
    });
    assert!(!driver.app.root.project.is_loaded());
}

#[test]
fn a_message_is_shown_at_once_and_sent() {
    let mut driver = Driver::connected();
    driver.type_text("hello");
    driver.press("alt-enter");
    driver.type_text("there");
    let sent = requests(&driver.press("enter"));
    let Some(Request::SendMessage { agent_id, text, .. }) = sent.first() else {
        panic!("nothing sent: {sent:?}");
    };
    assert_eq!((agent_id.as_str(), text.as_str()), ("chat", "hello\nthere"));
    assert_eq!(driver.app.chats.timeline("chat").unwrap().items.len(), 1);
    assert!(requests(&driver.press("enter")).is_empty());
}

#[test]
fn a_new_chat_starts_with_its_first_message() {
    let mut driver = Driver::connected();
    driver.press("esc n");
    driver.type_text("hi");
    let created = requests(&driver.press("enter"));
    assert!(matches!(
        created.as_slice(),
        [Request::CreateAgent(agent)] if agent.workspace_id == "alpha" && agent.cwd == "/alpha"
    ));
    driver.effects.clear();
    driver.send(Event::Paseo(PaseoEvent::AgentCreated {
        agent_id: "new".into(),
    }));
    assert!(requests(&driver.effects).iter().any(
        |request| matches!(request, Request::SendMessage { agent_id, text, .. } if agent_id == "new" && text == "hi")
    ));
}

#[test]
fn a_chat_in_a_directory_without_a_workspace_gets_one() {
    let mut driver = Driver::new();
    driver.send(Event::Paseo(PaseoEvent::Connected));
    driver.type_text("hi");
    let created = requests(&driver.press("enter"));
    assert!(matches!(
        created.as_slice(),
        [Request::CreateAgent(agent)] if agent.workspace_id.is_empty() && agent.cwd == "/alpha"
    ));
    driver.send(Event::Paseo(PaseoEvent::WorkspaceChanged(
        serde_json::from_value(json!({
            "id": "made", "projectId": "p", "workspaceDirectory": "/alpha", "name": "alpha",
        }))
        .unwrap(),
    )));
    driver.agent(json!({"id": "new", "workspaceId": "made"}));
    driver.send(Event::Paseo(PaseoEvent::AgentCreated {
        agent_id: "new".into(),
    }));
    assert_eq!(driver.app.shown_chat(), ChatId::Agent("new".into()));
    assert!(requests(&driver.effects).iter().any(
        |request| matches!(request, Request::SendMessage { agent_id, text, .. } if agent_id == "new" && text == "hi")
    ));
}

#[test]
fn a_permission_request_is_answered_from_the_input() {
    let mut driver = Driver::connected();
    let request = json!([{"id": "p", "name": "Bash", "input": {"command": "ls"}}]);
    driver.agent(json!({"pendingPermissions": request}));
    let sent = requests(&driver.press("j enter"));
    assert_eq!(
        sent,
        [Request::Respond {
            agent_id: "chat".into(),
            permission_id: "p".into(),
            response: PermissionResponse::Deny {
                action_id: None,
                message: None
            },
        }]
    );
    assert!(!driver.app.is_answering());
}

#[test]
fn a_request_never_takes_the_enter_of_a_half_written_message() {
    let mut driver = Driver::connected();
    driver.type_text("wait");
    let request = json!([{"id": "p", "name": "Bash", "input": {"command": "rm"}}]);
    driver.agent(json!({"pendingPermissions": request}));
    let sent = requests(&driver.press("enter"));
    assert!(matches!(sent.as_slice(), [Request::SendMessage { .. }]));
    driver.type_text("more");
    driver.press("tab");
    assert!(driver.app.is_answering());
}

#[test]
fn an_answer_can_be_typed_in_a_prompt() {
    let mut driver = Driver::connected();
    let request = json!([{"id": "p", "name": "AskUserQuestion", "input": {"questions": [
        {"question": "Which?", "header": "Pick", "options": [{"label": "A"}]}
    ]}}]);
    driver.agent(json!({"pendingPermissions": request}));
    driver.press("G enter");
    driver.type_text("mine");
    let sent = requests(&driver.press("enter"));
    let [Request::Respond { response, .. }] = sent.as_slice() else {
        panic!("not answered: {sent:?}");
    };
    let PermissionResponse::Allow { updated_input, .. } = response else {
        panic!("denied");
    };
    assert_eq!(updated_input.as_ref().unwrap()["answers"]["Pick"], "mine");
}

#[test]
fn panels_switch_from_every_panel_and_its_inputs() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a /");
    assert_eq!(driver.app.panel, Panel::Search);
    driver.press("ctrl-g");
    assert_eq!(driver.app.panel, Panel::Git);
    driver.press("i ctrl-p");
    assert_eq!(driver.app.panel, Panel::Project);
    driver.press("ctrl-g ctrl-a e");
    assert_eq!(driver.app.panel, Panel::Project);
}

#[test]
fn project_files_open_and_directories_unfold() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a e");
    driver.directory("", &[("src", true), ("a.rs", false)]);
    let loads = jobs(&driver.press("o"));
    assert_eq!(
        loads,
        [Job::ListDirectory {
            directory: "src".into()
        }]
    );
    driver.directory("src", &[("src/lib.rs", false)]);
    assert_eq!(
        opened(&driver.press("j space")),
        [("src/lib.rs".into(), true)]
    );
    assert_eq!(driver.focus(), Focus::Panel);
    assert_eq!(opened(&driver.press("o")), [("src/lib.rs".into(), false)]);
    assert_eq!(driver.focus(), Focus::Editor);
}

#[test]
fn deleting_asks_first() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a e");
    driver.directory("", &[("a.rs", false)]);
    assert!(jobs(&driver.press("d n")).is_empty());
    let trashed = jobs(&driver.press("d y"));
    assert_eq!(
        trashed,
        [Job::TrashEntry {
            path: "a.rs".into()
        }]
    );
}

#[test]
fn a_change_shows_its_diff_and_the_file_itself_opens_with_a_capital_o() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a g");
    driver.status(&[("a.rs", Change::Modified)]);
    let loads = jobs(&driver.press("j enter"));
    let [
        Job::LoadDiff {
            source,
            is_update: false,
        },
    ] = loads.as_slice()
    else {
        panic!("{loads:?}");
    };
    driver.effects.clear();
    driver.finish(Outcome::Diff {
        source: source.clone(),
        diff: file_diff("a.rs"),
        is_update: false,
    });
    assert!(matches!(
        commands(&driver.effects).as_slice(),
        [Command::ShowDiff { diff, .. }] if diff.path == "a.rs"
    ));
    driver.press("ctrl-a g");
    assert_eq!(opened(&driver.press("O")), [("a.rs".into(), false)]);
    driver.effects.clear();
    driver.status(&[("a.rs", Change::Modified)]);
    assert!(matches!(
        jobs(&driver.effects).as_slice(),
        [Job::LoadDiff {
            is_update: true,
            ..
        }]
    ));
}

#[test]
fn a_commit_unfolds_and_one_of_its_files_shows_alone() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a g tab");
    driver.finish(Outcome::History(History {
        commits: vec![Commit {
            sha: "abcdef123".into(),
            parents: vec!["parent".into()],
            author: "Someone".into(),
            time: 0,
            subject: "Change".into(),
            badges: Vec::new(),
            tags: Vec::new(),
            graph: GraphRow::default(),
        }],
        has_more: false,
    }));
    assert_eq!(jobs(&driver.press("o")).len(), 1);
    driver.finish(Outcome::CommitFiles {
        sha: "abcdef123".into(),
        files: vec![ChangedFile {
            path: "src/a.rs".into(),
            change: Change::Modified,
        }],
    });
    let loads = jobs(&driver.press("j o"));
    assert_eq!(
        loads,
        [Job::LoadDiff {
            source: DiffSource::Commit {
                parent: Some("parent".into()),
                sha: "abcdef123".into(),
                path: "src/a.rs".into()
            },
            is_update: false
        }]
    );
}

#[test]
fn a_file_is_staged_from_the_changes() {
    let mut driver = Driver::connected();
    driver.status(&[("a.rs", Change::Modified), ("b.rs", Change::Modified)]);
    driver.press("ctrl-a g");
    assert_eq!(
        jobs(&driver.press("j x")),
        [Job::Stage(vec!["a.rs".into()])]
    );
}

#[test]
fn committing_clears_the_message_only_once_it_worked() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a g i");
    driver.type_text("fix: it");
    let committed = jobs(&driver.press("enter"));
    assert_eq!(
        committed,
        [Job::Commit {
            message: "fix: it".into()
        }]
    );
    assert!(
        jobs(&driver.press("enter")).is_empty(),
        "already committing"
    );
    driver.send(Event::JobFailed {
        root: "/alpha".into(),
        message: "hook failed".into(),
    });
    assert_eq!(driver.app.root.changes.message.text(), "fix: it");
    driver.finish(Outcome::Committed);
    assert_eq!(driver.app.root.changes.message.text(), "");
}

#[test]
fn search_waits_for_typing_to_pause_then_previews_and_opens() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a /");
    driver.effects.clear();
    driver.type_text("ne");
    let timers: Vec<Timer> = driver
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::After { timer, .. } => Some(*timer),
            _ => None,
        })
        .collect();
    driver.effects.clear();
    for timer in timers {
        driver.send(Event::Timer(timer));
    }
    let searches = jobs(&driver.effects);
    let [
        Job::Search {
            generation,
            options,
        },
    ] = searches.as_slice()
    else {
        panic!("{searches:?}");
    };
    assert_eq!(options.query, "ne");
    let line = LineMatch {
        line: 3,
        text: "a needle".into(),
        highlights: vec![2..4],
    };
    driver.finish(Outcome::Search {
        generation: *generation,
        result: Ok(SearchResults {
            files: vec![FileMatches {
                path: "a.rs".into(),
                lines: vec![line],
            }],
            is_limited: false,
        }),
    });
    assert_eq!(opened(&driver.press("enter j")), [("a.rs".into(), true)]);
    assert_eq!(driver.focus(), Focus::Panel);
    assert_eq!(opened(&driver.press("enter")), [("a.rs".into(), false)]);
    assert_eq!(driver.focus(), Focus::Editor);
}

fn found_lines(driver: &mut Driver, numbers: &[u32]) {
    let lines = numbers
        .iter()
        .map(|number| LineMatch {
            line: *number,
            text: "a needle".into(),
            highlights: vec![2..8],
        })
        .collect();
    let generation = jobs(&driver.effects)
        .iter()
        .find_map(|job| match job {
            Job::Search { generation, .. } => Some(*generation),
            _ => None,
        })
        .unwrap();
    driver.finish(Outcome::Search {
        generation,
        result: Ok(SearchResults {
            files: vec![FileMatches {
                path: "a.rs".into(),
                lines,
            }],
            is_limited: false,
        }),
    });
}

#[test]
fn matches_are_replaced_by_line_or_all_at_once_after_asking() {
    let mut driver = Driver::connected();
    driver.press("cmd-H");
    driver.type_text("needle");
    let generation = driver.app.root.search.begin();
    driver.send(Event::Timer(Timer::Search(generation)));
    found_lines(&mut driver, &[3, 5]);
    driver.press("cmd-H");
    driver.effects.clear();
    driver.type_text("pin");
    assert_eq!(driver.effects, [], "typing a replacement searches nothing");

    let replaced = |effects: &[Effect]| {
        jobs(effects).into_iter().find_map(|job| match job {
            Job::Replace {
                target,
                replacement,
                ..
            } => Some((target, replacement)),
            _ => None,
        })
    };
    let effects = driver.press("esc j j r");
    let Some((ReplaceTarget::Line { path, line }, replacement)) = replaced(&effects) else {
        panic!("{effects:?}");
    };
    assert_eq!(
        (path.as_str(), line.line, replacement.as_str()),
        ("a.rs", 5, "pin")
    );
    driver.finish(Outcome::Replaced(1));
    found_lines(&mut driver, &[3]);
    assert_eq!(driver.app.root.search.cursor.selected(), 1);

    assert_eq!(replaced(&driver.press("R")), None);
    let files = ReplaceTarget::Files(vec!["a.rs".into()]);
    assert_eq!(replaced(&driver.press("y")), Some((files, "pin".into())));
}

#[test]
fn nothing_is_replaced_while_files_are_unsaved() {
    let mut driver = Driver::connected();
    driver.press("cmd-H");
    driver.type_text("needle");
    let generation = driver.app.root.search.begin();
    driver.send(Event::Timer(Timer::Search(generation)));
    found_lines(&mut driver, &[3]);
    driver.editor(EditorEvent::UnsavedCount(1));
    driver.press("esc R");
    assert_eq!(driver.app.overlay, None);
}

#[test]
fn a_pull_request_opens_into_its_files_inside_the_app() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a r");
    driver.finish(Outcome::PullRequest(Ok(pull_request(7))));
    let loads = jobs(&driver.press("o"));
    assert_eq!(loads, [Job::LoadPullRequestFiles { number: 7 }]);
    driver.effects.clear();
    driver.finish(Outcome::PullRequestFiles {
        number: 7,
        files: vec![file_diff("a.rs"), file_diff("b.rs")],
    });
    let shown = commands(&driver.effects);
    assert!(matches!(shown.as_slice(), [Command::ShowDiff { diff, .. }] if diff.path == "a.rs"));
    let shown = commands(&driver.press("j o"));
    assert!(matches!(shown.as_slice(), [Command::ShowDiff { diff, .. }] if diff.path == "b.rs"));
    driver.press("ctrl-a r v");
    assert!(driver.app.root.pull_request.is_viewed("b.rs"));
    let opened = driver.press("esc");
    assert!(opened.is_empty() && driver.app.root.pull_request.review.is_none());
}

#[test]
fn comments_on_lines_end_up_in_the_draft() {
    let mut driver = Driver::connected();
    driver.type_text("Please");
    driver.app.panes.focus_on(Focus::Editor);
    assert_eq!(commands(&driver.press("ctrl-a c")), [Command::AskSelection]);
    driver.send(Event::Editor {
        root: "/alpha".into(),
        event: EditorEvent::Selection {
            path: "a.rs".into(),
            first_line: 2,
            last_line: 4,
        },
    });
    driver.type_text("tidy up");
    driver.press("enter ctrl-a enter");
    assert_eq!(driver.focus(), Focus::Composer);
    let chat = driver.app.shown_chat();
    assert_eq!(
        driver.app.chats.draft(&chat).unwrap().text(),
        "Please\n\n- `a.rs:2-4`: tidy up"
    );
    assert!(driver.app.root.comments.is_empty());
}

fn shimmer_count(effects: &[Effect]) -> usize {
    let is_shimmer = |effect: &&Effect| {
        matches!(
            effect,
            Effect::After {
                timer: Timer::Shimmer,
                ..
            }
        )
    };
    effects.iter().filter(is_shimmer).count()
}

#[test]
fn the_app_wakes_up_for_the_light_only_while_an_agent_works() {
    let mut driver = Driver::connected();
    driver.agent(json!({"status": "running"}));
    driver.agent(json!({"status": "running", "title": "Renamed"}));
    assert_eq!(shimmer_count(&driver.effects), 1, "one timer at a time");
    driver.effects.clear();
    driver.send(Event::Timer(Timer::Shimmer));
    assert_eq!(driver.app.shimmer_step, 1);
    assert_eq!(shimmer_count(&driver.effects), 1);

    let question = json!([{"id": "p", "name": "Bash", "input": {"command": "ls"}}]);
    driver.agent(json!({"status": "running", "pendingPermissions": question}));
    driver.effects.clear();
    driver.send(Event::Timer(Timer::Shimmer));
    assert_eq!(shimmer_count(&driver.effects), 0, "waiting for an answer");
    driver.agent(json!({"status": "running"}));
    assert_eq!(shimmer_count(&driver.effects), 1);
    driver.agent(json!({}));
    driver.effects.clear();
    driver.send(Event::Timer(Timer::Shimmer));
    assert_eq!(shimmer_count(&driver.effects), 0);
}

#[test]
fn the_light_runs_while_the_editor_waits_even_without_the_daemon() {
    let mut driver = Driver::new();
    driver.effects.clear();
    driver.editor(EditorEvent::Activity(Some("Loading".to_string())));
    assert_eq!(shimmer_count(&driver.effects), 1);
    driver.editor(EditorEvent::Activity(None));
    driver.effects.clear();
    driver.send(Event::Timer(Timer::Shimmer));
    assert_eq!(shimmer_count(&driver.effects), 0);
}

#[test]
fn a_task_left_in_the_background_is_not_work() {
    let mut driver = Driver::connected();
    let workspace = json!({
        "id": "alpha", "projectId": "project", "workspaceDirectory": "/alpha",
        "status": "running",
    });
    let workspace: Workspace = serde_json::from_value(workspace).unwrap();
    driver.agent(json!({"backgroundWork": {"count": 1}}));
    let changed = PaseoEvent::WorkspaceChanged(Box::new(workspace.clone()));
    driver.send(Event::Paseo(changed));
    assert!(!driver.app.is_workspace_working(&workspace));
    assert_eq!(shimmer_count(&driver.effects), 0);

    driver.agent(json!({"status": "running", "backgroundWork": {"count": 1}}));
    assert!(driver.app.is_workspace_working(&workspace));
    assert_eq!(shimmer_count(&driver.effects), 1);

    // Something else than its chats works there, like an agent in a terminal.
    driver.agent(json!({"backgroundWork": {"count": 1, "runningCount": 0}}));
    assert!(driver.app.is_workspace_working(&workspace));
}

#[test]
fn everything_in_an_input_is_selected_copied_and_replaced() {
    for open in [
        "ctrl-cmd-i",
        "ctrl-a /",
        "ctrl-a g i",
        "ctrl-a e a",
        "cmd-p",
    ] {
        let mut driver = Driver::connected();
        driver.press(open);
        driver.press("cmd-a backspace");
        driver.type_text("old text");
        let copied = Effect::Copy("old text".into());
        let effects = driver.press("cmd-a cmd-c");
        assert!(effects.contains(&copied), "{open}: {effects:?}");
        driver.type_text("new");
        let effects = driver.press("cmd-a cmd-x");
        assert!(effects.contains(&Effect::Copy("new".into())), "{open}");
        let effects = driver.press("cmd-a cmd-c");
        assert!(
            !effects.iter().any(|it| matches!(it, Effect::Copy(_))),
            "{open}"
        );
    }
}

#[test]
fn quitting_with_unsaved_files_asks_first() {
    let mut driver = Driver::connected();
    assert!(driver.press("ctrl-a q").contains(&Effect::Quit));
    driver.send(Event::Editor {
        root: "/alpha".into(),
        event: EditorEvent::UnsavedCount(2),
    });
    assert!(!driver.press("ctrl-a q").contains(&Effect::Quit));
    assert!(driver.press("y").contains(&Effect::Quit));
}

#[test]
fn a_neovim_that_quits_starts_again_but_a_broken_one_does_not() {
    let mut driver = Driver::connected();
    let exit = Event::Editor {
        root: "/alpha".into(),
        event: EditorEvent::Exited,
    };
    driver.send(Event::Editor {
        root: "/alpha".into(),
        event: EditorEvent::Redraw(vec![zaseo_editor::GridChange::Resize {
            width: 10,
            height: 5,
        }]),
    });
    driver.effects.clear();
    driver.send(exit.clone());
    let restarts = |effects: &[Effect]| {
        effects
            .iter()
            .filter(|effect| matches!(effect, Effect::StartEditor { .. }))
            .count()
    };
    assert_eq!(restarts(&driver.effects), 1);
    driver.effects.clear();
    driver.send(exit);
    assert_eq!(restarts(&driver.effects), 0);
    assert!(driver.app.root.editor.is_broken);
}

#[test]
fn a_click_selects_and_opens_what_is_under_it() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a e");
    driver.directory("", &[("a.rs", false), ("b.rs", false)]);
    driver.app.hits = vec![Hit {
        area: Rect::new(5, 5, 10, 1),
        target: HitTarget::PanelRow(1),
    }];
    driver.effects.clear();
    driver.send(Event::Mouse(Mouse {
        kind: MouseKind::Press,
        column: 6,
        row: 5,
    }));
    assert_eq!(opened(&driver.effects), [("b.rs".into(), false)]);
}

fn picker(driver: &Driver) -> &Picker {
    match &driver.app.overlay {
        Some(Overlay::Picker(picker)) => picker,
        other => panic!("no list is open but {other:?}"),
    }
}

fn labels(driver: &Driver) -> Vec<String> {
    picker(driver)
        .shown()
        .map(|shown| shown.item.label.clone())
        .collect()
}

fn show_file(driver: &mut Driver, path: &str) {
    driver.editor(EditorEvent::ActiveFile {
        path: Some(path.into()),
        open_count: 1,
    });
}

fn place(name: &str, line: u32) -> Place {
    Place {
        name: name.into(),
        detail: "function".into(),
        path: "src/a.rs".into(),
        position: Position { line, column: 1 },
    }
}

#[test]
fn files_shown_lately_come_first_but_the_current_one_after_them() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "c");
    show_file(&mut driver, "b");
    driver.press("ctrl-a e");
    assert_eq!(jobs(&driver.press("cmd-p")), [Job::ListFiles]);
    let files = ["a", "b", "c", "d"].map(String::from).to_vec();
    driver.finish(Outcome::Files(files));
    assert_eq!(labels(&driver), ["c", "b", "a", "d"]);
    assert_eq!(opened(&driver.press("enter")), [("c".into(), false)]);
}

#[test]
fn a_line_after_a_files_name_opens_it_there() {
    let mut driver = Driver::connected();
    driver.press("cmd-p");
    driver.finish(Outcome::Files(vec!["src/a.rs".into(), "b".into()]));
    driver.type_text("a.rs:12:3");
    assert_eq!(labels(&driver), ["a.rs"]);
    let effects = driver.press("enter");
    let is_there = commands(&effects).iter().any(|command| {
        matches!(command, Command::Open { path, position: Some(Position { line: 12, column: 3 }), .. }
            if path == "src/a.rs")
    });
    assert!(is_there, "{effects:?}");
}

#[test]
fn what_the_text_starts_with_changes_the_list() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "src/a.rs");
    driver.press("cmd-p");
    driver.type_text(":7");
    assert_eq!(labels(&driver), ["Go to line 7"]);
    let go_to = Command::GoTo(Position { line: 7, column: 1 });
    assert!(commands(&driver.press("enter")).contains(&go_to));

    driver.press("cmd-p");
    let asked = driver.press("@");
    assert_eq!(commands(&asked), [Command::List(PlaceList::Symbols)]);
    driver.editor(EditorEvent::Places {
        list: PlaceList::Symbols,
        places: vec![place("draw", 3), place("press", 9)],
    });
    driver.type_text("pre");
    assert_eq!(labels(&driver), ["press"]);

    driver.press("backspace backspace backspace");
    assert_eq!(jobs(&driver.press("backspace")), [Job::ListFiles]);
    assert_eq!(picker(&driver).kind, PickerKind::Files);
    driver.press("cmd-P");
    assert_eq!(picker(&driver).kind, PickerKind::Commands);
}

#[test]
fn symbols_of_an_older_search_are_not_shown() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "src/a.rs");
    driver.press("cmd-t");
    driver.type_text("dr");
    for (query, name) in [("d", "old draw"), ("dr", "draw")] {
        driver.editor(EditorEvent::Places {
            list: PlaceList::WorkspaceSymbols {
                query: query.into(),
            },
            places: vec![place(name, 3)],
        });
        let expected: &[&str] = if query == "dr" { &["draw"] } else { &[] };
        assert_eq!(labels(&driver), expected);
    }
}

#[test]
fn references_open_in_a_list() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "src/main.rs");
    driver.editor(EditorEvent::Places {
        list: PlaceList::References,
        places: vec![place("draw();", 4), place("draw(1);", 8)],
    });
    assert_eq!(labels(&driver), ["draw();", "draw(1);"]);
    let effects = driver.press("down enter");
    assert_eq!(opened(&effects), [("src/a.rs".into(), false)]);
}

#[test]
fn a_command_runs_by_its_name_from_anywhere() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "src/a.rs");
    driver.press("ctrl-a c");
    driver.press("cmd-P");
    driver.type_text("format the file");
    let effects = driver.press("enter");
    assert_eq!(commands(&effects), [Command::Run("format_document")]);
    assert_eq!(driver.focus(), Focus::Editor);
}

#[test]
fn every_action_is_offered_once_as_a_command() {
    let mut driver = Driver::connected();
    driver.press("cmd-P");
    let mut all = labels(&driver);
    let count = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count);
    assert!(count > 100, "{count}");
}

#[test]
fn a_new_file_gets_its_name_when_it_is_saved() {
    let mut driver = Driver::connected();
    show_file(&mut driver, "src/a.rs");
    let effects = driver.press("cmd-n");
    assert!(commands(&effects).contains(&Command::Run("new_file")));
    driver.editor(EditorEvent::ActiveFile {
        path: None,
        open_count: 2,
    });
    driver.editor(EditorEvent::NameNeeded);
    driver.type_text("src/new.rs");
    let effects = driver.press("enter");
    assert_eq!(commands(&effects), [Command::SaveAs("src/new.rs".into())]);
}

#[test]
fn another_workspace_opens_from_a_list() {
    let mut driver = Driver::connected();
    driver.press("cmd-o");
    driver.type_text("beta");
    driver.press("enter");
    assert_eq!(driver.app.root_path, PathBuf::from("/beta"));
}

fn created(driver: &mut Driver, id: &str, directory: &str) {
    let workspace = serde_json::from_value(json!({
        "id": id, "projectId": "project", "workspaceDirectory": directory, "name": id,
    }));
    let created = PaseoEvent::WorkspaceCreated(workspace.unwrap());
    driver.send(Event::Paseo(created));
}

fn creates(source: WorkspaceSource, first_message: &str) -> [Request; 1] {
    [Request::CreateWorkspace {
        source,
        first_message: first_message.into(),
    }]
}

fn worktree(branch: Option<&str>) -> WorkspaceSource {
    WorkspaceSource::Worktree {
        project_id: "project".into(),
        branch: branch.map(Into::into),
    }
}

/// Goes to a new workspace on a new branch, from anywhere.
fn start_worktree(driver: &mut Driver) {
    driver.press("ctrl-a N enter enter enter");
    assert_eq!(driver.app.shown_chat(), ChatId::NewWorkspace);
}

#[test]
fn a_new_workspace_is_made_with_its_first_message() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a l ctrl-a N");
    assert_eq!(labels(&driver), ["Project", "Another directory…"]);
    driver.press("enter");
    assert_eq!(
        labels(&driver),
        ["On a new branch", "In the project's directory"]
    );
    driver.press("enter");
    let chosen = requests(&driver.press("enter"));
    let is_made = |request: &Request| matches!(request, Request::CreateWorkspace { .. });
    assert!(!chosen.iter().any(is_made), "it waits for a message");
    assert_eq!(driver.app.panes.focus(), Focus::Composer);
    driver.type_text("hi");
    let sent = requests(&driver.press("enter"));
    assert_eq!(sent, creates(worktree(None), "hi"));
    driver.type_text("and more");
    driver.effects.clear();

    created(&mut driver, "gamma", "/gamma");
    assert_eq!(driver.app.root_path, PathBuf::from("/gamma"));
    let started = requests(&driver.effects);
    assert!(
        started.iter().any(|request| matches!(
            request,
            Request::CreateAgent(agent) if agent.workspace_id == "gamma" && agent.cwd == "/gamma"
        )),
        "{started:?}"
    );
    driver.agent(json!({"id": "new", "workspaceId": "gamma"}));
    driver.send(Event::Paseo(PaseoEvent::AgentCreated {
        agent_id: "new".into(),
    }));
    let chat = ChatId::Agent("new".into());
    assert_eq!(driver.app.shown_chat(), chat);
    assert_eq!(driver.app.chats.draft(&chat).unwrap().text(), "and more");
    assert!(requests(&driver.effects).iter().any(
        |request| matches!(request, Request::SendMessage { agent_id, text, .. } if agent_id == "new" && text == "hi")
    ));
}

#[test]
fn a_new_workspace_can_have_a_branch_of_the_users_name() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a N enter enter f i x enter");
    driver.type_text("hi");
    let sent = requests(&driver.press("enter"));
    assert_eq!(sent, creates(worktree(Some("fix")), "hi"));
}

#[test]
fn a_new_workspace_can_be_left_without_losing_the_message() {
    let mut driver = Driver::connected();
    for leave in ["esc", "ctrl-a k tab", "ctrl-a n", "ctrl-a h enter"] {
        start_worktree(&mut driver);
        driver.press("cmd-a");
        driver.type_text("later");
        driver.press(leave);
        assert_ne!(driver.app.shown_chat(), ChatId::NewWorkspace, "{leave}");
        assert_eq!(driver.app.root_path, PathBuf::from("/alpha"));
    }
    start_worktree(&mut driver);
    let sent = requests(&driver.press("enter"));
    assert_eq!(sent, creates(worktree(None), "later"));
}

#[test]
fn a_workspace_that_cannot_be_made_gives_the_message_back() {
    let mut driver = Driver::connected();
    start_worktree(&mut driver);
    driver.type_text("hi");
    driver.press("enter");
    let message = "no such directory".to_string();
    driver.send(Event::Paseo(PaseoEvent::RequestFailed { message }));
    assert_eq!(driver.app.shown_chat(), ChatId::NewWorkspace);
    let again = requests(&driver.press("enter"));
    assert_eq!(again, creates(worktree(None), "hi"));

    let reason = "gone".to_string();
    driver.send(Event::Paseo(PaseoEvent::Disconnected { reason }));
    driver.send(Event::Paseo(PaseoEvent::Connected));
    let again = requests(&driver.press("enter"));
    assert_eq!(again, creates(worktree(None), "hi"));
}

#[test]
fn a_new_workspace_starts_its_chat_even_if_the_user_went_elsewhere() {
    let mut driver = Driver::connected();
    start_worktree(&mut driver);
    driver.type_text("hi");
    driver.press("enter esc");
    driver.press("ctrl-a N enter enter enter");
    assert_eq!(
        driver.app.shown_chat(),
        ChatId::Agent("chat".into()),
        "one at a time"
    );
    driver.effects.clear();
    created(&mut driver, "gamma", "/gamma");
    assert_eq!(driver.app.root_path, PathBuf::from("/alpha"));
    assert!(matches!(
        requests(&driver.effects).as_slice(),
        [Request::CreateAgent(agent)] if agent.workspace_id == "gamma"
    ));
}

#[test]
fn a_new_workspace_can_be_in_any_directory() {
    let directory = |path: &str| WorkspaceSource::Directory {
        path: path.into(),
        project_id: None,
    };
    let mut driver = Driver::connected();
    driver.press("ctrl-a N down enter");
    driver.type_text("other");
    driver.press("enter");
    driver.type_text("hi");
    let sent = requests(&driver.press("enter"));
    assert_eq!(sent, creates(directory("/other"), "hi"));

    let mut driver = Driver::connected();
    driver.press("ctrl-a N down enter cmd-a");
    driver.type_text("~/code");
    driver.press("enter");
    driver.type_text("hi");
    let sent = requests(&driver.press("enter"));
    assert_eq!(sent, creates(directory("~/code"), "hi"));

    let mut empty = Driver::new();
    empty.send(Event::Paseo(PaseoEvent::Connected));
    empty.press("ctrl-a N");
    assert!(matches!(empty.app.overlay, Some(Overlay::Prompt(_))));
}

#[test]
fn a_project_without_git_goes_straight_to_the_message() {
    let mut driver = Driver::connected();
    let notes = json!({
        "id": "notes", "projectId": "notes", "projectKind": "non_git",
        "projectRootPath": "/notes", "workspaceDirectory": "/notes",
    });
    let notes = serde_json::from_value(notes).unwrap();
    driver.send(Event::Paseo(PaseoEvent::WorkspaceChanged(notes)));
    driver.press("ctrl-a h");
    assert_eq!(driver.app.panes.focus(), Focus::Workspaces);
    driver.press("G n");
    driver.type_text("hi");
    let source = WorkspaceSource::Directory {
        path: "/notes".into(),
        project_id: Some("notes".into()),
    };
    assert_eq!(requests(&driver.press("enter")), creates(source, "hi"));
}

fn workspace_change(driver: &mut Driver, id: &str, extra: serde_json::Value) {
    let mut workspace = json!({
        "id": id, "projectId": "project", "projectDisplayName": "Project",
        "workspaceDirectory": format!("/{id}"), "name": id,
    });
    for (key, value) in extra.as_object().unwrap() {
        workspace[key] = value.clone();
    }
    let changed = PaseoEvent::WorkspaceChanged(serde_json::from_value(workspace).unwrap());
    driver.send(Event::Paseo(changed));
}

fn question(driver: &Driver) -> &str {
    match &driver.app.overlay {
        Some(Overlay::Confirm(confirm)) => &confirm.question,
        other => panic!("{other:?}"),
    }
}

fn notice(driver: &Driver) -> &str {
    &driver.app.notice.as_ref().unwrap().text
}

#[test]
fn an_archived_workspace_makes_way_for_the_next_and_can_come_back() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a X");
    assert_eq!(
        requests(&driver.press("y")),
        [Request::ArchiveWorkspace {
            workspace_id: "alpha".into()
        }]
    );
    assert_eq!(driver.app.root_path, PathBuf::from("/alpha"), "not yet");
    driver.send(Event::Paseo(PaseoEvent::WorkspaceRemoved("alpha".into())));
    assert_eq!(driver.app.root_path, PathBuf::from("/beta"));
    assert_eq!(driver.app.panes.focus(), Focus::Composer);
    driver.send(Event::Paseo(PaseoEvent::WorkspaceArchived("alpha".into())));
    assert_eq!(notice(&driver), "Archived alpha · ctrl-a u brings it back");

    assert_eq!(
        requests(&driver.press("ctrl-a u")),
        [Request::UndoArchive {
            workspace_id: "alpha".into()
        }]
    );
    workspace_change(&mut driver, "alpha", json!({}));
    driver.send(Event::Paseo(PaseoEvent::ArchiveUndone("alpha".into())));
    assert_eq!(driver.app.root_path, PathBuf::from("/alpha"));
    assert!(
        driver
            .press("ctrl-a u")
            .iter()
            .all(|effect| !matches!(effect, Effect::Paseo(_)))
    );
    assert_eq!(notice(&driver), "No workspace was archived here");
}

#[test]
fn what_runs_in_a_deleted_worktree_ends_with_it() {
    let stopped = |unsaved: usize, is_archived_here: bool| {
        let mut driver = Driver::connected();
        workspace_change(&mut driver, "alpha", json!({"workspaceKind": "worktree"}));
        driver.app.root.editor.unsaved_count = unsaved;
        driver.press("ctrl-a X");
        assert_eq!(question(&driver).contains("unsaved files"), unsaved > 0);
        driver.press(if is_archived_here { "y" } else { "n" });
        driver.effects.clear();
        driver.send(Event::Paseo(PaseoEvent::WorkspaceRemoved("alpha".into())));
        assert_eq!(driver.app.root_path, PathBuf::from("/beta"));
        let root = PathBuf::from("/alpha");
        let shell = Effect::StopShell { root: root.clone() };
        driver.effects.contains(&Effect::StopEditor { root }) && driver.effects.contains(&shell)
    };
    assert!(stopped(0, true));
    assert!(stopped(1, true));
    assert!(stopped(0, false));
    assert!(!stopped(1, false), "nobody agreed to lose the files");
}

#[test]
fn the_question_says_what_an_archive_takes_away() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a X");
    assert_eq!(
        question(&driver),
        "Archive alpha and its chats? Its files stay where they are."
    );
    driver.press("n");
    let worktree = json!({
        "workspaceKind": "worktree", "status": "running", "gitRuntime": {"isDirty": true},
    });
    workspace_change(&mut driver, "alpha", worktree);
    driver.press("ctrl-a X");
    assert_eq!(
        question(&driver),
        "Archive alpha and its chats? An agent is still working there and will be stopped. \
         Its worktree is deleted, but the branch stays. Uncommitted changes are lost for good."
    );
    driver.press("n");
    workspace_change(&mut driver, "twin", json!({"workspaceDirectory": "/alpha"}));
    driver.press("ctrl-a X");
    assert!(question(&driver).ends_with("Its files stay where they are."));
}

#[test]
fn the_list_archives_its_selected_workspace() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a h G x");
    assert!(question(&driver).starts_with("Archive beta"));
    driver.press("y");
    driver.send(Event::Paseo(PaseoEvent::WorkspaceRemoved("beta".into())));
    assert_eq!(driver.app.root_path, PathBuf::from("/alpha"), "it stays");
    driver.press("g g x");
    assert!(driver.app.overlay.is_none(), "a project has no archive");
    assert!(driver.app.notice.as_ref().unwrap().is_error);
}

#[test]
fn typing_does_not_go_on_in_another_chat_when_a_workspace_vanishes() {
    let mut driver = Driver::connected();
    assert_eq!(driver.app.panes.focus(), Focus::Composer);
    driver.send(Event::Paseo(PaseoEvent::WorkspaceRemoved("alpha".into())));
    assert_eq!(driver.app.root_path, PathBuf::from("/beta"));
    assert_eq!(driver.app.panes.focus(), Focus::History);
}

#[test]
fn no_message_goes_out_after_the_last_workspace_went() {
    let mut driver = Driver::connected();
    for id in ["alpha", "beta"] {
        driver.send(Event::Paseo(PaseoEvent::WorkspaceRemoved(id.into())));
    }
    driver.press("i h i");
    assert_eq!(requests(&driver.press("enter")), []);
    assert_eq!(notice(&driver), "No workspace is open · ctrl-a N makes one");
}

#[test]
fn escape_stops_a_working_agent_and_else_leaves_the_input() {
    let stop = [Request::Interrupt {
        agent_id: "chat".into(),
    }];
    let mut driver = Driver::connected();
    assert_eq!(requests(&driver.press("esc")), []);
    assert_eq!(driver.app.panes.focus(), Focus::History);

    driver.agent(json!({"status": "running"}));
    assert_eq!(requests(&driver.press("esc")), stop);
    driver.press("i");
    driver.type_text("draft");
    assert_eq!(requests(&driver.press("esc")), stop);
    assert_eq!(driver.app.panes.focus(), Focus::Composer, "to write on");

    driver.press("cmd-p");
    assert_eq!(
        requests(&driver.press("esc")),
        [],
        "it only closes the list"
    );
    assert!(driver.app.overlay.is_none());
}

#[test]
fn escape_keeps_a_request_that_waits_for_an_answer() {
    let mut driver = Driver::connected();
    let request = json!({"id": "p", "name": "Bash", "kind": "tool"});
    driver.agent(json!({"status": "running", "pendingPermissions": [request]}));
    assert!(driver.app.is_answering());
    assert_eq!(requests(&driver.press("esc esc")), []);
    assert_eq!(driver.app.panes.focus(), Focus::History);
}

#[test]
fn a_new_chat_opens_from_any_pane() {
    let mut driver = Driver::connected();
    driver.press("ctrl-a l ctrl-a n");
    assert!(matches!(driver.app.shown_chat(), ChatId::New { .. }));
    assert_eq!(driver.app.panes.focus(), Focus::Composer);
}

#[test]
fn the_editor_knows_every_command_that_has_a_shortcut() {
    let source = include_str!("../../../../../nvim/lua/zaseo/commands.lua");
    for binding in BINDINGS {
        if let Action::Edit(name) = binding.action {
            let is_known = source.contains(&format!("function M.{name}("))
                || source.contains(&format!("M.{name} ="));
            assert!(is_known, "{name}");
        }
    }
}

#[test]
fn every_shortcut_does_something_in_its_place() {
    for binding in crate::input::keymap::BINDINGS {
        let mut driver = Driver::connected();
        // `run` asserts that some part of the app takes the action.
        driver.app.run(binding.action);
    }
    let mut panes = Driver::connected().app.panes;
    panes.focus_toward(Direction::Left);
    assert_eq!(panes.focus(), Focus::Workspaces);
}
