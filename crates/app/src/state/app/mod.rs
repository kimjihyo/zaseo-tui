use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ratatui::layout::Rect;
use zaseo_editor::Command as EditorCommand;
use zaseo_paseo::{Workspace, WorkspaceStatus};

use super::chats::{ChatId, Chats};
use super::event::{Event, LoadedPicture, Timer};
use super::job::{EditorCall, Effect, Job};
use super::layout::{Areas, Widths, inside};
use super::overlay::Overlay;
use super::panel::Panel;
use super::panes::{Focus, Pane, Panes};
use super::pictures::Pictures;
use super::root::{EditorPane, GitTab, Root};
use super::saved::Saved;
use super::workspaces::Workspaces;
use crate::input::key::Key;
use crate::input::motion::MotionParser;

mod chat;
mod daemon;
mod drag;
mod editor;
mod git;
mod jobs;
mod keys;
mod mouse;
mod new_workspace;
mod overlays;
mod project;
mod pull_request;
mod quick_open;
mod search;
#[cfg(test)]
pub mod tests;
mod workspace;

pub use new_workspace::NewWorkspace;

use drag::Drag;
pub use mouse::{Hit, HitTarget};

const NOTICE_LASTS: Duration = Duration::from_secs(6);
/// Neovims kept running for directories that don't show.
const MAX_IDLE_EDITORS: usize = 3;
/// Time between two steps of the light that runs over what is working.
const SHIMMER_STEP: Duration = Duration::from_millis(80);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Connected,
    Lost(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub is_error: bool,
}

/// How the app starts.
#[derive(Debug, Clone, Default)]
pub struct Startup {
    pub root: PathBuf,
    /// The user named the directory, so no other workspace replaces it.
    pub is_root_chosen: bool,
    pub saved: Saved,
    /// Makes this run's message ids unlike any other's.
    pub session_id: String,
    pub settings_path: PathBuf,
}

pub struct App {
    pub panes: Panes,
    pub panel: Panel,
    pub widths: Widths,
    pub window: Rect,
    pub connection: Connection,
    pub workspaces: Workspaces,
    /// Shows instead of the open workspace's chats.
    pub new_workspace: Option<NewWorkspace>,
    pub chats: Chats,
    pub root_path: PathBuf,
    pub root: Root,
    /// Directories opened before, by path.
    other_roots: HashMap<PathBuf, Root>,
    /// Most recent last.
    recent_roots: Vec<PathBuf>,
    pub overlay: Option<Overlay>,
    pub notice: Option<Notice>,
    notice_generation: u64,
    pub pictures: Pictures,
    /// How far the light over working chats is.
    pub shimmer_step: usize,
    is_shimmering: bool,
    /// What the last draw put where, for the mouse.
    pub hits: Vec<Hit>,
    /// What the mouse is doing while its button is down.
    drag: Option<Drag>,
    is_drag_scrolling: bool,
    pressed_keys: Vec<Key>,
    key_generation: u64,
    motion: MotionParser,
    session_id: String,
    settings_path: PathBuf,
    sent_messages: u64,
    /// Workspaces archived from here, most recent last.
    archived: Vec<Workspace>,
    is_root_chosen: bool,
    effects: Vec<Effect>,
    /// Goes out after Neovim was started for it.
    editor_effects: Vec<Effect>,
}

impl App {
    pub fn new(startup: Startup) -> Self {
        let Startup {
            root,
            is_root_chosen,
            saved,
            session_id,
            settings_path,
        } = startup;
        let mut app = Self {
            panes: Panes::new(saved.panes),
            panel: saved.panel,
            widths: saved.widths,
            window: Rect::default(),
            connection: Connection::Connecting,
            workspaces: Workspaces::default(),
            new_workspace: None,
            chats: Chats::default(),
            root_path: root,
            root: Root::default(),
            other_roots: HashMap::new(),
            recent_roots: Vec::new(),
            overlay: None,
            notice: None,
            notice_generation: 0,
            pictures: Pictures::default(),
            shimmer_step: 0,
            is_shimmering: false,
            hits: Vec::new(),
            drag: None,
            is_drag_scrolling: false,
            pressed_keys: Vec::new(),
            key_generation: 0,
            motion: MotionParser::default(),
            session_id,
            settings_path,
            sent_messages: 0,
            archived: Vec::new(),
            is_root_chosen,
            effects: Vec::new(),
            editor_effects: Vec::new(),
        };
        app.chats.settings = saved.chat;
        app.enter_root();
        app
    }

