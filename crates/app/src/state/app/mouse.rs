use std::path::PathBuf;

use ratatui::layout::{Position, Rect};

use super::super::action::Action;
use super::super::chats::ChatId;
use super::super::event::{Mouse, MouseKind};
use super::super::job::Effect;
use super::super::layout::{Divider, inside};
use super::super::panel::Panel;
use super::super::panes::{Focus, Pane};
use super::super::root::GitTab;
use super::super::search::Field;
use super::App;
use crate::input::motion::Motion;

/// A place on the screen that does something when clicked. The last one drawn
/// over a point wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub area: Rect,
    pub target: HitTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    Focus(Focus),
    WorkspaceRow(usize),
    ArchiveWorkspace(usize),
    ChatTab(ChatId),
    Fold(String),
    Picture(PathBuf),
    Choice(usize),
    PanelTab(Panel),
    GitTab(GitTab),
    PanelRow(usize),
    CommitMessage,
    SearchField(Field),
    PaneToggle(Pane),
    Divider(Divider),
    Button(Action),
    OverlayRow(usize),
    /// Takes the click so that nothing under it does.
    Overlay,
}

const WHEEL_LINES: usize = 3;

impl App {
    fn hit_at(&self, mouse: Mouse) -> Option<Hit> {
        let point = Position::new(mouse.column, mouse.row);
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.area.contains(point))
            .cloned()
    }

    pub(super) fn use_mouse(&mut self, mouse: Mouse) {
        if self.continue_drag(mouse) {
            return;
        }
        let is_press = mouse.kind == MouseKind::Press;
        if is_press {
            self.chats.selection = None;
        }
        let Some(hit) = self.hit_at(mouse) else {
            return;
        };
        if is_press && self.begin_drag(&hit, mouse) {
            return;
        }
        if let HitTarget::Focus(Focus::Editor) = hit.target {
            if is_press {
                self.panes.focus_on(Focus::Editor);
            }
            self.forward_to_editor(mouse, hit.area);
            return;
        }
        match mouse.kind {
            MouseKind::Press => self.click(hit.target),
            MouseKind::WheelUp => self.turn_wheel(&hit.target, true),
            MouseKind::WheelDown => self.turn_wheel(&hit.target, false),
            MouseKind::Drag | MouseKind::Release => {}
        }
    }

    fn forward_to_editor(&mut self, mouse: Mouse, area: Rect) {
        let content = inside(area);
        if !content.contains(Position::new(mouse.column, mouse.row)) {
            return;
        }
        let (button, action) = match mouse.kind {
            MouseKind::Press => ("left", "press"),
            MouseKind::Drag => ("left", "drag"),
            MouseKind::Release => ("left", "release"),
            MouseKind::WheelUp => ("wheel", "up"),
            MouseKind::WheelDown => ("wheel", "down"),
        };
        self.send_mouse_to_editor(
            button,
            action,
            mouse.row - content.y,
            mouse.column - content.x,
        );
    }

    pub(super) fn click(&mut self, target: HitTarget) {
        match target {
            HitTarget::Focus(focus) => self.panes.focus_on(focus),
            HitTarget::WorkspaceRow(index) => {
                self.panes.focus_on(Focus::Workspaces);
                self.workspaces.cursor.select(index);
                self.run(Action::OpenRow);
            }
            HitTarget::ArchiveWorkspace(index) => {
                self.panes.focus_on(Focus::Workspaces);
                self.workspaces.cursor.select(index);
                self.run(Action::ArchiveWorkspace);
            }
            HitTarget::ChatTab(chat) => self.show_chat(chat),
            HitTarget::Fold(id) => {
                self.chats.flip(id);
                self.hold_history();
            }
            HitTarget::Picture(path) => self.effects.push(Effect::OpenPicture(path)),
            HitTarget::Choice(index) => {
                self.panes.focus_on(Focus::Composer);
                self.chats.is_request_picked = true;
                if let Some(form) = &mut self.chats.form {
                    form.select(index);
                }
            }
            HitTarget::PanelTab(panel) => self.show_panel(panel),
            HitTarget::GitTab(tab) => {
                self.panes.focus_on(Focus::Panel);
                self.show_git_tab(tab);
            }
            HitTarget::PanelRow(index) => {
                self.panes.focus_on(Focus::Panel);
                self.root.search.editing = None;
                self.root.changes.is_writing_message = false;
                self.panel_list().0.select(index);
                self.run(Action::OpenRow);
            }
            HitTarget::CommitMessage => {
                self.panes.focus_on(Focus::Panel);
                self.root.changes.is_writing_message = true;
            }
            HitTarget::SearchField(field) => {
                self.panes.focus_on(Focus::Panel);
                self.root.search.editing = Some(field);
            }
            HitTarget::PaneToggle(pane) => self.toggle_pane(pane),
            HitTarget::Button(action) => self.run(action),
            HitTarget::OverlayRow(index) => self.click_overlay_row(index),
            HitTarget::Divider(_) | HitTarget::Overlay => {}
        }
    }

    fn turn_wheel(&mut self, target: &HitTarget, is_up: bool) {
        let motion = if is_up { Motion::Up } else { Motion::Down };
        let count = Some(WHEEL_LINES);
        match target {
            HitTarget::Focus(Focus::Workspaces)
            | HitTarget::WorkspaceRow(_)
            | HitTarget::ArchiveWorkspace(_) => {
                let length = self.workspaces.rows().len();
                self.workspaces.cursor.apply(motion, count, length);
            }
            HitTarget::Focus(Focus::History) | HitTarget::Fold(_) | HitTarget::Picture(_) => {
                self.scroll_history(motion, count);
            }
            HitTarget::Focus(Focus::Panel) | HitTarget::PanelRow(_) => {
                let (cursor, length) = self.panel_list();
                cursor.apply(motion, count, length);
                if self.is_history_shown() {
                    self.load_more_commits();
                }
            }
            HitTarget::Focus(Focus::Terminal) => {
                let lines = WHEEL_LINES.cast_signed();
                self.scroll_shell(if is_up { lines } else { -lines });
            }
            _ => {}
        }
    }
}
