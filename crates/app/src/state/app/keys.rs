use std::time::Duration;

use super::super::action::Action;
use super::super::event::Timer;
use super::super::job::{EditorCall, Effect};
use super::super::list::ListCursor;
use super::super::overlay::Overlay;
use super::super::panel::Panel;
use super::super::panes::{Direction, Focus};
use super::super::root::GitTab;
use super::super::search::Field;
use super::super::text_area::TextArea;
use super::App;
use crate::input::key::Key;
use crate::input::keymap::{BINDINGS, Context, Resolved, resolve};
use crate::input::motion::{Motion, Parsed};

const SEQUENCE_TIMEOUT: Duration = Duration::from_secs(1);

impl App {
    /// Where the keyboard is, nearest context first.
    pub fn contexts(&self) -> Vec<Context> {
        let mut contexts = match self.panes.focus() {
            Focus::Workspaces => vec![Context::Workspaces],
            Focus::History => vec![Context::History],
            Focus::Composer if self.is_answering() => vec![Context::Permission],
            Focus::Composer => vec![Context::Composer],
            Focus::Panel => vec![self.panel_context(), Context::Panel],
            Focus::Editor => vec![Context::Editor],
            Focus::Terminal => vec![Context::Terminal],
        };
        contexts.push(Context::Global);
        contexts
    }

    fn panel_context(&self) -> Context {
        match self.panel {
            Panel::Project => Context::Project,
            Panel::Git => match self.root.git_tab {
                GitTab::Changes if self.root.changes.is_writing_message => Context::CommitMessage,
                GitTab::Changes => Context::Changes,
                GitTab::Commits => Context::Commits,
            },
            Panel::PullRequest if self.root.pull_request.review.is_some() => Context::Review,
            Panel::PullRequest => Context::PullRequest,
            Panel::Search if self.root.search.editing.is_some() => Context::SearchField,
            Panel::Search => Context::Search,
        }
    }

    /// Whether keys answer a permission request instead of writing a message.
    pub fn is_answering(&self) -> bool {
        self.chats.form.is_some() && !self.is_writing_over_request()
    }

    /// A request that arrives while a message is being written waits, so that
    /// an Enter meant for the message can't answer it.
    fn is_writing_over_request(&self) -> bool {
        !self.chats.is_request_picked && self.has_draft()
    }

    /// The text that typing goes to, if the keyboard is in one.
    pub(super) fn focused_text(&mut self) -> Option<&mut TextArea> {
        match self.contexts().first()? {
            Context::Composer => {
                let chat = self.shown_chat();
                Some(self.chats.draft_mut(&chat))
            }
            Context::CommitMessage => Some(&mut self.root.changes.message),
            Context::SearchField => {
                let field = self.root.search.editing?;
                Some(self.root.search.field_mut(field))
            }
            _ => None,
        }
    }

    pub(super) fn press(&mut self, key: Key) {
        if self.overlay.is_some() {
            self.press_in_overlay(key);
            return;
        }
        self.pressed_keys.push(key);
        self.key_generation += 1;
        if self.motion.is_mid_sequence() {
            self.pressed_keys.clear();
            self.move_or_type(key);
            return;
        }
        let contexts = self.contexts();
        let latin: Vec<Key> = self.pressed_keys.iter().map(|key| key.latin()).collect();
        let resolved = match resolve(&contexts, &self.pressed_keys) {
            Resolved::Nothing => resolve(&contexts, &latin),
            resolved => resolved,
        };
        match resolved {
            Resolved::Action(action) => {
                self.pressed_keys.clear();
                self.motion.reset();
                self.run(action);
            }
            Resolved::Pending => self.effects.push(Effect::After {
                delay: SEQUENCE_TIMEOUT,
                timer: Timer::KeySequence(self.key_generation),
            }),
            Resolved::Nothing => {
                let is_first = self.pressed_keys.len() == 1;
                self.pressed_keys.clear();
                if is_first {
                    self.move_or_type(key);
                }
            }
        }
    }

    pub fn is_mid_sequence(&self) -> bool {
        !self.pressed_keys.is_empty()
    }

    fn move_or_type(&mut self, key: Key) {
        match self.panes.focus() {
            Focus::Editor => {
                self.call_editor(EditorCall::Input(key.to_neovim()));
                return;
            }
            Focus::Terminal => {
                self.type_in_shell(key.to_terminal());
                return;
            }
            _ => {}
        }
        if let Some(text) = self.focused_text() {
            let copied = text.clip(key);
            let is_known = text.handle(key);
            self.effects.extend(copied.map(Effect::Copy));
            if is_known {
                self.text_changed();
            }
            return;
        }
        if let Parsed::Motion { motion, count } = self.motion.push(key.latin()) {
            self.apply_motion(motion, count);
        }
    }

    /// Search runs as its fields change.
    fn text_changed(&mut self) {
        let is_search = self.contexts().first() == Some(&Context::SearchField);
        if is_search && self.root.search.editing != Some(Field::Replacement) {
            self.schedule_search();
        }
    }

    pub(super) fn paste(&mut self, text: &str) {
        if let Some(overlay) = &mut self.overlay {
            match overlay {
                Overlay::Prompt(prompt) => prompt.text.insert(text),
                Overlay::Picker(picker) => {
                    picker.query.insert(text);
                    let picker = picker.clone();
                    self.picker_query_changed(picker);
                }
                Overlay::Confirm(_) | Overlay::Help(_) => {}
            }
            return;
        }
        match self.panes.focus() {
            Focus::Editor => self.call_editor(EditorCall::Paste(text.to_string())),
            Focus::Terminal => self.paste_in_shell(text),
            _ => {
                if let Some(area) = self.focused_text() {
                    area.insert(text);
                    self.text_changed();
                }
            }
        }
    }

