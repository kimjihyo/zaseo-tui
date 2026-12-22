use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::rc::Rc;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use unicode_width::UnicodeWidthStr as _;
use zaseo_paseo::{AgentStatus, Item, PermissionDetail};

use super::shimmer::shimmer;
use super::text::{cut, input_rows, printable, span, spread, truncate, wrap};
use super::{draw_pane, markdown, theme, timeline};
use crate::state::app::{App, Hit, HitTarget};
use crate::state::chats::ChatId;
use crate::state::panes::Focus;
use crate::state::permission::PermissionForm;
use crate::state::scroll::Line as ChatLine;
use crate::state::transcript::{Entry, Place, Row, arrange};

const MAX_INPUT_ROWS: usize = 10;
const MAX_TAB_WIDTH: usize = 24;
/// Rows the history keeps however tall the input gets.
const MIN_HISTORY: u16 = 3;
/// A blank row and the text, which stay however far the history is scrolled.
const WORKING_ROWS: u16 = 2;

/// What runs along the lines of an open fold.
const RAIL: &str = "│ ";

type Rendered = Rc<Vec<Line<'static>>>;

/// Rendered entries, so that only what changed is laid out again.
#[derive(Default)]
pub(super) struct HistoryCache {
    entries: HashMap<u64, Rendered>,
}

impl HistoryCache {
    /// Moves what is still in use to `used`.
    fn render(
        &mut self,
        item: &Item,
        width: usize,
        is_open: bool,
        used: &mut HashMap<u64, Rendered>,
    ) -> Rendered {
        let mut hasher = DefaultHasher::new();
        (item, width, is_open).hash(&mut hasher);
        let key = hasher.finish();
        let lines = self
            .entries
            .remove(&key)
            .or_else(|| used.get(&key).cloned())
            .unwrap_or_else(|| Rc::new(timeline::render(item, width, is_open)));
        used.insert(key, lines.clone());
        lines
    }
}

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect, cache: &mut HistoryCache) {
    let label = match app.workspaces.active() {
        Some(workspace) => format!(" {} ", workspace.label()),
        None => " Chat ".to_string(),
    };
    let title = Line::from(span(label, theme::TEXT));
    let area = draw_pane(app, frame, area, Focus::Composer, title);
    let chat = app.shown_chat();
    let width = usize::from(area.width.saturating_sub(2)).max(1);

    let input = app.chats.draft(&chat).cloned().unwrap_or_default();
    let wrapped = input.wrap(width);
    let input_rows = wrapped.rows.len().clamp(1, MAX_INPUT_ROWS);
    let request = app
        .chats
        .form
        .as_ref()
        .map(|form| request_lines(form, width, app.is_answering()));
    let request_height = request
        .as_ref()
        .map_or(0, |request| request.lines.len() + 1);
    let is_answering = app.is_answering();
    let input_height = if is_answering { 0 } else { input_rows + 1 };
    let footer_height = u16::try_from(request_height + input_height).unwrap_or(u16::MAX);

    let is_working = app.chats.is_working(&chat);
    let [tabs_area, history_area, working_area, footer, settings_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(MIN_HISTORY),
        Constraint::Length(if is_working { WORKING_ROWS } else { 0 }),
        Constraint::Max(footer_height),
        Constraint::Length(1),
    ])
    .areas(area);
    draw_tabs(app, frame, tabs_area, &chat);
    draw_history(app, frame, history_area, &chat, cache);
    if is_working {
        let style = Style::new().fg(theme::INFO);
        let text = shimmer(" ◌ Working…", app.shimmer_step, style);
        let last_row = Rect {
            y: working_area.bottom().saturating_sub(1),
            height: working_area.height.min(1),
            ..working_area
        };
        frame.render_widget(Line::from(text), last_row);
    }
    let [request_area, input_area] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(u16::try_from(input_height).unwrap_or(1)),
    ])
    .areas(footer);
    if let Some(request) = request {
        draw_request(app, frame, request_area, request);
    }
    if !is_answering {
        draw_input(app, frame, input_area, &wrapped, input.text().is_empty());
    }
    draw_settings(app, frame, settings_area, &chat);
}