    pub fn saved(&self) -> Saved {
        Saved {
            root: Some(self.root_path.clone()),
            panes: self.panes.open_panes().collect(),
            panel: self.panel,
            widths: self.widths,
            chat: self.chats.settings.clone(),
        }
    }

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Key(key) => self.press(key),
            Event::Paste(text) => self.paste(&text),
            Event::Mouse(mouse) => self.use_mouse(mouse),
            Event::Resize { width, height } => self.window = Rect::new(0, 0, width, height),
            Event::CellSize(cell) => self.pictures.cell = cell,
            Event::PictureLoaded { path, picture } => self.take_picture(path, picture),
            Event::Timer(timer) => self.ring(timer),
            Event::Paseo(event) => self.hear_daemon(event),
            Event::PaseoUnavailable(reason) => self.connection = Connection::Lost(reason),
            Event::Job { root, outcome } => self.finish_job(&root, outcome),
            Event::JobFailed { root, message } => self.fail_job(&root, message),
            Event::FilesChanged { root } => self.refresh_files(&root),
            Event::Editor { root, event } => self.hear_editor(&root, event),
            Event::Shell { root, event } => self.hear_shell(&root, event),
        }
        let chat = self.shown_chat();
        self.chats.sync_form(&chat);
        self.fit_processes();
        self.keep_shimmering();
        self.effects.append(&mut self.editor_effects);
        std::mem::take(&mut self.effects)
    }

    fn ring(&mut self, timer: Timer) {
        match timer {
            Timer::KeySequence(generation) if generation == self.key_generation => {
                self.pressed_keys.clear();
            }
            Timer::Search(generation) => self.run_search(generation),
            Timer::ClearNotice(generation) if generation == self.notice_generation => {
                self.notice = None;
            }
            Timer::Shimmer => {
                self.is_shimmering = false;
                self.shimmer_step = self.shimmer_step.wrapping_add(1);
            }
            Timer::DragScroll => self.scroll_under_drag(),
            Timer::KeySequence(_) | Timer::ClearNotice(_) => {}
        }
    }

    /// Wakes the app for the next step only while something on the screen
    /// works, so that it sleeps the rest of the time.
    fn keep_shimmering(&mut self) {
        if !self.is_shimmering && self.shows_work() {
            self.is_shimmering = true;
            self.effects.push(Effect::After {
                delay: SHIMMER_STEP,
                timer: Timer::Shimmer,
            });
        }
    }

    fn shows_work(&self) -> bool {
        let areas = self.areas();
        if areas.editor.is_some() && self.root.editor.activity.is_some() {
            return true;
        }
        if self.connection != Connection::Connected {
            return false;
        }
        let is_in_list = areas.workspaces.is_some() && {
            let mut workspaces = self.workspaces.all();
            workspaces.any(|workspace| self.is_workspace_working(workspace))
        };
        let active = self.workspaces.active();
        let is_in_chat = areas.chat.is_some()
            && active.is_some_and(|workspace| {
                let mut tabs = self.chats.tabs(&workspace.id).into_iter();
                tabs.any(|chat| self.chats.is_working(&chat))
            });
        is_in_list || is_in_chat
    }

    /// Whether an agent works there. The daemon also calls a workspace running
    /// for a task that an agent left in the background.
    pub fn is_workspace_working(&self, workspace: &Workspace) -> bool {
        workspace.status == WorkspaceStatus::Running
            && !self.chats.is_only_background_work(&workspace.id)
    }

    fn say(&mut self, text: impl Into<String>) {
        self.show_notice(text.into(), false);
    }

    fn complain(&mut self, text: impl Into<String>) {
        self.show_notice(text.into(), true);
    }

    fn show_notice(&mut self, text: String, is_error: bool) {
        self.notice = Some(Notice { text, is_error });
        self.notice_generation += 1;
        self.effects.push(Effect::After {
            delay: NOTICE_LASTS,
            timer: Timer::ClearNotice(self.notice_generation),
        });
    }

    fn start_job(&mut self, job: Job) {
        self.effects.push(Effect::Job {
            root: self.root_path.clone(),
            job,
        });
    }

    fn root_at(&mut self, path: &Path) -> Option<&mut Root> {
        if path == self.root_path {
            Some(&mut self.root)
        } else {
            self.other_roots.get_mut(path)
        }
    }

    fn unsaved_count(&self) -> usize {
        let others = self.other_roots.values().map(|root| &root.editor);
        others
            .chain([&self.root.editor])
            .map(|editor| editor.unsaved_count)
            .sum()
    }

    pub fn areas(&self) -> Areas {
        Areas::new(self.window, &self.panes, self.widths)
    }

    /// Asks for what the last draw found missing.
    pub fn after_draw(&mut self) -> Vec<Effect> {
        self.fill_history();
        let copied = self.chats.selected_text.take();
        self.effects.extend(copied.map(Effect::Copy));
        let wanted = self.pictures.end_draw().into_iter();
        self.effects.extend(wanted.map(Effect::LoadPicture));
        std::mem::take(&mut self.effects)
    }

    fn take_picture(&mut self, path: PathBuf, picture: Option<LoadedPicture>) {
        let Some(picture) = picture else {
            self.pictures.fail(path);
            return;
        };
        let id = self.pictures.load(path, picture.size);
        self.effects.push(Effect::KeepPicture { id, picture });
        if let Some(id) = self.pictures.drop_oldest() {
            self.effects.push(Effect::DropPicture { id });
        }
    }

    /// The chat the chat pane shows.
    pub fn shown_chat(&self) -> ChatId {
        if self.new_workspace.is_some() {
            return ChatId::NewWorkspace;
        }
        let workspace_id = self
            .workspaces
            .active()
            .map(|workspace| workspace.id.as_str())
            .unwrap_or_default();
        self.chats.shown_in(workspace_id)
    }

    /// Shows another directory in the panel, the editor and the terminal.
    fn switch_root(&mut self, path: PathBuf) {
        if path == self.root_path {
            return;
        }
        let next = self.other_roots.remove(&path).unwrap_or_default();
        let previous = std::mem::replace(&mut self.root, next);
        let previous_path = std::mem::replace(&mut self.root_path, path);
        self.other_roots.insert(previous_path, previous);
        self.enter_root();
        self.effects.push(Effect::SaveState);
    }

    fn enter_root(&mut self) {
        let path = self.root_path.clone();
        self.recent_roots.retain(|recent| *recent != path);
        self.recent_roots.push(path.clone());
        self.effects.push(Effect::Watch { root: path });
        self.start_job(Job::LoadStatus);
        if self.root.project.is_loaded() {
            self.reload_directories();
        }
        self.load_panel();
        self.stop_idle_editors();
    }

    fn stop_idle_editors(&mut self) {
        let idle: Vec<PathBuf> = self
            .recent_roots
            .iter()
            .rev()
            .skip(1)
            .filter(|path| {
                self.other_roots
                    .get(*path)
                    .is_some_and(|root| root.editor.size.is_some())
            })
            .skip(MAX_IDLE_EDITORS)
            .cloned()
            .collect();
        for path in idle {
            if let Some(root) = self.other_roots.get_mut(&path)
                && root.editor.unsaved_count == 0
            {
                root.editor = EditorPane::default();
                self.effects.push(Effect::StopEditor { root: path });
            }
        }
    }

    /// Ends what runs in a directory that is deleted. Made again, it would not
    /// be the one they are in.
    fn forget_root(&mut self, path: &Path) {
        if self.other_roots.remove(path).is_none() {
            return;
        }
        self.recent_roots.retain(|recent| recent != path);
        let root = path.to_path_buf();
        self.effects.push(Effect::StopEditor { root: root.clone() });
        self.effects.push(Effect::StopShell { root });
    }

    /// Loads what the panel shows if it hasn't been yet.
    fn load_panel(&mut self) {
        match self.panel {
            Panel::Project if !self.root.project.is_loaded() => {
                self.start_job(Job::ListDirectory {
                    directory: String::new(),
                });
            }
            Panel::Git if !self.root.commits.is_loaded() => {
                let limit = self.root.commits.limit();
                self.start_job(Job::LoadHistory { limit });
            }
            Panel::PullRequest if !self.root.pull_request.is_loaded() => self.load_pull_request(),
            _ => {}
        }
    }

    fn show_panel(&mut self, panel: Panel) {
        self.panel = panel;
        self.panes.focus_on(Focus::Panel);
        self.load_panel();
        match panel {
            Panel::Search => self.focus_query(),
            Panel::Git if self.root.git_tab == GitTab::Changes => {
                self.root.changes.is_writing_message = false;
            }
            _ => {}
        }
        self.effects.push(Effect::SaveState);
    }

    /// Starts Neovim and the shell for the panes that show, and keeps them as
    /// large as their panes.
    fn fit_processes(&mut self) {
        if self.window.is_empty() {
            return;
        }
        let areas = self.areas();
        let root = self.root_path.clone();
        if let Some(area) = areas.editor.map(inside)
            && !self.root.editor.is_broken
        {
            let size = (area.width, area.height);
            let previous = self.root.editor.size.replace(size);
            let (width, height) = size;
            if previous.is_none() {
                self.effects.push(Effect::StartEditor {
                    root: root.clone(),
                    width,
                    height,
                });
            } else if previous != Some(size) {
                self.call_editor(EditorCall::Resize { width, height });
            }
        }
        if let Some(area) = areas.terminal.map(inside) {
            self.fit_shell(root, area.width, area.height);
        }
    }

    fn call_editor(&mut self, call: EditorCall) {
        self.editor_effects.push(Effect::Editor {
            root: self.root_path.clone(),
            call,
        });
    }

    fn command_editor(&mut self, command: EditorCommand) {
        self.call_editor(EditorCall::Command(command));
    }

    fn is_editor_running(&self) -> bool {
        self.root.editor.size.is_some()
    }

    fn adjust_width(&mut self, is_wider: bool) {
        self.widths.adjust(self.panes.focus().pane(), is_wider);
        self.effects.push(Effect::SaveState);
    }

    fn toggle_pane(&mut self, pane: Pane) {
        self.panes.toggle(pane);
        if pane == Pane::Panel {
            self.load_panel();
        }
        self.effects.push(Effect::SaveState);
    }
}
