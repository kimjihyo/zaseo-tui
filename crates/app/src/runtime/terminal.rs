use std::io::{Stdout, stdout};

use anyhow::Result;
use base64::Engine as _;
use crossterm::cursor::{SetCursorStyle, Show};
use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::style::Print;
use crossterm::terminal::{
    BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen, LeaveAlternateScreen,
    SetTitle, disable_raw_mode, enable_raw_mode, supports_keyboard_enhancement, window_size,
};
use ratatui::backend::CrosstermBackend;
use zaseo_editor::CursorShape;

use super::pictures;
use crate::input::iterm;
use crate::input::key::Key;
use crate::state::app::App;
use crate::state::panes::Focus;
use crate::state::pictures::PixelSize;
use crate::view::View;

const ITERM_WITH_PICTURES: (u32, u32) = (3, 6);
/// For terminals that don't tell.
const USUAL_CELL: PixelSize = PixelSize {
    width: 8,
    height: 17,
};

/// The user's terminal, taken over until this is closed or dropped.
pub(super) struct Terminal {
    screen: ratatui::Terminal<CrosstermBackend<Stdout>>,
    cursor_shape: Option<CursorShape>,
    title: String,
    is_open: bool,
}

impl Terminal {
    pub(super) fn open(left_to_terminal: &[Key]) -> Result<Self> {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            give_back();
            previous_hook(panic);
        }));
        enable_raw_mode()?;
        execute!(
            stdout(),
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        // Lets the terminal tell ctrl-i from tab and shift-enter from enter.
        if supports_keyboard_enhancement().unwrap_or(false) {
            let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
            execute!(stdout(), PushKeyboardEnhancementFlags(flags))?;
        }
        if is_iterm() {
            map_iterm_keys(&iterm::key_map(left_to_terminal))?;
        }
        Ok(Self {
            screen: ratatui::Terminal::new(CrosstermBackend::new(stdout()))?,
            cursor_shape: None,
            title: String::new(),
            is_open: true,
        })
    }

    pub(super) fn size(&self) -> Result<(u16, u16)> {
        let size = self.screen.size()?;
        Ok((size.width, size.height))
    }

    pub(super) fn draw(&mut self, app: &mut App, view: &mut View) -> Result<()> {
        execute!(stdout(), BeginSynchronizedUpdate)?;
        let drawn = self.screen.draw(|frame| {
            view.draw(app, frame);
            for placement in app.pictures.take_placements() {
                pictures::place(placement);
            }
        });
        let drawn = drawn.map(drop);
        execute!(stdout(), EndSynchronizedUpdate)?;
        drawn?;
        self.shape_cursor(app)?;
        self.name_window(app)
    }

    fn shape_cursor(&mut self, app: &App) -> Result<()> {
        let is_in_editor = app.panes.focus() == Focus::Editor && app.overlay.is_none();
        let shape = if is_in_editor {
            app.root.editor.grid.cursor_shape()
        } else {
            CursorShape::Bar
        };
        if self.cursor_shape == Some(shape) {
            return Ok(());
        }
        self.cursor_shape = Some(shape);
        let style = match shape {
            CursorShape::Block => SetCursorStyle::SteadyBlock,
            CursorShape::Bar => SetCursorStyle::SteadyBar,
            CursorShape::Underline => SetCursorStyle::SteadyUnderScore,
        };
        execute!(stdout(), style)?;
        Ok(())
    }

    fn name_window(&mut self, app: &App) -> Result<()> {
        let directory = app.root_path.file_name().unwrap_or_default();
        let title = directory.to_string_lossy();
        if self.title != title {
            execute!(stdout(), SetTitle(&title))?;
            self.title = title.into_owned();
        }
        Ok(())
    }

    pub(super) fn close(&mut self) {
        if std::mem::take(&mut self.is_open) {
            give_back();
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.close();
    }
}

fn is_iterm() -> bool {
    let is = |name, value| std::env::var(name).is_ok_and(|current| current == value);
    let is_multiplexed = std::env::var_os("TMUX").is_some();
    !is_multiplexed && (is("LC_TERMINAL", "iTerm2") || is("TERM_PROGRAM", "iTerm.app"))
}

/// The size of a cell in pixels, if the terminal shows pictures as text (see
/// `view/picture.rs`).
pub(super) fn cell_size() -> Option<PixelSize> {
    if !shows_pictures() {
        return None;
    }
    let size = window_size().ok()?;
    let side = |pixels: u16, cells: u16| u32::from(pixels.checked_div(cells).unwrap_or_default());
    let (width, height) = (side(size.width, size.columns), side(size.height, size.rows));
    Some(if width > 0 && height > 0 {
        PixelSize { width, height }
    } else {
        USUAL_CELL
    })
}

fn shows_pictures() -> bool {
    let variable = |name| std::env::var(name).ok();
    if std::env::var_os("TMUX").is_some() {
        return false;
    }
    if is_iterm() {
        let version = variable("LC_TERMINAL_VERSION").or_else(|| variable("TERM_PROGRAM_VERSION"));
        return version.is_some_and(|version| is_at_least(&version, ITERM_WITH_PICTURES));
    }
    variable("TERM").as_deref() == Some("xterm-kitty")
        || variable("TERM_PROGRAM").as_deref() == Some("ghostty")
}

fn is_at_least(version: &str, (major, minor): (u32, u32)) -> bool {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    (next(), next()) >= (major, minor)
}

/// Replaces the key mappings of this session alone. iTerm2 asks the user the
/// first time.
fn map_iterm_keys(mappings: &serde_json::Value) -> std::io::Result<()> {
    let mappings = base64::engine::general_purpose::STANDARD.encode(mappings.to_string());
    let sequence = format!("\x1b]1337;SetProfileProperty=Keyboard Map={mappings}\x07");
    execute!(stdout(), Print(sequence))
}

/// Undoes everything, as far as the terminal still listens.
fn give_back() {
    pictures::forget_all();
    if is_iterm() {
        map_iterm_keys(&serde_json::json!({})).ok();
    }
    execute!(
        stdout(),
        PopKeyboardEnhancementFlags,
        DisableBracketedPaste,
        DisableMouseCapture,
        SetCursorStyle::DefaultUserShape,
        LeaveAlternateScreen,
        Show
    )
    .ok();
    disable_raw_mode().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_at_least("3.7.9", ITERM_WITH_PICTURES));
        assert!(is_at_least("3.10", ITERM_WITH_PICTURES));
        assert!(is_at_least("4", ITERM_WITH_PICTURES));
        assert!(!is_at_least("3.5.14", ITERM_WITH_PICTURES));
        assert!(!is_at_least("", ITERM_WITH_PICTURES));
    }
}
