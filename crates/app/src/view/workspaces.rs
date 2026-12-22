use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use zaseo_paseo::{Workspace, WorkspaceStatus};

use super::list::List;
use super::text::{bold, span, spread};
use super::{draw_pane, list, theme};
use crate::state::app::{App, Connection, HitTarget};
use crate::state::panes::Focus;
use crate::state::workspaces::WorkspaceRow;

pub(super) fn status_mark(status: WorkspaceStatus) -> (&'static str, Color) {
    match status {
        WorkspaceStatus::NeedsInput => ("?", theme::WARNING),
        WorkspaceStatus::Failed => ("✗", theme::ERROR),
        WorkspaceStatus::Running => ("◌", theme::INFO),
        WorkspaceStatus::Attention => ("●", theme::SUCCESS),
        WorkspaceStatus::Done => ("·", theme::DISABLED),
    }
}

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let title = Line::from(span(" Workspaces ", theme::TEXT));
    let area = draw_pane(app, frame, area, Focus::Workspaces, title);
    let active = app
        .workspaces
        .active()
        .map(|workspace| workspace.id.clone());
    let mut cursor = app.workspaces.cursor.clone();
    let rows = app.workspaces.rows();
    if rows.is_empty() {
        let message = match &app.connection {
            Connection::Connecting => "Connecting to Paseo…".to_string(),
            Connection::Connected => "No workspaces yet".to_string(),
            Connection::Lost(reason) => format!("Not connected to Paseo: {reason}"),
        };
        list::draw_message(frame, area, &message);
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
            is_focused: app.panes.focus() == Focus::Workspaces,
        },
        HitTarget::WorkspaceRow,
        |index, width| match rows.get(index) {
            Some(WorkspaceRow::Project {
                name, is_folded, ..
            }) => {
                let chevron = if *is_folded { "▸ " } else { "▾ " };
                Line::from(vec![
                    span(chevron, theme::MUTED),
                    bold(name.to_string(), theme::MUTED),
                ])
            }
            Some(WorkspaceRow::Workspace(workspace)) => {
                let is_active = active.as_ref() == Some(&workspace.id);
                workspace_line(workspace, is_active, width)
            }
            None => Line::default(),
        },
    );
    app.hits = hits;
    app.workspaces.cursor = cursor;
}

fn workspace_line(workspace: &Workspace, is_active: bool, width: usize) -> Line<'static> {
    let (mark, color) = status_mark(workspace.status);
    let name = workspace.label().to_string();
    let label = if is_active {
        bold(name, theme::ACCENT)
    } else {
        span(name, theme::TEXT)
    };
    let changes = workspace
        .diff_stat
        .filter(|stat| stat.additions + stat.deletions > 0)
        .map(|stat| {
            vec![
                span(format!("+{}", stat.additions), theme::SUCCESS),
                Span::raw(" "),
                span(format!("-{}", stat.deletions), theme::DELETED),
            ]
        });
    let left = vec![span(format!("  {mark} "), color), label];
    spread(left, changes.unwrap_or_default(), width)
}
