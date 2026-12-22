//! What the mouse does while its button is down.

use std::time::Duration;

use ratatui::layout::Position;

use super::super::event::{Mouse, MouseKind, Timer};
use super::super::job::Effect;
use super::super::layout::Divider;
use super::super::panes::Focus;
use super::super::selection::Selection;
use super::App;
use super::mouse::{Hit, HitTarget};
use crate::input::motion::Motion;

/// Time between two lines while the mouse is held above or below the text.
const SCROLL_STEP: Duration = Duration::from_millis(40);

#[derive(Debug, Clone)]
pub(super) enum Drag {
    /// A click until the mouse moves.
    Click {
        at: Position,
        target: HitTarget,
        selection: Selection,
    },
    Select,
    SelectInput,
    Resize {
        divider: Divider,
        /// From the mouse to the border, which is as wide as two cells.
        offset: u16,
    },
}

impl App {
    /// Whether the button went down on something it can drag over.
    pub(super) fn begin_drag(&mut self, hit: &Hit, mouse: Mouse) -> bool {
        let at = Position::new(mouse.column, mouse.row);
        match &hit.target {
            HitTarget::Focus(Focus::History) | HitTarget::Fold(_) | HitTarget::Picture(_) => {
                let chat = self.shown_chat();
                let Some(selection) = Selection::new(chat, &self.chats.shown_text, at) else {
                    return false;
                };
                self.drag = Some(Drag::Click {
                    at,
                    target: hit.target.clone(),
                    selection,
                });
                true
            }
            HitTarget::Focus(Focus::Composer) => {
                let input = self.chats.shown_input;
                if !input.is_some_and(|input| input.area.contains(at)) {
                    return false;
                }
                self.panes.focus_on(Focus::Composer);
                self.point_in_input(at, false);
                self.drag = Some(Drag::SelectInput);
                true
            }
            HitTarget::Divider(divider) => {
                self.drag = Some(Drag::Resize {
                    divider: *divider,
                    offset: hit.area.x + 1 - mouse.column.min(hit.area.x + 1),
                });
                true
            }
            _ => false,
        }
    }

    /// The border that the mouse holds.
    pub fn held_divider(&self) -> Option<Divider> {
        match &self.drag {
            Some(Drag::Resize { divider, .. }) => Some(*divider),
            _ => None,
        }
    }

    /// Whether the mouse went on with what its button went down on.
    pub(super) fn continue_drag(&mut self, mouse: Mouse) -> bool {
        let to = Position::new(mouse.column, mouse.row);
        let is_released = match mouse.kind {
            MouseKind::Drag => false,
            MouseKind::Release => true,
            // The button went up where the terminal didn't see it.
            MouseKind::Press => {
                self.drag = None;
                return false;
            }
            MouseKind::WheelUp | MouseKind::WheelDown => return false,
        };
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let drag = match drag {
            Drag::Click { at, target, .. } if at == to && is_released => {
                self.click(target);
                return true;
            }
            Drag::Click { at, .. } if at == to => drag,
            Drag::Click { selection, .. } => {
                self.chats.selection = Some(selection);
                self.drag_selection(to);
                Drag::Select
            }
            Drag::Select => {
                self.drag_selection(to);
                Drag::Select
            }
            Drag::SelectInput => {
                self.point_in_input(to, true);
                Drag::SelectInput
            }
            Drag::Resize { divider, offset } => {
                let x = to.x.saturating_add(offset);
                self.widths = self
                    .widths
                    .move_divider(self.window, &self.panes, divider, x);
                drag
            }
        };
        if !is_released {
            self.drag = Some(drag);
            return true;
        }
        match drag {
            Drag::Select => self.copy_selection(),
            Drag::Resize { .. } => self.effects.push(Effect::SaveState),
            Drag::Click { .. } | Drag::SelectInput => {}
        }
        true
    }

    fn drag_selection(&mut self, to: Position) {
        if let Some(selection) = &mut self.chats.selection {
            selection.drag_to(to);
        }
        if !self.is_drag_scrolling {
            self.scroll_under_drag();
        }
    }

    /// Goes on by itself while the mouse is held outside the text.
    pub(super) fn scroll_under_drag(&mut self) {
        self.is_drag_scrolling = false;
        let area = self.chats.shown_text.area;
        let selection = self.chats.selection.as_ref();
        let is_above = selection.and_then(|selection| selection.is_dragged_above(area));
        let Some(is_above) = is_above else { return };
        let chat = self.shown_chat();
        let top = self.chats.scroll_mut(&chat).top();
        let motion = if is_above { Motion::Up } else { Motion::Down };
        self.scroll_history(motion, None);
        if self.chats.scroll_mut(&chat).top() != top {
            self.is_drag_scrolling = true;
            self.effects.push(Effect::After {
                delay: SCROLL_STEP,
                timer: Timer::DragScroll,
            });
        }
    }

    fn copy_selection(&mut self) {
        if let Some(selection) = &mut self.chats.selection {
            selection.release();
            self.say("Copied the selection");
        }
    }

    /// Copies what is selected in the input, or else in the history.
    pub(super) fn copy_selected(&mut self) {
        let typed = self.focused_text().and_then(|text| text.selected_text());
        match typed {
            Some(text) => self.effects.push(Effect::Copy(text)),
            None => self.copy_selection(),
        }
    }

    fn point_in_input(&mut self, point: Position, is_selecting: bool) {
        let Some(input) = self.chats.shown_input else {
            return;
        };
        let row = match point.y.checked_sub(input.area.y) {
            Some(row) => input.first_row + usize::from(row.min(input.area.height)),
            None => input.first_row.saturating_sub(1),
        };
        let column = usize::from(point.x.saturating_sub(input.area.x));
        let chat = self.shown_chat();
        let width = usize::from(input.area.width);
        let draft = self.chats.draft_mut(&chat);
        draft.point_at(width, row, column, is_selecting);
    }
}
