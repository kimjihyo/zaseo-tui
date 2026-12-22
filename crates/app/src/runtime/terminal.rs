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
    SetTitle, disable_raw_mode, enable_raw_mode, supports_keyboard_enhancement,
};
use ratatui::backend::CrosstermBackend;
use zaseo_editor::CursorShape;

use crate::input::iterm;
use crate::input::key::Key;
use crate::state::app::App;
use crate::state::panes::Focus;
use crate::view::View;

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
        let drawn = self.screen.draw(|frame| view.draw(app, frame)).map(drop);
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

/// Replaces the key mappings of this session alone. iTerm2 asks the user the
/// first time.
fn map_iterm_keys(mappings: &serde_json::Value) -> std::io::Result<()> {
    let mappings = base64::engine::general_purpose::STANDARD.encode(mappings.to_string());
    let sequence = format!("\x1b]1337;SetProfileProperty=Keyboard Map={mappings}\x07");
    execute!(stdout(), Print(sequence))
}

/// Undoes everything, as far as the terminal still listens.
fn give_back() {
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
