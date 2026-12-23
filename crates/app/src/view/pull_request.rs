use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use zaseo_repo::{PullRequest, StackBranch};

use super::list::List;
use super::text::{bold, count, cut, printable, span, spread, wrap};
use super::{list, theme};
use crate::state::app::{App, HitTarget};
use crate::state::panes::Focus;
use crate::state::project::file_name;
use crate::state::pull_request::{PullRequestRow, ReviewRow};

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    if app.root.pull_request.review.is_some() {
        draw_review(app, frame, area);
    } else {
        draw_overview(app, frame, area);
    }
}

/// GitHub writes the state in capitals, and the daemon in small letters.
pub(super) fn state_badge(state: &str, is_draft: bool) -> (&'static str, Color) {
    match state.to_ascii_lowercase().as_str() {
        "merged" => ("Merged", theme::MERGED),
        "closed" => ("Closed", theme::ERROR),
        _ if is_draft => ("Draft", theme::MUTED),
        _ => ("Open", theme::SUCCESS),
    }
}

/// What the list has no room for: the title, checks and review.
fn summary(pull_request: &PullRequest, width: usize) -> Vec<Line<'static>> {
    let (state, color) = state_badge(&pull_request.state, pull_request.is_draft);
    let title = bold(printable(&pull_request.title), theme::TEXT);
    let mut lines = wrap(&[title], width);
    lines.push(Line::from(cut(
        vec![
            Span::styled(
                format!(" {state} "),
                Style::new().fg(theme::EDITOR_BACKGROUND).bg(color),
            ),
            span(
                format!(
                    " {} ← {}",
                    pull_request.base_ref_name, pull_request.head_ref_name
                ),
                theme::MUTED,
            ),
        ],
        width,
    )));
    let files = count(
        usize::try_from(pull_request.changed_files).unwrap_or_default(),
        "file",
    );
    lines.push(Line::from(vec![
        span(format!("+{} ", pull_request.additions), theme::SUCCESS),
        span(format!("-{} ", pull_request.deletions), theme::DELETED),
        span(format!("in {files}"), theme::MUTED),
    ]));
    lines.push(checks_line(pull_request));
    let review = match pull_request.review_decision.as_str() {
        "APPROVED" => span("✓ Approved", theme::SUCCESS),
        "CHANGES_REQUESTED" => span("✗ Changes requested", theme::ERROR),
        "REVIEW_REQUIRED" => span("· Review required", theme::WARNING),
        _ => span("· No review yet", theme::MUTED),
    };
    lines.push(Line::from(review));
    lines
}

fn checks_line(pull_request: &PullRequest) -> Line<'static> {
    if pull_request.checks_unavailable {
        return Line::from(span(
            "Checks aren't readable with this account",
            theme::MUTED,
        ));
    }
    let counts = pull_request.check_counts();
    let parts = [
        ("✗", counts.failed, "failed", theme::ERROR),
        ("◌", counts.pending, "pending", theme::WARNING),
        ("✓", counts.passed, "passed", theme::SUCCESS),
    ];
    let mut spans: Vec<Span> = parts
        .into_iter()
        .filter(|(_, count, ..)| *count > 0)
        .map(|(mark, count, name, color)| span(format!("{mark} {count} {name}  "), color))
        .collect();
    if spans.is_empty() {
        spans.push(span("· No checks", theme::MUTED));
    }
    Line::from(spans)
}

