use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use zaseo_repo::{Commit, Staging, Status, StatusEntry};

use super::list::List;
use super::text::{bold, cut, input_rows, printable, span, spread};
use super::{list, theme};
use crate::state::app::{App, Hit, HitTarget};
use crate::state::changes::ChangeRow;
use crate::state::commits::CommitRow;
use crate::state::panes::Focus;
use crate::state::project::{file_name, parent};
use crate::state::root::GitTab;

const MAX_MESSAGE_ROWS: usize = 8;

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let [tabs, content] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    draw_tabs(app, frame, tabs);
    match app.root.git_tab {
        GitTab::Changes => draw_changes(app, frame, content),
        GitTab::Commits => draw_commits(app, frame, content),
    }
}

fn draw_tabs(app: &mut App, frame: &mut Frame, area: Rect) {
    let count = app.root.changes.entries().len();
    let changes = if count == 0 {
        " Changes ".to_string()
    } else {
        format!(" Changes {count} ")
    };
    let mut column = area.x;
    let mut spans = Vec::new();
    for (tab, title) in [
        (GitTab::Changes, changes),
        (GitTab::Commits, " History ".to_string()),
    ] {
        let width = u16::try_from(title.len()).unwrap_or_default();
        app.hits.push(Hit {
            area: Rect::new(column, area.y, width, 1).intersection(area),
            target: HitTarget::GitTab(tab),
        });
        column += width;
        let style = if app.root.git_tab == tab {
            Style::new()
                .fg(theme::TEXT)
                .add_modifier(Modifier::UNDERLINED)
        } else {
            Style::new().fg(theme::DISABLED)
        };
        spans.push(Span::styled(title, style));
    }
    frame.render_widget(Line::from(spans), area);
}

fn draw_changes(app: &mut App, frame: &mut Frame, area: Rect) {
    let is_writing = app.root.changes.is_writing_message && app.panes.focus() == Focus::Panel;
    let is_empty = app.root.changes.message.text().is_empty();
    let wrapped = app
        .root
        .changes
        .message
        .wrap(usize::from(area.width.saturating_sub(2)));
    let message_rows = u16::try_from(wrapped.rows.len().min(MAX_MESSAGE_ROWS)).unwrap_or(1);
    let [files, branch, editor] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(message_rows),
    ])
    .areas(area);

    draw_change_rows(app, frame, files, !is_writing);

    let status = app.root.changes.status();
    let line = branch_line(status, app.root.changes.busy, usize::from(branch.width));
    frame.render_widget(line.style(Style::new().bg(theme::RAISED)), branch);

    let first = wrapped.first_row(editor.height);
    let lines: Vec<Line> = if is_empty && !is_writing {
        vec![Line::from(span(" Commit message (i)", theme::DISABLED))]
    } else {
        let rows = input_rows(&wrapped).skip(first);
        rows.map(|mut row| {
            row.spans.insert(0, Span::raw(" "));
            row
        })
        .collect()
    };
    frame.render_widget(Paragraph::new(lines), editor);
    app.hits.push(Hit {
        area: editor,
        target: HitTarget::CommitMessage,
    });
    if is_writing {
        super::overlay::place_cursor(
            frame,
            editor,
            wrapped.cursor_row - first,
            wrapped.cursor_column + 1,
        );
    }
}

fn branch_line(status: Option<&Status>, busy: Option<&str>, width: usize) -> Line<'static> {
    let Some(status) = status else {
        return Line::default();
    };
    let name = status.branch.as_deref().unwrap_or("detached HEAD");
    let mut right = Vec::new();
    if let Some(busy) = busy {
        right.push(span(format!("{busy}… "), theme::WARNING));
    } else if status.upstream.is_none() && status.branch.is_some() {
        right.push(span("not pushed ", theme::MUTED));
    } else if status.ahead + status.behind > 0 {
        right.push(span(
            format!("↑{} ↓{} ", status.ahead, status.behind),
            theme::INFO,
        ));
    }
    spread(vec![span(format!(" ⎇ {name}"), theme::TEXT)], right, width)
}

fn staging_box(staging: Staging) -> Span<'static> {
    match staging {
        Staging::Staged => span("☑ ", theme::ACCENT),
        Staging::Partial => span("◩ ", theme::ACCENT),
        Staging::Unstaged => span("☐ ", theme::MUTED),
    }
}

