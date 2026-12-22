use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::theme;
use crate::state::app::{Hit, HitTarget};
use crate::state::list::ListCursor;

/// Columns the row numbers take.
pub(super) const GUTTER: u16 = 4;

#[derive(Clone, Copy)]
pub(super) struct List {
    pub area: Rect,
    pub length: usize,
    pub is_focused: bool,
}

/// Draws a list with Vim's relative row numbers. `row` makes only the rows
/// that show, for the width it is given.
pub(super) fn draw(
    frame: &mut Frame,
    cursor: &mut ListCursor,
    hits: &mut Vec<Hit>,
    List {
        area,
        length,
        is_focused,
    }: List,
    target: impl Fn(usize) -> HitTarget,
    row: impl Fn(usize, usize) -> Line<'static>,
) {
    cursor.fit(length, usize::from(area.height));
    let text_width = usize::from(area.width.saturating_sub(GUTTER));
    let rows = (cursor.offset()..length).zip(area.rows());
    for (index, area) in rows {
        let is_selected = index == cursor.selected();
        let number = cursor.row_number(index);
        let number_color = if is_selected {
            theme::LINE_NUMBER_ACTIVE
        } else {
            theme::LINE_NUMBER
        };
        let mut line = row(index, text_width);
        line.spans.insert(
            0,
            Span::styled(format!("{number:>3} "), Style::new().fg(number_color)),
        );
        let background = match (is_selected, is_focused) {
            (true, true) => theme::SELECTED,
            (true, false) => theme::SELECTED_UNFOCUSED,
            (false, _) => Color::Reset,
        };
        let paragraph = if is_selected {
            Paragraph::new(line).bg(background)
        } else {
            Paragraph::new(line)
        };
        frame.render_widget(paragraph, area);
        hits.push(Hit {
            area,
            target: target(index),
        });
    }
}

/// A line of text where a list has nothing to show.
pub(super) fn draw_message(frame: &mut Frame, area: Rect, text: &str) {
    let paragraph = Paragraph::new(text.to_string())
        .wrap(ratatui::widgets::Wrap { trim: true })
        .fg(theme::MUTED);
    let area = Rect {
        x: area.x.saturating_add(1),
        width: area.width.saturating_sub(2),
        ..area
    };
    frame.render_widget(paragraph, area);
}