fn draw_overview(app: &mut App, frame: &mut Frame, area: Rect) {
    let panel = &app.root.pull_request;
    if let Some(error) = panel.error() {
        list::draw_message(frame, area, error);
        return;
    }
    let Some(overview) = panel.overview() else {
        list::draw_message(frame, area, "Loading…");
        return;
    };
    let width = usize::from(area.width.saturating_sub(2));
    let mut head = match &overview.pull_request {
        Some(pull_request) => summary(pull_request, width),
        None => vec![Line::from(span(
            "This branch has no pull request",
            theme::MUTED,
        ))],
    };
    if let Some(error) = &overview.stack_error {
        head.extend(wrap(&[span(printable(error), theme::WARNING)], width));
    }
    let state = match (panel.busy, panel.is_loading) {
        (Some(busy), _) => Some(busy),
        (None, true) => Some("Refreshing"),
        (None, false) => None,
    };
    let height = u16::try_from(head.len() + 1).unwrap_or(u16::MAX);
    let [head_area, state_area, rows_area] = Layout::vertical([
        Constraint::Max(height),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let padded = Rect {
        x: head_area.x + 1,
        width: head_area.width.saturating_sub(2),
        ..head_area
    };
    frame.render_widget(Paragraph::new(head), padded);
    if let Some(state) = state {
        frame.render_widget(
            Line::from(span(format!(" {state}…"), theme::WARNING)),
            state_area,
        );
    } else if overview.stack.is_some() {
        frame.render_widget(Line::from(bold(" Stack", theme::MUTED)), state_area);
    }

    let mut cursor = panel.cursor.clone();
    let rows = panel.rows();
    let mut hits = std::mem::take(&mut app.hits);
    list::draw(
        frame,
        &mut cursor,
        &mut hits,
        List {
            area: rows_area,
            length: rows.len(),
            is_focused: app.panes.focus() == Focus::Panel,
        },
        HitTarget::PanelRow,
        |index, width| match rows.get(index) {
            Some(PullRequestRow::PullRequest(pull_request)) => Line::from(cut(
                vec![
                    span(format!("#{} ", pull_request.number), theme::ACCENT),
                    span("Files changed", theme::TEXT),
                ],
                width,
            )),
            Some(PullRequestRow::Branch(branch)) => branch_line(branch, width),
            Some(PullRequestRow::Trunk(name)) => Line::from(vec![
                span("┴ ", theme::MUTED),
                span(name.to_string(), theme::MUTED),
            ]),
            None => Line::default(),
        },
    );
    app.hits = hits;
    app.root.pull_request.cursor = cursor;
}

fn branch_line(branch: &StackBranch, width: usize) -> Line<'static> {
    let (mark, color) = match branch {
        StackBranch {
            is_current: true, ..
        } => ("◉ ", theme::ACCENT),
        StackBranch {
            is_merged: true, ..
        } => ("✓ ", theme::MUTED),
        _ => ("○ ", theme::TEXT),
    };
    let mut right = Vec::new();
    if branch.needs_rebase {
        right.push(span("rebase ", theme::WARNING));
    }
    if branch.is_draft {
        right.push(span("draft ", theme::MUTED));
    }
    if let Some(number) = branch.number {
        right.push(span(format!("#{number}"), theme::MUTED));
    }
    spread(
        vec![span(mark, color), span(branch.name.clone(), color)],
        right,
        width,
    )
}

fn draw_review(app: &mut App, frame: &mut Frame, area: Rect) {
    let panel = &app.root.pull_request;
    let Some(review) = &panel.review else { return };
    let [head, rows_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let total = review.files().map_or(0, <[_]>::len);
    let left = vec![
        span(format!(" #{} ", review.number), theme::ACCENT),
        span("Files changed", theme::TEXT),
    ];
    let viewed = span(
        format!("{}/{total} viewed ", panel.viewed_count()),
        theme::MUTED,
    );
    frame.render_widget(spread(left, vec![viewed], usize::from(head.width)), head);
    if review.files().is_none() {
        list::draw_message(frame, rows_area, "Loading…");
        return;
    }
    let mut cursor = review.cursor.clone();
    let rows = review.rows();
    let mut hits = std::mem::take(&mut app.hits);
    list::draw(
        frame,
        &mut cursor,
        &mut hits,
        List {
            area: rows_area,
            length: rows.len(),
            is_focused: app.panes.focus() == Focus::Panel,
        },
        HitTarget::PanelRow,
        |index, width| match rows.get(index) {
            Some(ReviewRow::Directory {
                label,
                depth,
                is_collapsed,
                ..
            }) => {
                let chevron = if *is_collapsed { "▸ " } else { "▾ " };
                let spans = vec![
                    span("  ".repeat(*depth), theme::MUTED),
                    span(chevron, theme::MUTED),
                    span(label.to_string(), theme::TEXT),
                ];
                Line::from(cut(spans, width))
            }
            Some(ReviewRow::File { file, depth }) => {
                let is_viewed = panel.is_viewed(&file.path);
                let (mark, color) = if is_viewed {
                    ("☑ ", theme::DISABLED)
                } else {
                    ("☐ ", theme::change(file.change))
                };
                let left = vec![
                    span("  ".repeat(*depth), theme::MUTED),
                    span(mark, theme::MUTED),
                    span(file_name(&file.path).to_string(), color),
                ];
                let right = vec![
                    span(format!("+{} ", file.additions), theme::SUCCESS),
                    span(format!("-{}", file.deletions), theme::DELETED),
                ];
                spread(left, right, width)
            }
            None => Line::default(),
        },
    );
    app.hits = hits;
    if let Some(review) = &mut app.root.pull_request.review {
        review.cursor = cursor;
    }
}
