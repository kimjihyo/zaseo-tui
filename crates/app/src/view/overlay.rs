use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Style, Stylize as _};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr as _;

use super::list::List;
use super::text::{bold, cut, printable, span, spread, truncate, wrap};
use super::{list, theme};
use crate::input::keymap::{BINDINGS, Context};
use crate::state::app::{App, Hit, HitTarget};
use crate::state::list::ListCursor;
use crate::state::overlay::{Confirm, Overlay, Picker, Prompt};

const DIALOG_WIDTH: u16 = 70;
const PICKER_WIDTH: u16 = 90;
const PICKER_HEIGHT: u16 = 24;

/// Puts the terminal's cursor inside an area, which also places the input
/// method's window.
pub(super) fn place_cursor(frame: &mut Frame, area: Rect, row: usize, column: usize) {
    let clamp = |value: usize, size: u16| {
        u16::try_from(value)
            .unwrap_or(u16::MAX)
            .min(size.saturating_sub(1))
    };
    frame.set_cursor_position(Position::new(
        area.x + clamp(column, area.width),
        area.y + clamp(row, area.height),
    ));
}

pub(super) fn draw(app: &mut App, frame: &mut Frame) {
    let Some(mut overlay) = app.overlay.take() else {
        return;
    };
    match &mut overlay {
        Overlay::Confirm(confirm) => draw_confirm(app, frame, confirm),
        Overlay::Prompt(prompt) => draw_prompt(app, frame, prompt),
        Overlay::Picker(picker) => draw_picker(app, frame, picker),
        Overlay::Help(cursor) => draw_help(app, frame, cursor),
    }
    app.overlay = Some(overlay);
}

/// Opens a box over everything and returns the space inside.
fn open_box(app: &mut App, frame: &mut Frame, title: &str, width: u16, height: u16) -> Rect {
    let window = frame.area();
    let width = width.min(window.width.saturating_sub(4));
    let height = (height + 2).min(window.height.saturating_sub(2));
    let area = Rect::new(
        window.x + (window.width - width) / 2,
        window.y + (window.height - height) / 4,
        width,
        height,
    );
    let title = truncate(&printable(title), usize::from(width.saturating_sub(4)));
    let block = Block::new()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme::BORDER_FOCUSED))
        .title(format!(" {title} ").fg(theme::TEXT))
        .bg(theme::BACKGROUND);
    let inside = block.inner(area);
    app.hits.push(Hit {
        area: window,
        target: HitTarget::Overlay,
    });
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    Rect {
        x: inside.x + 1,
        width: inside.width.saturating_sub(2),
        ..inside
    }
}

fn hint(text: &'static str) -> Line<'static> {
    Line::from(span(text, theme::DISABLED))
}

fn draw_confirm(app: &mut App, frame: &mut Frame, confirm: &Confirm) {
    let width = usize::from(DIALOG_WIDTH - 4);
    let mut lines = wrap(&[span(printable(&confirm.question), theme::TEXT)], width);
    lines.push(Line::default());
    lines.push(hint("y yes · n no"));
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let area = open_box(app, frame, "Are you sure?", DIALOG_WIDTH, height);
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_prompt(app: &mut App, frame: &mut Frame, prompt: &Prompt) {
    let window = frame.area();
    let width = DIALOG_WIDTH.min(window.width.saturating_sub(4)) - 4;
    let wrapped = prompt.text.wrap(usize::from(width));
    let rows = u16::try_from(wrapped.rows.len()).unwrap_or(u16::MAX);
    let area = open_box(
        app,
        frame,
        &prompt.title,
        DIALOG_WIDTH,
        rows.saturating_add(2),
    );
    let text_height = area.height.saturating_sub(2).max(1);
    let first = wrapped.first_row(text_height);
    let text_area = Rect {
        height: text_height,
        ..area
    };
    let shown = wrapped.rows.iter().skip(first);
    let lines: Vec<Line> = shown
        .map(|row| Line::from(span(row.clone(), theme::TEXT)))
        .collect();
    frame.render_widget(Paragraph::new(lines), text_area);
    let hint_area = Rect {
        y: area.bottom().saturating_sub(1),
        height: 1,
        ..area
    };
    let text = if prompt.takes_lines {
        "enter done · alt-enter new line · esc cancel"
    } else {
        "enter done · esc cancel"
    };
    frame.render_widget(hint(text), hint_area);
    place_cursor(
        frame,
        text_area,
        wrapped.cursor_row - first,
        wrapped.cursor_column,
    );
}

fn draw_picker(app: &mut App, frame: &mut Frame, picker: &mut Picker) {
    let area = open_box(app, frame, picker.title, PICKER_WIDTH, PICKER_HEIGHT);
    let query = picker.query.wrap(usize::from(u16::MAX));
    let text = query.rows.first().cloned().unwrap_or_default();
    let query_area = Rect { height: 1, ..area };
    frame.render_widget(
        Line::from(vec![span("❯ ", theme::ACCENT), span(text, theme::TEXT)]),
        query_area,
    );
    let rows_area = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..area
    };
    if picker.is_loading {
        list::draw_message(frame, rows_area, "Loading…");
    } else if picker.shown_count() == 0 {
        list::draw_message(frame, rows_area, "Nothing matches");
    }
    let mut cursor = picker.cursor.clone();
    let items: Vec<_> = picker.shown().collect();
    list::draw(
        frame,
        &mut cursor,
        &mut app.hits,
        List {
            area: rows_area,
            length: items.len(),
            is_focused: true,
        },
        HitTarget::OverlayRow,
        |index, width| {
            let Some(item) = items.get(index) else {
                return Line::default();
            };
            let mark = if item.is_current { "● " } else { "  " };
            let label = printable(&item.label);
            let room = width.saturating_sub(label.width() + 6);
            let detail = truncate(&printable(&item.detail), room);
            spread(
                vec![span(mark, theme::ACCENT), span(label, theme::TEXT)],
                vec![span(detail, theme::MUTED)],
                width,
            )
        },
    );
    drop(items);
    picker.cursor = cursor;
    place_cursor(frame, query_area, 0, query.cursor_column + 2);
}

fn draw_help(app: &mut App, frame: &mut Frame, cursor: &mut ListCursor) {
    let mut lines: Vec<Vec<Span<'static>>> = Vec::new();
    for context in Context::ALL {
        let title = bold(context.title(), theme::HEADING);
        lines.push(vec![title]);
        for binding in BINDINGS.iter().filter(|binding| binding.context == context) {
            lines.push(vec![
                span(format!("  {:<30}", binding.keys), theme::ACCENT),
                span(binding.help, theme::TEXT),
            ]);
        }
        lines.push(Vec::new());
    }
    let height = frame.area().height;
    let area = open_box(app, frame, "Shortcuts", PICKER_WIDTH, height);
    list::draw(
        frame,
        cursor,
        &mut app.hits,
        List {
            area,
            length: lines.len(),
            is_focused: true,
        },
        |_| HitTarget::Overlay,
        |index, width| Line::from(cut(lines.get(index).cloned().unwrap_or_default(), width)),
    );
}
