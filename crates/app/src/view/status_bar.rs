use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

use super::text::{printable, span, spread};
use super::theme;
use crate::state::app::{App, Connection, Hit, HitTarget};
use crate::state::panes::Pane;

const TOGGLES: [(Pane, &str); 5] = [
    (Pane::Workspaces, "list"),
    (Pane::Chat, "chat"),
    (Pane::Panel, "panel"),
    (Pane::Editor, "editor"),
    (Pane::Terminal, "term"),
];

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let mut left = vec![Span::raw(" ")];
    let mut column = area.x + 1;
    for (pane, name) in TOGGLES {
        let is_open = app.panes.is_open(pane);
        let color = if is_open {
            theme::ACCENT
        } else {
            theme::DISABLED
        };
        let width = u16::try_from(name.len()).unwrap_or_default();
        app.hits.push(Hit {
            area: Rect::new(column, area.y, width, 1).intersection(area),
            target: HitTarget::PaneToggle(pane),
        });
        column += width + 1;
        left.push(span(format!("{name} "), color));
    }
    left.push(span("│ ", theme::BORDER));
    match &app.notice {
        Some(notice) => {
            let color = if notice.is_error {
                theme::ERROR
            } else {
                theme::SUCCESS
            };
            left.push(span(printable(&notice.text), color));
        }
        None => left.push(span(place(app), theme::MUTED)),
    }
    let mut right = Vec::new();
    if app.is_mid_sequence() {
        right.push(span("ctrl-a … ", theme::WARNING));
    }
    if app.panes.is_maximized() {
        right.push(span("maximized ", theme::WARNING));
    }
    match &app.connection {
        Connection::Connecting => right.push(span("connecting… ", theme::WARNING)),
        Connection::Lost(_) => right.push(span("paseo offline ", theme::ERROR)),
        Connection::Connected => {}
    }
    right.push(span("ctrl-a ? help ", theme::DISABLED));
    let line = spread(left, right, usize::from(area.width));
    frame.render_widget(line.style(Style::new().bg(theme::BACKGROUND)), area);
}

fn place(app: &App) -> String {
    let directory = app.root_path.file_name().unwrap_or_default();
    let directory = directory.to_string_lossy();
    match app
        .root
        .changes
        .status()
        .and_then(|status| status.branch.as_deref())
    {
        Some(branch) => format!("{directory} ⎇ {branch}"),
        None => directory.into_owned(),
    }
}