fn draw_tabs(app: &mut App, frame: &mut Frame, area: Rect, shown: &ChatId) {
    let workspace_id = match app.workspaces.active() {
        Some(workspace) => workspace.id.clone(),
        None => return,
    };
    let mut spans = Vec::new();
    let mut column = area.x;
    for tab in app.chats.tabs(&workspace_id) {
        let agent = match &tab {
            ChatId::Agent(id) => app.chats.agent(id),
            ChatId::New { .. } => None,
        };
        let (mark, color) = match agent {
            Some(agent) if !agent.pending_permissions.is_empty() => ("? ", theme::WARNING),
            Some(agent) if agent.is_running() => ("◌ ", theme::INFO),
            Some(agent) if agent.status == AgentStatus::Error => ("✗ ", theme::ERROR),
            Some(agent) if agent.requires_attention => ("● ", theme::SUCCESS),
            _ => ("", theme::MUTED),
        };
        let label = agent.map_or("New chat", |agent| agent.label());
        let label = truncate(&printable(label), MAX_TAB_WIDTH);
        let style = if tab == *shown {
            Style::new()
                .fg(theme::TEXT)
                .add_modifier(Modifier::UNDERLINED)
        } else {
            Style::new().fg(theme::DISABLED)
        };
        let mut parts = vec![Span::raw(" "), span(mark, color)];
        let label = if app.chats.is_working(&tab) {
            shimmer(&label, app.shimmer_step, style)
        } else {
            vec![Span::styled(label, style)]
        };
        parts.extend(label);
        parts.push(Span::raw(" "));
        let width: usize = parts.iter().map(Span::width).sum();
        let width = u16::try_from(width).unwrap_or_default();
        app.hits.push(Hit {
            area: Rect::new(column, area.y, width, 1).intersection(area),
            target: HitTarget::ChatTab(tab),
        });
        column = column.saturating_add(width);
        spans.extend(parts);
    }
    frame.render_widget(Line::from(cut(spans, usize::from(area.width))), area);
}

fn draw_history(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    chat: &ChatId,
    cache: &mut HistoryCache,
) {
    app.hits.push(Hit {
        area,
        target: HitTarget::Focus(Focus::History),
    });
    let width = usize::from(area.width.saturating_sub(2)).max(1);
    let blocks = lay_out(app, chat, width, cache);
    let total = blocks.iter().map(Laid::height).sum();
    let height = usize::from(area.height);
    let scroll = app.chats.scroll_mut(chat);
    scroll.fit(total, height, |line| find_line(&blocks, line));
    scroll.remember(line_at(&blocks, scroll.top()));
    let (top, below) = (scroll.top(), scroll.lines_below());

    let mut line_number = 0;
    let mut shown = Vec::with_capacity(height);
    for block in &blocks {
        let start = line_number + block.gap;
        let end = line_number + block.height();
        if end > top && line_number < top + height {
            if let Some(id) = &block.fold
                && start >= top
                && start < top + height
            {
                let row = u16::try_from(start - top).unwrap_or_default();
                app.hits.push(Hit {
                    area: Rect::new(area.x, area.y + row, area.width, 1),
                    target: HitTarget::Fold(id.clone()),
                });
            }
            for number in line_number.max(top)..end.min(top + height) {
                shown.push(block.line(number - line_number));
            }
        }
        line_number = end;
    }
    let is_empty = shown.is_empty();
    let text_area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    if is_empty {
        let hint = match chat {
            ChatId::Agent(id) if app.chats.timeline(id).is_some() => "",
            ChatId::Agent(_) => "Loading…",
            ChatId::New { .. } => "Write a message to start a chat.",
        };
        super::list::draw_message(frame, area, hint);
        return;
    }
    frame.render_widget(Paragraph::new(shown), text_area);
    if below > 0 {
        let text = format!(" ↓ {below} more ");
        let width = u16::try_from(text.chars().count()).unwrap_or_default();
        let badge = Rect::new(
            area.right().saturating_sub(width + 1),
            area.bottom().saturating_sub(1),
            width,
            1,
        );
        let style = Style::new().fg(theme::TEXT).bg(theme::SELECTED);
        frame.render_widget(Span::styled(text, style), badge.intersection(area));
    }
}

struct Laid {
    place: Place,
    lines: Rc<Vec<Line<'static>>>,
    /// Blank lines above.
    gap: usize,
    /// How many open folds it is inside of.
    depth: usize,
    gap_depth: usize,
    /// What a click on its first line opens or closes.
    fold: Option<String>,
}

impl Laid {
    fn height(&self) -> usize {
        self.gap + self.lines.len()
    }

    /// A line, counted from the blank ones above, next to a rail for each
    /// fold around it.
    fn line(&self, number: usize) -> Line<'static> {
        let content = number
            .checked_sub(self.gap)
            .and_then(|index| self.lines.get(index));
        let depth = content.map_or(self.gap_depth, |_| self.depth);
        if depth == 0 {
            return content.cloned().unwrap_or_default();
        }
        let mut line = Line::from(span(RAIL.repeat(depth), theme::BORDER));
        line.spans
            .extend(content.into_iter().flat_map(|line| line.spans.clone()));
        line
    }
}