    pub(super) fn apply_motion(&mut self, motion: Motion, count: Option<usize>) {
        match self.panes.focus() {
            Focus::Workspaces => {
                let length = self.workspaces.rows().len();
                self.workspaces.cursor.apply(motion, count, length);
            }
            Focus::History => self.scroll_history(motion, count),
            Focus::Composer => self.move_choice(motion, count),
            Focus::Panel => self.move_in_panel(motion, count),
            Focus::Editor | Focus::Terminal => {}
        }
    }

    /// The panel's list and how many rows it has.
    pub(super) fn panel_list(&mut self) -> (&mut ListCursor, usize) {
        let root = &mut self.root;
        match self.panel {
            Panel::Project => {
                let length = root.project.rows().len();
                (&mut root.project.cursor, length)
            }
            Panel::Git => match root.git_tab {
                GitTab::Changes => {
                    let length = root.changes.rows().len();
                    (&mut root.changes.cursor, length)
                }
                GitTab::Commits => {
                    let length = root.commits.rows().len();
                    (&mut root.commits.cursor, length)
                }
            },
            Panel::PullRequest => {
                let length = root.pull_request.rows().len();
                match &mut root.pull_request.review {
                    Some(review) => {
                        let length = review.rows().len();
                        (&mut review.cursor, length)
                    }
                    None => (&mut root.pull_request.cursor, length),
                }
            }
            Panel::Search => {
                let length = root.search.rows().len();
                (&mut root.search.cursor, length)
            }
        }
    }

    fn move_in_panel(&mut self, motion: Motion, count: Option<usize>) {
        let (cursor, length) = self.panel_list();
        cursor.apply(motion, count, length);
        match self.panel {
            Panel::Git if self.root.git_tab == GitTab::Commits => self.load_more_commits(),
            Panel::Search => self.open_match(true),
            _ => {}
        }
    }

    pub(super) fn run(&mut self, action: Action) {
        match action {
            Action::MoveFocus(direction) => self.move_focus(direction),
            Action::Maximize => self.panes.maximize(),
            Action::Minimize => self.panes.minimize(),
            Action::Widen => self.adjust_width(true),
            Action::Narrow => self.adjust_width(false),
            Action::TogglePane(pane) => self.toggle_pane(pane),
            Action::ShowPanel(panel) => self.show_panel(panel),
            Action::ShowHelp => self.overlay = Some(Overlay::Help(ListCursor::default())),
            Action::Quit => self.quit(),
            Action::PassThrough => self.pass_leader_through(),
            Action::OpenRow => self.open_row(),
            Action::ExpandRow => self.expand_row(),
            Action::CollapseRow => self.collapse_row(),
            Action::OpenFile => self.open_selected_file(),
            Action::InsertNewline => {
                if let Some(text) = self.focused_text() {
                    text.insert("\n");
                }
            }
            Action::LeaveField => self.leave_field(),
            _ => self.run_in_place(action),
        }
    }

    /// Actions that belong to one part of the app.
    fn run_in_place(&mut self, action: Action) {
        let is_handled = self.run_quick_open_action(action)
            || self.run_workspace_action(action)
            || self.run_chat_action(action)
            || self.run_project_action(action)
            || self.run_git_action(action)
            || self.run_pull_request_action(action)
            || self.run_search_action(action)
            || self.run_editor_action(action);
        debug_assert!(is_handled, "{action:?} does nothing");
    }

    fn move_focus(&mut self, direction: Direction) {
        if self.panes.focus() == Focus::Editor && self.is_editor_running() {
            self.move_in_editor(direction);
        } else {
            self.panes.focus_toward(direction);
        }
    }

    fn pass_leader_through(&mut self) {
        let leader = BINDINGS
            .iter()
            .find(|binding| binding.action == Action::PassThrough)
            .and_then(|binding| binding.keys.split(' ').next())
            .and_then(Key::parse);
        if let Some(leader) = leader {
            self.move_or_type(leader);
        }
    }

    fn open_row(&mut self) {
        if self.panes.focus() == Focus::Workspaces {
            self.open_workspace_row();
            return;
        }
        match self.panel {
            Panel::Project => self.open_project_row(),
            Panel::Git => self.open_git_row(),
            Panel::PullRequest => self.open_pull_request_row(),
            Panel::Search => self.open_search_row(),
        }
    }

    fn expand_row(&mut self) {
        match self.panel {
            Panel::Project => self.expand_directory(),
            Panel::Git => self.expand_commit(),
            Panel::PullRequest => {
                if let Some(review) = &mut self.root.pull_request.review {
                    review.expand_selected();
                }
            }
            Panel::Search => self.root.search.expand_selected(),
        }
    }

    fn collapse_row(&mut self) {
        match self.panel {
            Panel::Project => self.root.project.collapse_selected(),
            Panel::Git => self.root.commits.collapse_selected(),
            Panel::PullRequest => {
                if let Some(review) = &mut self.root.pull_request.review {
                    review.collapse_selected();
                }
            }
            Panel::Search => self.root.search.collapse_selected(),
        }
    }

    fn leave_field(&mut self) {
        match self.panel {
            Panel::Git => self.root.changes.is_writing_message = false,
            Panel::Search => self.root.search.editing = None,
            Panel::Project | Panel::PullRequest => {}
        }
    }
}
