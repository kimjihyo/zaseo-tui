use ratatui::layout::{Constraint, Layout, Rect};

use super::panes::{Pane, Panes};

/// Columns each pane asks for. The editor takes what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Widths {
    pub workspaces: u16,
    pub panel: u16,
    /// Share of the chat, in percent of what it splits with the editor.
    pub chat_percent: u16,
}

const MINIMUM_WIDTH: u16 = 16;
const STEP: u16 = 4;
const TERMINAL_PERCENT: u16 = 35;

impl Default for Widths {
    fn default() -> Self {
        Self {
            workspaces: 32,
            panel: 40,
            chat_percent: 42,
        }
    }
}

impl Widths {
    pub fn adjust(&mut self, pane: Pane, is_wider: bool) {
        let step = |value: u16, low: u16, high: u16| {
            let value = if is_wider {
                value.saturating_add(STEP)
            } else {
                value.saturating_sub(STEP)
            };
            value.clamp(low, high)
        };
        match pane {
            Pane::Workspaces => self.workspaces = step(self.workspaces, MINIMUM_WIDTH, 80),
            Pane::Panel => self.panel = step(self.panel, MINIMUM_WIDTH, 120),
            Pane::Chat => self.chat_percent = step(self.chat_percent, 20, 80),
            Pane::Editor | Pane::Terminal => self.adjust(Pane::Chat, !is_wider),
        }
    }
}

/// Where everything goes, borders included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Areas {
    pub workspaces: Option<Rect>,
    pub chat: Option<Rect>,
    pub panel: Option<Rect>,
    pub editor: Option<Rect>,
    pub terminal: Option<Rect>,
    pub status_bar: Rect,
}

impl Areas {
    pub fn new(window: Rect, panes: &Panes, widths: Widths) -> Self {
        let [body, status_bar] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(window);
        let shown = shown_panes(window.width, panes, widths);
        let is_shown = |pane: Pane| shown.contains(&pane);
        let has_editor_column = is_shown(Pane::Editor) || is_shown(Pane::Terminal);
        let has_chat = is_shown(Pane::Chat);
        let has_filler = has_editor_column || has_chat;

        // Without the chat or the editor to take the rest, a list does.
        let fixed = |width: u16, is_last: bool| {
            if is_last && !has_filler {
                Constraint::Min(width)
            } else {
                Constraint::Max(width)
            }
        };
        let mut columns = Vec::new();
        if is_shown(Pane::Workspaces) {
            let is_last = !is_shown(Pane::Panel);
            columns.push((Column::Workspaces, fixed(widths.workspaces, is_last)));
        }
        if has_chat {
            columns.push((Column::Chat, Constraint::Fill(widths.chat_percent.max(1))));
        }
        if is_shown(Pane::Panel) {
            columns.push((Column::Panel, fixed(widths.panel, true)));
        }
        if has_editor_column {
            let share = 100_u16.saturating_sub(widths.chat_percent).max(1);
            columns.push((Column::Editor, Constraint::Fill(share)));
        }

        let rects =
            Layout::horizontal(columns.iter().map(|(_, constraint)| *constraint)).split(body);
        let mut areas = Self {
            status_bar,
            ..Self::default()
        };
        for ((column, _), rect) in columns.iter().zip(rects.iter()) {
            match column {
                Column::Workspaces => areas.workspaces = Some(*rect),
                Column::Chat => areas.chat = Some(*rect),
                Column::Panel => areas.panel = Some(*rect),
                Column::Editor => {
                    areas.split_editor(*rect, is_shown(Pane::Editor), is_shown(Pane::Terminal));
                }
            }
        }
        areas
    }

    fn split_editor(&mut self, rect: Rect, has_editor: bool, has_terminal: bool) {
        match (has_editor, has_terminal) {
            (true, true) => {
                let [editor, terminal] = Layout::vertical([
                    Constraint::Fill(100 - TERMINAL_PERCENT),
                    Constraint::Fill(TERMINAL_PERCENT),
                ])
                .areas(rect);
                self.editor = Some(editor);
                self.terminal = Some(terminal);
            }
            (true, false) => self.editor = Some(rect),
            _ => self.terminal = Some(rect),
        }
    }
}