fn line_at(blocks: &[Laid], number: usize) -> Option<ChatLine> {
    let mut start = 0;
    for block in blocks {
        let end = start + block.height();
        if number < end {
            return Some(ChatLine {
                place: block.place,
                offset: number - start,
            });
        }
        start = end;
    }
    None
}

/// Where a line is now. If it was folded away, its fold stands for it.
fn find_line(blocks: &[Laid], line: ChatLine) -> usize {
    let mut start = 0;
    let mut found = 0;
    for block in blocks {
        if block.place > line.place {
            break;
        }
        found = start;
        if block.place == line.place {
            found += line.offset.min(block.height().saturating_sub(1));
        }
        start += block.height();
    }
    found
}

fn lay_out(app: &App, chat: &ChatId, width: usize, cache: &mut HistoryCache) -> Vec<Laid> {
    let timeline = match chat {
        ChatId::Agent(id) => app.chats.timeline(id),
        ChatId::New { .. } => None,
    };
    let entries = timeline.map(|timeline| {
        let is_open = |id: &str| app.chats.is_fold_open(id);
        let is_running = app.chats.is_running(chat);
        arrange(&timeline.items, timeline.first_number, is_running, is_open)
    });
    let entries = entries.unwrap_or_default();
    let mut used = HashMap::with_capacity(entries.len());
    let mut blocks: Vec<Laid> = Vec::with_capacity(entries.len());
    let mut previous: Option<&Entry> = None;
    for entry in &entries {
        let width = width.saturating_sub(entry.depth * RAIL.width()).max(1);
        let (lines, fold) = match &entry.row {
            Row::Turn(fold) | Row::Steps(fold) => {
                let line = timeline::render_fold(fold, width);
                (Rc::new(vec![line]), Some(fold.id.clone()))
            }
            Row::Item(item) => {
                let id = entry.step_id();
                let is_open = id.as_ref().is_some_and(|id| app.chats.is_step_open(id));
                (cache.render(item, width, is_open, &mut used), id)
            }
        };
        let is_joined = previous.is_none_or(|above| timeline::is_joined(above, entry));
        blocks.push(Laid {
            place: entry.place,
            lines,
            gap: usize::from(!is_joined),
            depth: entry.depth,
            gap_depth: previous.map_or(0, |above| above.depth.min(entry.depth)),
            fold,
        });
        previous = Some(entry);
    }
    cache.entries = used;
    blocks.extend(ending(app, width));
    blocks
}

/// A plan waiting for approval goes after the last entry.
fn ending(app: &App, width: usize) -> Option<Laid> {
    if let Some(form) = &app.chats.form
        && let PermissionDetail::Plan(plan) = &form.detail
    {
        return Some(Laid {
            place: Place::END,
            lines: Rc::new(markdown::render(plan, width)),
            gap: 1,
            depth: 0,
            gap_depth: 0,
            fold: None,
        });
    }
    None
}

struct RequestLines {
    lines: Vec<Line<'static>>,
    /// Which lines start a choice.
    choices: Vec<usize>,
}

