//! The list that is narrowed by typing, drawn like VS Code's.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_segmentation::UnicodeSegmentation as _;

use super::file_icon::file_icon;
use super::overlay::{open_box, place_cursor};
use super::text::{input_rows, printable, span, spread};
use super::{list, theme};
use crate::state::app::{App, Hit, HitTarget};
use crate::state::overlay::{Picked, Picker, PickerItem, PickerKind, Shown};

const WIDTH: u16 = 110;
const HEIGHT: u16 = 24;

pub(super) fn draw(app: &mut App, frame: &mut Frame, picker: &mut Picker) {
    let area = open_box(app, frame, picker.title, WIDTH, HEIGHT);
    let query = picker.query.wrap(usize::from(u16::MAX));
    let mut line = input_rows(&query).next().unwrap_or_default();
    line.spans.insert(0, span("❯ ", theme::ACCENT));
    let query_area = Rect {
        height: area.height.min(1),
        ..area
    };
    frame.render_widget(Paragraph::new(line).bg(theme::BACKGROUND), query_area);
    let rows_area = Rect {
        y: area.y + query_area.height,
        height: area.height - query_area.height,
        ..area
    };
    if picker.is_loading {
        list::draw_message(frame, rows_area, "Loading…");
    } else if picker.shown_count() == 0 {
        list::draw_message(frame, rows_area, "Nothing matches");
    }
    let count = picker.shown_count();
    picker.cursor.fit(count, usize::from(rows_area.height));
    let offset = picker.cursor.offset();
    let mut above = offset
        .checked_sub(1)
        .and_then(|index| picker.shown().nth(index))
        .map(|shown| shown.item);
    for ((index, shown), row) in picker
        .shown()
        .enumerate()
        .skip(offset)
        .zip(rows_area.rows())
    {
        let is_selected = index == picker.cursor.selected();
        let note = match picker.kind {
            PickerKind::Files => group(shown.item, above),
            _ => &shown.item.note,
        };
        let line = row_line(shown, note, is_selected, usize::from(row.width));
        let background = if is_selected {
            theme::PICKED
        } else {
            theme::WIDGET
        };
        frame.render_widget(Paragraph::new(line).bg(background), row);
        app.hits.push(Hit {
            area: row,
            target: HitTarget::OverlayRow(index),
        });
        above = Some(shown.item);
    }
    place_cursor(frame, query_area, 0, query.cursor_column + 2);
}

/// Names a group of files on its first row.
fn group<'a>(item: &'a PickerItem, above: Option<&PickerItem>) -> &'a str {
    if above.is_some_and(|above| above.note == item.note) {
        ""
    } else if item.note.is_empty() {
        "file results"
    } else {
        &item.note
    }
}

struct Colors {
    text: Color,
    muted: Color,
    matched: Color,
}

const COLORS: Colors = Colors {
    text: theme::TEXT,
    muted: theme::MUTED,
    matched: theme::ACCENT,
};

const SELECTED_COLORS: Colors = Colors {
    text: theme::PICKED_TEXT,
    muted: theme::PICKED_MUTED,
    matched: theme::PICKED_TEXT,
};

fn row_line(shown: Shown, note: &str, is_selected: bool, width: usize) -> Line<'static> {
    let colors = if is_selected { SELECTED_COLORS } else { COLORS };
    let item = shown.item;
    let icon = match &item.value {
        Picked::File(_) => file_icon(&item.label),
        _ => Span::raw(if item.is_current { "●" } else { " " }),
    };
    let icon = if is_selected {
        icon.fg(colors.text)
    } else {
        icon
    };
    let mut left = vec![icon, Span::raw(" ")];
    let label = Style::new().fg(colors.text);
    left.extend(marked(
        &item.label,
        shown.label_matches,
        label,
        colors.matched,
    ));
    if !item.description.is_empty() {
        left.push(Span::raw("  "));
        let description = Style::new().fg(colors.muted);
        left.extend(marked(
            &item.description,
            shown.description_matches,
            description,
            colors.matched,
        ));
    }
    let right = if note.is_empty() {
        Vec::new()
    } else {
        vec![span(printable(note), colors.muted)]
    };
    spread(left, right, width)
}

/// A text with some of its graphemes standing out.
fn marked(text: &str, matches: &[usize], style: Style, color: Color) -> Vec<Span<'static>> {
    let matched = Style::new().fg(color).add_modifier(Modifier::BOLD);
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (index, grapheme) in text.graphemes(true).enumerate() {
        let is_match = matches.binary_search(&index).is_ok();
        let style = if is_match { matched } else { style };
        let grapheme = printable(grapheme);
        match spans.last_mut() {
            Some(last) if last.style == style => last.content.to_mut().push_str(&grapheme),
            _ => spans.push(Span::styled(grapheme, style)),
        }
    }
    spans
}
