use ratatui::layout::{Constraint, Layout, Rect};

use super::panes::{Pane, Panes};

/// Columns each pane asks for. The editor takes what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Widths {
    pub workspaces: u16,
    pub panel: u16,
    /// The chat's part of what it splits with the editor, out of
    /// [`WHOLE_SHARE`]. Percents would make a dragged border jump.
    pub chat_share: u16,
}

const MINIMUM_WIDTH: u16 = 16;
const STEP: u16 = 4;
const WHOLE_SHARE: u16 = 10_000;
const SHARE_STEP: u16 = 400;
const TERMINAL_PERCENT: u16 = 35;

impl Default for Widths {
    fn default() -> Self {
        Self {
            workspaces: 32,
            panel: 40,
            chat_share: 4_200,
        }
    }
}

impl Widths {
    pub fn adjust(&mut self, pane: Pane, is_wider: bool) {
        // Never past a limit, though the mouse may have gone past it already.
        let step = |value: u16, step: u16, low: u16, high: u16| {
            if is_wider {
                (value + step).min(high).max(value)
            } else {
                value.saturating_sub(step).max(low).min(value)
            }
        };
        match pane {
            Pane::Workspaces => self.workspaces = step(self.workspaces, STEP, MINIMUM_WIDTH, 80),
            Pane::Panel => self.panel = step(self.panel, STEP, MINIMUM_WIDTH, 120),
            Pane::Chat => self.chat_share = step(self.chat_share, SHARE_STEP, 2_000, 8_000),
            Pane::Editor | Pane::Terminal => self.adjust(Pane::Chat, !is_wider),
        }
    }

    /// Moves the border between two columns as near to `x` as it can go: both
    /// keep a minimum, and no pane may have to hide for want of room.
    pub fn move_divider(self, window: Rect, panes: &Panes, divider: Divider, x: u16) -> Self {
        let columns = Areas::new(window, panes, self).columns();
        let index = columns.iter().position(|(column, _)| *column == divider.0);
        let Some([(_, left), (_, right)]) = index.and_then(|index| columns.get(index..index + 2))
        else {
            return self;
        };
        let shown = shown_panes(window.width, panes, self);
        let border = left.right();
        (0..x.abs_diff(border))
            .map(|back| if x > border { x - back } else { x + back })
            .filter(|x| *x >= left.x + MINIMUM_WIDTH && *x + MINIMUM_WIDTH <= right.right())
            .map(|x| self.with_border_at(&columns, divider, x))
            .find(|widths| shown_panes(window.width, panes, *widths) == shown)
            .unwrap_or(self)
    }

    /// The widths that leave every other border where it is.
    fn with_border_at(self, columns: &[(Column, Rect)], divider: Divider, x: u16) -> Self {
        let is_after = |other: &(Column, Rect)| other.0 == divider.0;
        let right = columns.iter().skip_while(|it| !is_after(it)).nth(1);
        let width = |wanted: Column| {
            let (column, area) = columns.iter().find(|(column, _)| *column == wanted)?;
            Some(if *column == divider.0 {
                x - area.x
            } else if right.is_some_and(|(right, _)| right == column) {
                area.right() - x
            } else {
                area.width
            })
        };
        let mut widths = self;
        let (chat, editor) = (width(Column::Chat), width(Column::Editor));
        if let Some(workspaces) = width(Column::Workspaces) {
            widths.workspaces = workspaces;
        }
        // Next to nothing but the workspaces, the panel takes what is left.
        if let Some(panel) = width(Column::Panel).filter(|_| chat.or(editor).is_some()) {
            widths.panel = panel;
        }
        if let (Some(chat), Some(editor)) = (chat, editor) {
            let share = u32::from(chat) * u32::from(WHOLE_SHARE) / u32::from(chat + editor).max(1);
            widths.chat_share = u16::try_from(share).unwrap_or(WHOLE_SHARE);
        }
        widths
    }
}

