use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use zaseo_editor::{Color as GridColor, Highlight};
use zaseo_shell::Color as ShellColor;

use super::shimmer::shimmer;
use super::text::{printable, span};
use super::{draw_pane, list, theme};
use crate::state::app::App;
use crate::state::panes::Focus;

pub(super) fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let editor = &app.root.editor;
    let mut title = vec![span(" Editor ", theme::TEXT)];
    if editor.unsaved_count > 0 {
        title.push(span(
            format!("● {} unsaved ", editor.unsaved_count),
            theme::WARNING,
        ));
    }
    if !app.root.comments.is_empty() {
        title.push(span(
            format!("✎ {} ", app.root.comments.len()),
            theme::ACCENT,
        ));
    }
    if let Some(activity) = &editor.activity {
        let text = format!("◌ {}… ", printable(activity));
        let style = Style::new().fg(theme::INFO);
        title.extend(shimmer(&text, app.shimmer_step, style));
    }
    let area = draw_pane(app, frame, area, Focus::Editor, Line::from(title));
    if app.root.editor.is_broken {
        list::draw_message(
            frame,
            area,
            "Neovim couldn't start. Install Neovim 0.13 or newer with script/setup.",
        );
        return;
    }
    let grid = &app.root.editor.grid;
    let buffer = frame.buffer_mut();
    for (row, y) in (0..grid.height()).zip(area.top()..area.bottom()) {
        for (cell, x) in grid.row(row).iter().zip(area.left()..area.right()) {
            if let Some(target) = buffer.cell_mut(Position::new(x, y)) {
                target.set_symbol(&cell.text);
                target.set_style(grid_style(grid.highlight(cell.highlight)));
            }
        }
    }
    if app.panes.focus() == Focus::Editor && app.overlay.is_none() {
        let (row, column) = grid.cursor();
        super::overlay::place_cursor(frame, area, row, column);
    }
}

fn grid_style(highlight: Highlight) -> Style {
    let color = |color: Option<GridColor>, fallback| {
        color.map_or(fallback, |GridColor(red, green, blue)| {
            Color::Rgb(red, green, blue)
        })
    };
    let mut style = Style::reset()
        .fg(color(highlight.foreground, theme::TEXT))
        .bg(color(highlight.background, theme::EDITOR_BACKGROUND));
    for (is_on, modifier) in [
        (highlight.is_reversed, Modifier::REVERSED),
        (highlight.is_bold, Modifier::BOLD),
        (highlight.is_italic, Modifier::ITALIC),
        (highlight.is_underlined, Modifier::UNDERLINED),
        (highlight.is_struck, Modifier::CROSSED_OUT),
    ] {
        if is_on {
            style = style.add_modifier(modifier);
        }
    }
    style
}

fn shell_color(color: ShellColor, fallback: Color) -> Color {
    match color {
        ShellColor::Default => fallback,
        ShellColor::Idx(index) => theme::ansi(index),
        ShellColor::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

pub(super) fn draw_terminal(app: &mut App, frame: &mut Frame, area: Rect) {
    let is_scrolled = app
        .root
        .shell
        .as_ref()
        .is_some_and(|shell| shell.screen.is_scrolled_back());
    let title = if is_scrolled {
        " Terminal (scrolled back) "
    } else {
        " Terminal "
    };
    let title = Line::from(span(title, theme::TEXT));
    let area = draw_pane(app, frame, area, Focus::Terminal, title);
    let Some(shell) = &app.root.shell else {
        return;
    };
    let screen = shell.screen.contents();
    let buffer = frame.buffer_mut();
    for (row, y) in (0..).zip(area.top()..area.bottom()) {
        for (column, x) in (0..).zip(area.left()..area.right()) {
            let Some(target) = buffer.cell_mut(Position::new(x, y)) else {
                continue;
            };
            let Some(cell) = screen.cell(row, column) else {
                target.set_bg(theme::EDITOR_BACKGROUND);
                continue;
            };
            if cell.is_wide_continuation() {
                target.set_symbol("");
                continue;
            }
            let contents = cell.contents();
            target.set_symbol(if contents.is_empty() { " " } else { contents });
            let mut style = Style::reset()
                .fg(shell_color(cell.fgcolor(), theme::TEXT))
                .bg(shell_color(cell.bgcolor(), theme::EDITOR_BACKGROUND));
            for (is_on, modifier) in [
                (cell.bold(), Modifier::BOLD),
                (cell.italic(), Modifier::ITALIC),
                (cell.underline(), Modifier::UNDERLINED),
                (cell.inverse(), Modifier::REVERSED),
            ] {
                if is_on {
                    style = style.add_modifier(modifier);
                }
            }
            target.set_style(style);
        }
    }
    let is_cursor_shown = !screen.hide_cursor() && !is_scrolled;
    if app.panes.focus() == Focus::Terminal && app.overlay.is_none() && is_cursor_shown {
        let (row, column) = screen.cursor_position();
        super::overlay::place_cursor(frame, area, usize::from(row), usize::from(column));
    }
}