/// A narrow window shows only the open panes it has room for, and always the
/// one with the keyboard.
fn shown_panes(width: u16, panes: &Panes, widths: Widths) -> Vec<Pane> {
    let needed = |pane: Pane| match pane {
        Pane::Workspaces => widths.workspaces,
        Pane::Chat => 30,
        Pane::Panel => widths.panel,
        Pane::Editor => 40,
        Pane::Terminal => 0,
    };
    let focused = panes.focus().pane();
    let first_to_go = if focused == Pane::Panel {
        [Pane::Workspaces, Pane::Chat, Pane::Panel, Pane::Editor]
    } else {
        [Pane::Workspaces, Pane::Panel, Pane::Editor, Pane::Chat]
    };
    let is_in_focused_column =
        |pane: Pane| pane == focused || (pane == Pane::Editor && focused == Pane::Terminal);
    let mut shown: Vec<Pane> = panes.open_panes().collect();
    for pane in first_to_go {
        let total: u16 = shown.iter().map(|pane| needed(*pane)).sum();
        if total <= width {
            break;
        }
        if !is_in_focused_column(pane) {
            let goes_too = |other: Pane| pane == Pane::Editor && other == Pane::Terminal;
            shown.retain(|other| *other != pane && !goes_too(*other));
        }
    }
    shown
}

#[derive(Clone, Copy)]
enum Column {
    Workspaces,
    Chat,
    Panel,
    Editor,
}

/// The space inside a pane's border.
pub fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::panes::Focus;

    fn areas(panes: Vec<Pane>) -> Areas {
        Areas::new(
            Rect::new(0, 0, 200, 50),
            &Panes::new(panes),
            Widths::default(),
        )
    }

    #[test]
    fn open_panes_fill_the_window_side_by_side() {
        let areas = areas(Pane::ALL.to_vec());
        let columns = [areas.workspaces, areas.chat, areas.panel, areas.editor];
        let mut x = 0;
        for column in columns.into_iter().flatten() {
            assert_eq!(column.x, x);
            x += column.width;
        }
        assert_eq!(x, 200);
        let (editor, terminal) = (areas.editor.unwrap(), areas.terminal.unwrap());
        assert_eq!(editor.height + terminal.height, 49);
    }

    #[test]
    fn a_pane_alone_takes_the_whole_window() {
        for pane in Pane::ALL {
            let areas = areas(vec![pane]);
            let shown = [
                areas.workspaces,
                areas.chat,
                areas.panel,
                areas.editor,
                areas.terminal,
            ];
            let shown: Vec<Rect> = shown.into_iter().flatten().collect();
            assert_eq!(shown, [Rect::new(0, 0, 200, 49)], "{pane:?}");
        }
    }

    fn shown(width: u16, focus: Focus) -> Vec<Pane> {
        let mut panes = Panes::new(Pane::ALL.to_vec());
        panes.focus_on(focus);
        shown_panes(width, &panes, Widths::default())
    }

    #[test]
    fn a_narrow_window_keeps_the_focused_pane_and_what_goes_with_it() {
        use Pane::{Chat, Editor, Panel, Terminal, Workspaces};
        assert_eq!(shown(150, Focus::Composer), Pane::ALL);
        assert_eq!(shown(120, Focus::Composer), [Chat, Panel, Editor, Terminal]);
        assert_eq!(shown(80, Focus::Composer), [Chat, Editor, Terminal]);
        assert_eq!(shown(60, Focus::Composer), [Chat]);
        assert_eq!(shown(80, Focus::Panel), [Panel, Editor, Terminal]);
        assert_eq!(shown(80, Focus::Workspaces), [Workspaces, Chat]);
        assert_eq!(shown(50, Focus::Terminal), [Editor, Terminal]);
    }

    #[test]
    fn two_lists_leave_no_gap() {
        let areas = areas(vec![Pane::Workspaces, Pane::Panel]);
        assert_eq!(areas.workspaces.unwrap().width, 32);
        assert_eq!(areas.panel.unwrap().right(), 200);
    }

    #[test]
    fn widening_the_editor_narrows_the_chat() {
        let mut widths = Widths::default();
        widths.adjust(Pane::Editor, true);
        assert_eq!(widths.chat_percent, 38);
        widths.adjust(Pane::Chat, true);
        assert_eq!(widths, Widths::default());
        for _ in 0..50 {
            widths.adjust(Pane::Panel, false);
        }
        assert_eq!(widths.panel, MINIMUM_WIDTH);
    }
}