/// The border on the right of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divider(Column);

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
            columns.push((Column::Chat, Constraint::Fill(widths.chat_share.max(1))));
        }
        if is_shown(Pane::Panel) {
            columns.push((Column::Panel, fixed(widths.panel, true)));
        }
        if has_editor_column {
            let share = WHOLE_SHARE.saturating_sub(widths.chat_share).max(1);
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

    /// The columns that show, from left to right.
    fn columns(&self) -> Vec<(Column, Rect)> {
        let editor = match (self.editor, self.terminal) {
            (Some(editor), Some(terminal)) => Some(editor.union(terminal)),
            (editor, terminal) => editor.or(terminal),
        };
        [
            (Column::Workspaces, self.workspaces),
            (Column::Chat, self.chat),
            (Column::Panel, self.panel),
            (Column::Editor, editor),
        ]
        .into_iter()
        .filter_map(|(column, area)| Some((column, area?)))
        .collect()
    }

    /// The borders that can be dragged, with the cells they take: the edges of
    /// both columns next to them.
    pub fn dividers(&self) -> Vec<(Divider, Rect)> {
        let columns = self.columns();
        let lefts = columns.iter().take(columns.len().saturating_sub(1));
        lefts
            .map(|(column, area)| {
                let cells = Rect {
                    x: area.right().saturating_sub(1),
                    width: 2,
                    ..*area
                };
                (Divider(*column), cells)
            })
            .collect()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        assert_eq!(widths.chat_share, 3_800);
        widths.adjust(Pane::Chat, true);
        assert_eq!(widths, Widths::default());
        for _ in 0..50 {
            widths.adjust(Pane::Panel, false);
        }
        assert_eq!(widths.panel, MINIMUM_WIDTH);
    }

    const WINDOW: Rect = Rect::new(0, 0, 200, 50);

    /// Where the borders are after one was dragged.
    fn drag(open: &[Pane], index: usize, x: u16) -> Vec<u16> {
        let panes = Panes::new(open.to_vec());
        let borders = |widths| {
            let dividers = Areas::new(WINDOW, &panes, widths).dividers();
            dividers
                .into_iter()
                .map(|(divider, cells)| (divider, cells.x + 1))
        };
        let widths = Widths::default();
        let (divider, _) = borders(widths).nth(index).unwrap();
        let widths = widths.move_divider(WINDOW, &panes, divider, x);
        borders(widths).map(|(_, border)| border).collect()
    }

    #[test]
    fn a_dragged_border_moves_and_the_others_stay() {
        let all = &Pane::ALL;
        assert_eq!(drag(all, 0, 32), [32, 86, 126], "where they start");
        for x in 20..60 {
            assert_eq!(drag(all, 0, x), [x, 86, 126]);
            assert_eq!(drag(all, 1, x + 40), [32, x + 40, 126]);
            assert_eq!(drag(all, 2, x + 90), [32, 86, x + 90]);
        }
        use Pane::{Chat, Editor, Panel, Terminal, Workspaces};
        assert_eq!(drag(&[Workspaces, Panel], 0, 70), [70]);
        assert_eq!(drag(&[Chat, Panel], 0, 70), [70]);
        assert_eq!(drag(&[Chat, Terminal], 0, 70), [70]);
        assert_eq!(drag(&[Workspaces, Panel, Editor], 0, 50), [50, 72]);
        assert_eq!(drag(&[Workspaces, Editor], 0, 50), [50]);
    }

    #[test]
    fn a_border_dragged_too_far_stops_before_a_pane_would_go() {
        let all = &Pane::ALL;
        assert_eq!(drag(all, 0, 0), [MINIMUM_WIDTH, 86, 126]);
        assert_eq!(drag(all, 0, 199), [70, 86, 126]);
        assert_eq!(drag(all, 2, 199), [32, 86, 184]);
        assert_eq!(drag(&[Pane::Chat, Pane::Editor], 0, 0), [MINIMUM_WIDTH]);
    }
}