fn draw_change_rows(app: &mut App, frame: &mut Frame, area: Rect, is_list_focused: bool) {
    let mut cursor = app.root.changes.cursor.clone();
    let rows = app.root.changes.rows();
    if rows.is_empty() {
        let message = match app.root.changes.status() {
            Some(_) => "No changes",
            None if app.root.changes.is_outside_git => "Not a git repository",
            None => "Loading…",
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
            is_focused: app.panes.focus() == Focus::Panel && is_list_focused,
        },
        HitTarget::PanelRow,
        |index, width| match rows.get(index) {
            Some(ChangeRow::Section {
                section,
                count,
                staging,
            }) => Line::from(vec![
                staging_box(*staging),
                bold(section.title(), theme::MUTED),
                span(format!(" {count}"), theme::DISABLED),
            ]),
            Some(ChangeRow::File(entry)) => change_line(entry, width),
            None => Line::default(),
        },
    );
    app.hits = hits;
    app.root.changes.cursor = cursor;
}

fn change_line(entry: &StatusEntry, width: usize) -> Line<'static> {
    let color = theme::change(entry.change);
    let left = vec![
        staging_box(entry.staging),
        span(file_name(&entry.path).to_string(), color),
        span(format!(" {}", parent(&entry.path)), theme::DISABLED),
    ];
    let letter = span(entry.change.letter().to_string(), color);
    spread(left, vec![letter], width)
}

fn draw_commits(app: &mut App, frame: &mut Frame, area: Rect) {
    let mut cursor = app.root.commits.cursor.clone();
    let rows = app.root.commits.rows();
    if rows.is_empty() {
        let is_loaded = app.root.commits.is_loaded();
        list::draw_message(
            frame,
            area,
            if is_loaded {
                "No commits yet"
            } else {
                "Loading…"
            },
        );
        return;
    }
    let [commits, about] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    let mut hits = std::mem::take(&mut app.hits);
    list::draw(
        frame,
        &mut cursor,
        &mut hits,
        List {
            area: commits,
            length: rows.len(),
            is_focused: app.panes.focus() == Focus::Panel,
        },
        HitTarget::PanelRow,
        |index, width| {
            rows.get(index)
                .map_or_else(Line::default, |row| commit_row(row, width))
        },
    );
    let selected = rows.get(cursor.selected()).map(|row| match row {
        CommitRow::Commit { commit, .. }
        | CommitRow::File { commit, .. }
        | CommitRow::Loading(commit) => *commit,
    });
    if let Some(commit) = selected {
        let line = about_commit(commit, usize::from(about.width));
        frame.render_widget(line.style(Style::new().bg(theme::RAISED)), about);
    }
    app.hits = hits;
    app.root.commits.cursor = cursor;
}

fn commit_row(row: &CommitRow, width: usize) -> Line<'static> {
    let graph = |cells: &[zaseo_repo::GraphCell]| -> Vec<Span<'static>> {
        cells
            .iter()
            .map(|cell| span(cell.glyph.to_string(), theme::graph(cell.color)))
            .collect()
    };
    let spans = match row {
        CommitRow::Commit { commit, .. } => {
            let mut spans = graph(&commit.graph.cells);
            for badge in &commit.badges {
                let style = Style::new()
                    .fg(theme::EDITOR_BACKGROUND)
                    .bg(theme::graph(badge.color));
                spans.push(Span::styled(format!(" {} ", badge.name), style));
                spans.push(Span::raw(" "));
            }
            for tag in &commit.tags {
                spans.push(span(format!("⌂{tag} "), theme::WARNING));
            }
            spans.push(span(printable(&commit.subject), theme::TEXT));
            spans
        }
        CommitRow::File { commit, file } => {
            let mut spans = graph(&commit.graph.cells_below);
            spans.push(span(
                format!("{} ", file.change.letter()),
                theme::change(file.change),
            ));
            spans.push(span(file_name(&file.path).to_string(), theme::TEXT));
            spans.push(span(format!(" {}", parent(&file.path)), theme::DISABLED));
            spans
        }
        CommitRow::Loading(commit) => {
            let mut spans = graph(&commit.graph.cells_below);
            spans.push(span("Loading…", theme::MUTED));
            spans
        }
    };
    Line::from(cut(spans, width))
}

fn about_commit(commit: &Commit, width: usize) -> Line<'static> {
    let sha = commit.sha.get(..7).unwrap_or(&commit.sha);
    let left = vec![
        span(format!(" {sha} "), theme::ACCENT),
        span(commit.author.clone(), theme::MUTED),
    ];
    spread(left, vec![span(date(commit.time), theme::MUTED)], width)
}

/// A UTC date from seconds since the epoch, by Howard Hinnant's algorithm.
fn date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_come_from_seconds() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_767_225_599), "2025-12-31");
    }
}
