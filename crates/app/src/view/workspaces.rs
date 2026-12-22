use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use zaseo_paseo::{Workspace, WorkspaceStatus};

use super::list::List;
use super::shimmer::Shimmer;
use super::text::{bold, cut, span, spread};
use super::{draw_button, draw_pane, list, theme};
use crate::state::action::Action;
use crate::state::app::{App, Connection, HitTarget};
use crate::state::panes::Focus;
use crate::state::workspaces::WorkspaceRow;

const MARK_WIDTH: usize = 2;
const NEW_WORKSPACE: &str = " + New ";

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
    let border = Rect {
        width: area.width.saturating_sub(2),
        height: area.height.min(1),
        ..area
    };
    let area = draw_pane(app, frame, area, Focus::Workspaces, title);
    draw_button(app, frame, border, NEW_WORKSPACE, Action::NewWorkspace);
    let active = app
        .workspaces
        .active()
        .map(|workspace| workspace.id.clone());
    let mut cursor = app.workspaces.cursor.clone();
    let rows = app.workspaces.rows();
    if rows.is_empty() {
        let message = match &app.connection {
            Connection::Connecting => "Connecting to Paseo…".to_string(),
            Connection::Connected => "No workspaces yet. Press n to make one.".to_string(),
            Connection::Lost(reason) => format!("Not connected to Paseo: {reason}"),
        };
        list::draw_message(frame, area, &message);
        return;
    }
    let step = app.shimmer_step;
    let working: Vec<&Workspace> = app
        .workspaces
        .all()
        .filter(|workspace| app.is_workspace_working(workspace))
        .collect();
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
                id,
                name,
                is_folded,
            }) => {
                let is_working = working.iter().any(|it| it.project_id == *id);
                let chevron = if *is_folded { "▸ " } else { "▾ " };
                let name = bold(name.to_string(), theme::MUTED);
                let mut spans = vec![span(chevron, theme::MUTED)];
                // Unfolded, the workspace itself shows it.
                if *is_folded && is_working {
                    let light = Shimmer::new(step, width);
                    spans.extend(light.light(&name.content, MARK_WIDTH, name.style));
                } else {
                    spans.push(name);
                }
                Line::from(cut(spans, width))
            }
            Some(WorkspaceRow::Workspace(workspace)) => {
                let is_active = active.as_ref() == Some(&workspace.id);
                let light = working
                    .contains(workspace)
                    .then(|| Shimmer::new(step, width));
                workspace_line(workspace, is_active, width, light)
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
    light: Option<Shimmer>,
) -> Line<'static> {
    let (mark, color) = status_mark(workspace.status);
    let name = workspace.label().to_string();
    let label = if is_active {
        bold(name, theme::ACCENT)
    } else if light.is_some() {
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
    if let Some(light) = light {
        // All rows share the light, so it crosses the list as one.
        left.extend(light.light(&label.content, 2 * MARK_WIDTH, label.style));
    } else {
        left.push(label);
    }
    spread(left, changes.unwrap_or_default(), width)
}
