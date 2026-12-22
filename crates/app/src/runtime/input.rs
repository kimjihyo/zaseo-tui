use crossterm::event::{Event as TerminalEvent, KeyEventKind, MouseButton, MouseEventKind};

use crate::input::key::Key;
use crate::state::event::{Event, Mouse, MouseKind};

pub(super) fn translate(event: TerminalEvent) -> Option<Event> {
    match event {
        TerminalEvent::Key(key) if key.kind != KeyEventKind::Release => {
            Key::from_event(key).map(Event::Key)
        }
        TerminalEvent::Paste(text) => Some(Event::Paste(normalize_lines(&text))),
        TerminalEvent::Resize(width, height) => Some(Event::Resize { width, height }),
        TerminalEvent::Mouse(mouse) => {
            let kind = match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => MouseKind::Press,
                MouseEventKind::Drag(MouseButton::Left) => MouseKind::Drag,
                MouseEventKind::Up(MouseButton::Left) => MouseKind::Release,
                MouseEventKind::ScrollUp => MouseKind::WheelUp,
                MouseEventKind::ScrollDown => MouseKind::WheelDown,
                _ => return None,
            };
            Some(Event::Mouse(Mouse {
                kind,
                column: mouse.column,
                row: mouse.row,
            }))
        }
        _ => None,
    }
}

/// Terminals send pasted line breaks as carriage returns.
fn normalize_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};

    #[test]
    fn releases_and_moves_are_nobodys_business() {
        let mut key = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        assert!(translate(TerminalEvent::Key(key)).is_some());
        key.kind = KeyEventKind::Release;
        assert_eq!(translate(TerminalEvent::Key(key)), None);
        let mouse = MouseEvent {
            kind: MouseEventKind::Moved,
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(translate(TerminalEvent::Mouse(mouse)), None);
    }

    #[test]
    fn pasted_line_breaks_become_newlines() {
        assert_eq!(
            translate(TerminalEvent::Paste("a\rb\r\nc\nd".into())),
            Some(Event::Paste("a\nb\nc\nd".into()))
        );
    }
}