fn request_lines(form: &PermissionForm, width: usize, is_active: bool) -> RequestLines {
    let mut lines = Vec::new();
    match (&form.detail, form.question()) {
        (_, Some((index, question))) => {
            let count = form.question_count();
            let position = if count > 1 {
                format!("{}/{count} ", index + 1)
            } else {
                String::new()
            };
            let text = printable(&question.question);
            let bold = Style::new().fg(theme::TEXT).add_modifier(Modifier::BOLD);
            lines.extend(wrap(
                &[span(position, theme::MUTED), Span::styled(text, bold)],
                width,
            ));
        }
        (PermissionDetail::Plan(_), _) => {
            lines.push(Line::from(span("Go ahead with this plan?", theme::TEXT)));
        }
        (PermissionDetail::Tool(target), _) => {
            let title = form.permission.title.as_deref();
            let title = title.unwrap_or(&form.permission.name);
            let style = Style::new().fg(theme::TEXT).add_modifier(Modifier::BOLD);
            lines.push(Line::from(Span::styled(
                format!("Allow {}?", printable(title)),
                style,
            )));
            for line in target.lines().take(MAX_INPUT_ROWS) {
                lines.extend(wrap(&[span(printable(line), theme::CODE)], width));
            }
        }
        (PermissionDetail::Questions(_), None) => {}
    }
    let takes_several = form
        .question()
        .is_some_and(|(_, question)| question.multi_select);
    let mut choices = Vec::new();
    for (index, choice) in form.choices().into_iter().enumerate() {
        let is_selected = is_active && index == form.choice();
        choices.push(lines.len());
        let pointer = if is_selected { "❯ " } else { "  " };
        let mark = match (takes_several, choice.is_chosen) {
            (true, true) => "☑ ",
            (true, false) => "☐ ",
            (false, true) => "● ",
            (false, false) => "",
        };
        let color = if is_selected {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        lines.push(Line::from(cut(
            vec![
                span(pointer, theme::ACCENT),
                span(format!("{mark}{}", printable(&choice.label)), color),
            ],
            width,
        )));
        if let Some(description) = choice.description {
            let text = truncate(&printable(&description), width.saturating_sub(4));
            lines.push(Line::from(span(format!("    {text}"), theme::MUTED)));
        }
    }
    if !is_active {
        lines.push(Line::from(span("tab to answer", theme::WARNING)));
    }
    RequestLines { lines, choices }
}

fn divider(color: ratatui::style::Color) -> Block<'static> {
    Block::new()
        .borders(Borders::TOP)
        .border_style(Style::new().fg(color))
}

fn draw_request(app: &mut App, frame: &mut Frame, area: Rect, request: RequestLines) {
    let block = divider(theme::WARNING);
    let inside = block.inner(area);
    frame.render_widget(block, area);
    // Choices matter most when there isn't room for everything.
    let hidden = request
        .lines
        .len()
        .saturating_sub(usize::from(inside.height));
    for (index, line) in request.choices.iter().enumerate() {
        if let Some(row) = line.checked_sub(hidden) {
            let row = u16::try_from(row).unwrap_or(u16::MAX);
            app.hits.push(Hit {
                area: Rect::new(inside.x, inside.y.saturating_add(row), inside.width, 1)
                    .intersection(inside),
                target: HitTarget::Choice(index),
            });
        }
    }
    let lines: Vec<Line> = request.lines.into_iter().skip(hidden).collect();
    let text_area = Rect {
        x: inside.x + 1,
        width: inside.width.saturating_sub(2),
        ..inside
    };
    frame.render_widget(Paragraph::new(lines), text_area);
}

fn draw_input(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    wrapped: &crate::state::text_area::Wrapped,
    is_empty: bool,
) {
    let is_focused = app.panes.focus() == Focus::Composer;
    let block = divider(if is_focused {
        theme::BORDER_FOCUSED
    } else {
        theme::BORDER
    });
    let inside = block.inner(area);
    frame.render_widget(block, area);
    app.hits.push(Hit {
        area,
        target: HitTarget::Focus(Focus::Composer),
    });
    let text_area = Rect {
        x: inside.x + 1,
        width: inside.width.saturating_sub(2),
        ..inside
    };
    if is_empty {
        let hint = span("Message the agent", theme::DISABLED);
        frame.render_widget(Line::from(hint), text_area);
    }
    let first = wrapped.first_row(inside.height);
    let rows: Vec<Line> = input_rows(wrapped).skip(first).collect();
    if !is_empty {
        frame.render_widget(Paragraph::new(rows), text_area);
    }
    if is_focused && app.overlay.is_none() {
        super::overlay::place_cursor(
            frame,
            text_area,
            wrapped.cursor_row - first,
            wrapped.cursor_column,
        );
    }
}

fn draw_settings(app: &App, frame: &mut Frame, area: Rect, chat: &ChatId) {
    let mut left = vec![span(
        format!(" {}", app.chats.model_label(chat)),
        theme::MUTED,
    )];
    if let Some(thinking) = app.chats.thinking(chat) {
        left.push(span(format!(" · {}", thinking.label), theme::MUTED));
    }
    if let Some(mode) = app.chats.mode(chat) {
        left.push(span(format!(" · {}", mode.label), theme::MUTED));
    }
    let agent = match chat {
        ChatId::Agent(id) => app.chats.agent(id),
        ChatId::New { .. } => None,
    };
    let context = agent
        .and_then(|agent| agent.last_usage)
        .and_then(|usage| usage.context_percent())
        .map(|percent| {
            let color = match percent {
                0..70 => theme::MUTED,
                70..90 => theme::WARNING,
                _ => theme::ERROR,
            };
            span(format!("{percent}% context "), color)
        });
    let line = spread(left, context.into_iter().collect(), usize::from(area.width));
    frame.render_widget(line, area);
}
