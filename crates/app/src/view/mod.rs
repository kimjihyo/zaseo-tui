//! Draws the app. Drawing also tells the state how much fits, for scrolling,
//! and where everything is, for the mouse.

mod chat;
mod editor;
mod file_icon;
mod git;
mod list;
mod markdown;
mod overlay;
mod picker;
mod picture;
mod project;
mod pull_request;
mod search;
mod shimmer;
mod status_bar;
mod text;
mod theme;
mod timeline;
mod workspaces;

#[cfg(test)]
mod tests;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize as _};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear};

use crate::state::action::Action;
use crate::state::app::{App, Hit, HitTarget};
use crate::state::layout::Areas;
use crate::state::panel::Panel;
use crate::state::panes::Focus;

/// Draws frames, remembering what is slow to lay out.
#[derive(Default)]
pub struct View {
    history: chat::HistoryCache,
}

impl View {
    pub fn draw(&mut self, app: &mut App, frame: &mut Frame) {
        app.hits.clear();
        app.window = frame.area();
        frame.render_widget(Block::new().bg(theme::BACKGROUND), frame.area());
        let areas = app.areas();
        if let Some(area) = areas.workspaces {
            workspaces::draw(app, frame, area);
        }
        if let Some(area) = areas.chat {
            chat::draw(app, frame, area, &mut self.history);
        }
        if let Some(area) = areas.panel {
            draw_panel(app, frame, area);
        }
        if let Some(area) = areas.editor {
            editor::draw(app, frame, area);
        }
        if let Some(area) = areas.terminal {
            editor::draw_terminal(app, frame, area);
        }
        draw_dividers(app, frame, &areas);
        status_bar::draw(app, frame, areas.status_bar);
        overlay::draw(app, frame);
    }
}

/// Lets the borders between columns be dragged, and lights the one that is.
fn draw_dividers(app: &mut App, frame: &mut Frame, areas: &Areas) {
    let held = app.held_divider();
    for (divider, area) in areas.dividers() {
        if held == Some(divider) {
            let style = Style::new().fg(theme::BORDER_FOCUSED);
            frame.buffer_mut().set_style(area, style);
        }
        app.hits.push(Hit {
            area,
            target: HitTarget::Divider(divider),
        });
    }
}

/// Draws a pane's border, lit while the keyboard is in it, and returns the
/// space inside.
fn draw_pane(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    focus: Focus,
    title: Line<'static>,
) -> Rect {
    let is_focused = app.panes.focus().pane() == focus.pane();
    let color = if is_focused {
        theme::BORDER_FOCUSED
    } else {
        theme::BORDER
    };
    let block = Block::new()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(color))
        .title(title);
    let inside = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block.bg(theme::BACKGROUND), area);
    app.hits.push(Hit {
        area,
        target: HitTarget::Focus(focus),
    });
    inside
}

/// Draws a word that does something when clicked, at the end of the row.
fn draw_button(app: &mut App, frame: &mut Frame, row: Rect, text: &'static str, action: Action) {
    let width = u16::try_from(Line::from(text).width()).unwrap_or_default();
    let area = Rect {
        x: row.right().saturating_sub(width),
        width,
        height: 1,
        ..row
    }
    .intersection(row);
    frame.render_widget(text::span(text, theme::ACCENT), area);
    app.hits.push(Hit {
        area,
        target: HitTarget::Button(action),
    });
}

fn draw_panel(app: &mut App, frame: &mut Frame, area: Rect) {
    let mut spans = Vec::new();
    let mut column = area.x + 1;
    let mut tabs = Vec::new();
    for panel in Panel::ALL {
        let title = format!(" {} ", panel.title());
        let width = u16::try_from(title.len()).unwrap_or_default();
        tabs.push(Hit {
            area: Rect::new(column, area.y, width, 1),
            target: HitTarget::PanelTab(panel),
        });
        column += width;
        spans.push(text::span(
            title,
            if app.panel == panel {
                theme::TEXT
            } else {
                theme::DISABLED
            },
        ));
    }
    let inside = draw_pane(app, frame, area, Focus::Panel, Line::from(spans));
    app.hits.extend(tabs);
    match app.panel {
        Panel::Project => project::draw(app, frame, inside),
        Panel::Git => git::draw(app, frame, inside),
        Panel::PullRequest => pull_request::draw(app, frame, inside),
        Panel::Search => search::draw(app, frame, inside),
    }
}
