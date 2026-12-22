use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use zaseo_paseo::{Workspace, WorkspaceStatus};

use super::list::List;
use super::shimmer::Shimmer;
use super::text::{bold, cut, span, spread};
use super::{draw_pane, list, theme};
use crate::state::app::{App, Connection, HitTarget};
use crate::state::panes::Focus;
use crate::state::workspaces::WorkspaceRow;

const MARK_WIDTH: usize = 2;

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
    let step = app.shimmer_step;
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
                name,
                is_folded,
                is_running,
                ..
            }) => {
                let chevron = if *is_folded { "▸ " } else { "▾ " };
                let name = bold(name.to_string(), theme::MUTED);
                let mut spans = vec![span(chevron, theme::MUTED)];
                // Unfolded, the workspace itself shows it.
                if *is_folded && *is_running {
                    let light = Shimmer::new(step, width);
                    spans.extend(light.light(&name.content, MARK_WIDTH, name.style));
                } else {
                    spans.push(name);
                }
                Line::from(cut(spans, width))
            }
            Some(WorkspaceRow::Workspace(workspace)) => {
                let is_active = active.as_ref() == Some(&workspace.id);
                workspace_line(workspace, is_active, width, step)
            }
            None => Line::default(),
        },
    );
    app.hits = hits;
    app.workspaces.cursor = cursor;
}

fn workspace_line(
    workspace: &Workspace,
    is_active: bool,
    width: usize,
    step: usize,
) -> Line<'static> {
    let (mark, color) = status_mark(workspace.status);
    let name = workspace.label().to_string();
    let label = if is_active {
        bold(name, theme::ACCENT)
    } else if workspace.status == WorkspaceStatus::Running {
        // Dimmer than the rest, or the light would hardly show.
        span(name, theme::MUTED)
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
    let mut left = vec![span(format!("  {mark} "), color)];
    if workspace.status == WorkspaceStatus::Running {
        // All rows share the light, so it crosses the list as one.
        let light = Shimmer::new(step, width);
        left.extend(light.light(&label.content, 2 * MARK_WIDTH, label.style));
    } else {
        left.push(label);
    }
    spread(left, changes.unwrap_or_default(), width)
}
