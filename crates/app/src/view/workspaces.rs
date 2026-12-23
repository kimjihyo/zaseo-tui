use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use zaseo_paseo::{Workspace, WorkspaceStatus};

use super::list::List;
use super::pull_request::state_badge;
use super::shimmer::Shimmer;
use super::text::{bold, cut, span, spread};
use super::{draw_button, draw_pane, list, theme};
use crate::state::action::Action;
use crate::state::app::{App, Connection, Hit, HitTarget};
use crate::state::panes::Focus;
use crate::state::workspaces::WorkspaceRow;

const MARK_WIDTH: usize = 2;
const NEW_WORKSPACE: &str = " + New ";
const ARCHIVE: &str = " ×";
const ARCHIVE_WIDTH: usize = 2;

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
    let selected = cursor.selected().min(rows.len() - 1);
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
                // Unfolded, the workspace itself shows it.
                let light = (*is_folded && is_working).then(|| Shimmer::new(step, width));
                project_line(name, *is_folded, width, light)
            }
            Some(WorkspaceRow::Workspace(workspace)) => {
                let is_active = active.as_ref() == Some(&workspace.id);
                let light = working
                    .contains(workspace)
                    .then(|| Shimmer::new(step, width));
                let mut line = workspace_line(
                    workspace,
                    is_active,
                    width.saturating_sub(ARCHIVE_WIDTH),
                    light,
                );
                if index == selected {
                    let gap = width.saturating_sub(line.width() + ARCHIVE_WIDTH);
                    line.push_span(Span::raw(" ".repeat(gap)));
                    line.push_span(span(ARCHIVE, theme::MUTED));
                }
                line
            }
            None => Line::default(),
        },
    );
    if matches!(rows.get(selected), Some(WorkspaceRow::Workspace(_))) {
        add_archive_hit(&mut hits, selected);
    }
    app.hits = hits;
    app.workspaces.cursor = cursor;
}

fn project_line(
    name: &str,
    is_folded: bool,
    width: usize,
    light: Option<Shimmer>,
) -> Line<'static> {
    let chevron = if is_folded { "▸ " } else { "▾ " };
    let mut spans = vec![span(chevron, theme::MUTED)];
    match light {
        Some(light) => {
            let name = bold(name.to_string(), theme::MUTED);
            spans.extend(light.light(&name.content, MARK_WIDTH, name.style));
        }
        None => spans.push(bold(name.to_string(), theme::TEXT)),
    }
    spans.push(Span::raw(" "));
    let used: usize = spans.iter().map(Span::width).sum();
    let rule = "─".repeat(width.saturating_sub(used));
    spans.push(span(rule, theme::BORDER));
    Line::from(cut(spans, width))
}

/// Lets the end of the selected workspace's row be clicked to archive it.
fn add_archive_hit(hits: &mut Vec<Hit>, index: usize) {
    let row = hits
        .iter()
        .rfind(|hit| hit.target == HitTarget::WorkspaceRow(index));
    let Some(Hit { area, .. }) = row.cloned() else {
        return;
    };
    let width = u16::try_from(ARCHIVE_WIDTH).unwrap_or_default();
    let x = area.right().saturating_sub(width);
    hits.push(Hit {
        area: Rect { x, width, ..area }.intersection(area),
        target: HitTarget::ArchiveWorkspace(index),
    });
}

fn workspace_line(
    workspace: &Workspace,
    is_active: bool,
    width: usize,
    light: Option<Shimmer>,
) -> Line<'static> {
    let (mark, color) = status_mark(workspace.status);
    let name = workspace.label().to_string();
    if workspace.archiving_at.is_some() {
        let left = vec![span(format!("  {mark} {name}"), theme::DISABLED)];
        return spread(left, vec![span("archiving…", theme::MUTED)], width);
    }
    let label = if is_active {
        bold(name, theme::ACCENT)
    } else if light.is_some() {
        // Dimmer than the rest, or the light would hardly show.
        span(name, theme::MUTED)
    } else {
        span(name, theme::TEXT)
    };
    let pull_request = workspace.pull_request().map(|pull_request| {
        let (state, color) = state_badge(&pull_request.state, pull_request.is_draft);
        let number = pull_request.number.map(|number| format!("#{number} "));
        [
            span(number.unwrap_or_default(), theme::MUTED),
            span(state, color),
        ]
    });
    let mut left = vec![span(format!("  {mark} "), color)];
    if let Some(light) = light {
        // All rows share the light, so it crosses the list as one.
        left.extend(light.light(&label.content, 2 * MARK_WIDTH, label.style));
    } else {
        left.push(label);
    }
    spread(left, pull_request.into_iter().flatten().collect(), width)
}
