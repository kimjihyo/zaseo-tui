use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;

use super::list::List;
use super::text::{cut, span};
use super::{list, theme};
use crate::state::app::{App, HitTarget};
use crate::state::panes::Focus;
use crate::state::project::ProjectRow;

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let is_focused = app.panes.focus() == Focus::Panel;
    let mut cursor = app.root.project.cursor.clone();
    let rows = app.root.project.rows();
    if rows.is_empty() {
        let is_loaded = app.root.project.is_loaded();
        let message = if is_loaded {
            "This directory is empty"
        } else {
            "Loading…"
        };
        list::draw_message(frame, area, message);
        return;
    }
    let mut hits = std::mem::take(&mut app.hits);
    list::draw(
        frame,
        &mut cursor,
        &mut hits,
        List {
            area,
            length: rows.len(),
            is_focused,
        },
        HitTarget::PanelRow,
        |index, width| {
            rows.get(index)
                .map_or_else(Line::default, |row| row_line(app, row, width))
        },
    );
    app.hits = hits;
    app.root.project.cursor = cursor;
}

fn row_line(app: &App, row: &ProjectRow, width: usize) -> Line<'static> {
    let change = app.root.changes.change_of(&row.entry.path);
    let is_active = app.root.editor.active_file.as_deref() == Some(&row.entry.path);
    let color = if row.entry.is_ignored {
        theme::DISABLED
    } else if let Some(change) = change {
        theme::change(change)
    } else if is_active {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    let chevron = match (row.entry.is_directory, row.is_expanded) {
        (true, true) => "▾ ",
        (true, false) => "▸ ",
        (false, _) => "  ",
    };
    let spans = vec![
        span("  ".repeat(row.depth), theme::MUTED),
        span(chevron, theme::MUTED),
        span(row.name().to_string(), color),
    ];
    Line::from(cut(spans, width))
}
