use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr as _;

use super::list::List;
use super::text::{count, cut, input_rows, printable, span, spread};
use super::{list, theme};
use crate::state::app::{App, Hit, HitTarget};
use crate::state::panes::Focus;
use crate::state::project::{file_name, parent};
use crate::state::search::{Field, SearchPanel, SearchRow, Toggle, preview};

const LABEL_WIDTH: u16 = 9;

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let [
        query,
        toggles,
        replacement,
        include,
        exclude,
        status,
        results,
    ] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let fields = [query, replacement, include, exclude];
    for (field, area) in Field::ALL.into_iter().zip(fields) {
        draw_field(app, frame, area, field);
    }
    draw_toggles(&app.root.search, frame, toggles);
    frame.render_widget(status_line(&app.root.search), status);
    draw_results(app, frame, results);
}

fn draw_field(app: &mut App, frame: &mut Frame, area: Rect, field: Field) {
    let is_editing = app.panes.focus() == Focus::Panel && app.root.search.editing == Some(field);
    let [label, input] =
        Layout::horizontal([Constraint::Length(LABEL_WIDTH), Constraint::Min(0)]).areas(area);
    let color = if is_editing {
        theme::ACCENT
    } else {
        theme::MUTED
    };
    frame.render_widget(
        Line::from(span(format!(" {}", field.label()), color)),
        label,
    );
    let text = app.root.search.field(field);
    // One line that scrolls sideways to keep the cursor in it.
    let mut wrapped = text.wrap(usize::from(u16::MAX));
    if !is_editing {
        wrapped.selected.fill(0..0);
    }
    let width = usize::from(input.width.saturating_sub(1));
    let hidden = wrapped.cursor_column.saturating_sub(width);
    let line = input_rows(&wrapped).next().unwrap_or_default();
    let mut skipped = 0;
    let shown: Vec<Span> = line
        .into_iter()
        .map(|part| {
            let rest = part.content.chars().skip_while(|character| {
                let is_hidden = skipped < hidden;
                skipped += character.to_string().width();
                is_hidden
            });
            Span::styled(rest.collect::<String>(), part.style)
        })
        .collect();
    let style = Style::new().fg(theme::TEXT).bg(theme::RAISED);
    frame.render_widget(Line::from(shown).style(style), input);
    app.hits.push(Hit {
        area,
        target: HitTarget::SearchField(field),
    });
    if is_editing {
        super::overlay::place_cursor(frame, input, 0, wrapped.cursor_column - hidden);
    }
}

fn draw_toggles(search: &SearchPanel, frame: &mut Frame, area: Rect) {
    let mut spans = vec![Span::raw(" ".repeat(usize::from(LABEL_WIDTH)))];
    for (toggle, label) in [
        (Toggle::CaseSensitive, "Aa"),
        (Toggle::WholeWord, "word"),
        (Toggle::Regex, ".*"),
        (Toggle::Ignored, "ignored"),
    ] {
        let style = if search.is_on(toggle) {
            Style::new()
                .fg(theme::EDITOR_BACKGROUND)
                .bg(theme::ACCENT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme::DISABLED)
        };
        spans.push(Span::styled(format!(" {label} "), style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Line::from(spans), area);
}

fn status_line(search: &SearchPanel) -> Line<'static> {
    if let Some(error) = &search.error {
        return Line::from(span(format!(" {}", printable(error)), theme::ERROR));
    }
    if search.is_searching {
        return Line::from(span(" Searching…", theme::MUTED));
    }
    if search.query.text().is_empty() {
        return Line::default();
    }
    let (matches, files) = (search.match_count(), search.file_count());
    if matches == 0 {
        return Line::from(span(" No results", theme::MUTED));
    }
    let limit = if search.is_limited() {
        " (cut off)"
    } else {
        ""
    };
    let text = format!(
        " {} in {}{limit}",
        count(matches, "result"),
        count(files, "file"),
    );
    Line::from(span(text, theme::MUTED))
}

fn draw_results(app: &mut App, frame: &mut Frame, area: Rect) {
    let search = &app.root.search;
    let mut cursor = search.cursor.clone();
    let rows = search.rows();
    let is_focused = app.panes.focus() == Focus::Panel && search.editing.is_none();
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
        |index, width| match rows.get(index) {
            Some(SearchRow::File { file, is_collapsed }) => {
                let chevron = if *is_collapsed { "▸ " } else { "▾ " };
                let left = vec![
                    span(chevron, theme::MUTED),
                    span(file_name(&file.path).to_string(), theme::TEXT),
                    span(format!(" {}", parent(&file.path)), theme::DISABLED),
                ];
                let count = span(file.lines.len().to_string(), theme::ACCENT);
                spread(left, vec![count], width)
            }
            Some(SearchRow::Match { line, .. }) => {
                let (text, highlights) = preview(line);
                let mut spans = vec![Span::raw("  ")];
                spans.extend(highlighted(&text, &highlights));
                Line::from(cut(spans, width))
            }
            None => Line::default(),
        },
    );
    app.hits = hits;
    app.root.search.cursor = cursor;
}

fn highlighted(text: &str, highlights: &[std::ops::Range<usize>]) -> Vec<Span<'static>> {
    let plain = |range: std::ops::Range<usize>| {
        span(printable(text.get(range).unwrap_or_default()), theme::MUTED)
    };
    let mut spans = Vec::new();
    let mut end = 0;
    for range in highlights {
        spans.push(plain(end..range.start));
        let found = printable(text.get(range.clone()).unwrap_or_default());
        let style = Style::new().fg(theme::TEXT).bg(theme::SEARCH_MATCH);
        spans.push(Span::styled(found, style));
        end = range.end;
    }
    spans.push(plain(end..text.len()));
    spans
}
