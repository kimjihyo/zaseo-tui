//! iTerm2's menus take the cmd shortcuts, and it turns option into special
//! characters. Mappings in a session's profile come before both, so these make
//! it pass on the keys that shortcuts use.
//!
//! Its side is `sources/Keyboard/iTermKeystroke.m` and
//! `iTermKeyBindingAction.h`.

use serde_json::{Map, Value, json};

use super::key::{Code, Key, latin_to_hangul, without_shift};
use super::keymap::{BINDINGS, sequences};

const SEND_ESCAPE_SEQUENCE: u8 = 10;

const SHIFT: u32 = 0x2_0000;
const CONTROL: u32 = 0x4_0000;
const OPTION: u32 = 0x8_0000;
const COMMAND: u32 = 0x10_0000;
const NUMERIC_PAD: u32 = 0x20_0000;

/// Keys that text fields and Neovim know, on top of the shortcuts.
fn editing_keys() -> impl Iterator<Item = Key> {
    let codes = [
        Code::Left,
        Code::Right,
        Code::Up,
        Code::Down,
        Code::Backspace,
        Code::Delete,
    ];
    let modifiers = [(true, false), (true, true), (false, false), (false, true)];
    codes.into_iter().flat_map(move |code| {
        modifiers.into_iter().map(move |(command, shift)| Key {
            command,
            alt: !command,
            shift,
            ..Key::plain(code)
        })
    })
}

/// A profile's `Keyboard Map` with every key that needs one, except those
/// left to iTerm2.
pub fn key_map(left_to_terminal: &[Key]) -> Value {
    let shortcuts = BINDINGS
        .iter()
        .flat_map(|binding| sequences(binding.keys))
        .flatten();
    let mut mappings = Map::new();
    for key in shortcuts.chain(editing_keys()) {
        let is_taken = key.command || key.alt || (key.ctrl && key.code == Code::Tab);
        if !is_taken || left_to_terminal.contains(&key) {
            continue;
        }
        let Some(sequence) = escape_sequence(key) else {
            continue;
        };
        for name in names(key) {
            let mapping = json!({"Action": SEND_ESCAPE_SEQUENCE, "Text": sequence});
            mappings.insert(name, mapping);
        }
    }
    Value::Object(mappings)
}

/// iTerm2's names for a key: the character it reports, which depends on the
/// input source, and the modifiers.
fn names(key: Key) -> Vec<String> {
    let mut flags = 0;
    for (is_held, flag) in [
        (key.shift, SHIFT),
        (key.ctrl, CONTROL),
        (key.alt, OPTION),
        (key.command, COMMAND),
    ] {
        if is_held {
            flags |= flag;
        }
    }
    let characters = match key.code {
        Code::Char(character) => {
            let unshifted = without_shift(character);
            if unshifted.is_some() {
                flags |= SHIFT;
            }
            let latin = [Some(character), unshifted].into_iter().flatten();
            latin
                .flat_map(|latin| [Some(latin), latin_to_hangul(latin)])
                .flatten()
                .map(u32::from)
                .collect()
        }
        Code::Tab if key.shift => vec![0x19],
        Code::Tab => vec![0x09],
        Code::Enter => vec![0x0d],
        Code::Escape => vec![0x1b],
        Code::Backspace => vec![0x7f],
        Code::Up => vec![0xf700],
        Code::Down => vec![0xf701],
        Code::Left => vec![0xf702],
        Code::Right => vec![0xf703],
        Code::Function(number) => vec![0xf703 + u32::from(number)],
        Code::Delete => vec![0xf728],
        Code::Home => vec![0xf729],
        Code::End => vec![0xf72b],
        Code::PageUp => vec![0xf72c],
        Code::PageDown => vec![0xf72d],
    };
    if matches!(key.code, Code::Up | Code::Down | Code::Left | Code::Right) {
        flags |= NUMERIC_PAD;
    }
    characters
        .into_iter()
        .map(|character| format!("{character:#x}-{flags:#x}"))
        .collect()
}

/// The key in the kitty keyboard protocol, without the leading escape.
fn escape_sequence(key: Key) -> Option<String> {
    let modifiers = 1
        + u8::from(key.shift)
        + 2 * u8::from(key.alt)
        + 4 * u8::from(key.ctrl)
        + 8 * u8::from(key.command);
    let (number, end) = match key.code {
        Code::Char(character) => (u32::from(character), 'u'),
        Code::Tab => (9, 'u'),
        Code::Enter => (13, 'u'),
        Code::Escape => (27, 'u'),
        Code::Backspace => (127, 'u'),
        Code::Up => (1, 'A'),
        Code::Down => (1, 'B'),
        Code::Right => (1, 'C'),
        Code::Left => (1, 'D'),
        Code::Home => (1, 'H'),
        Code::End => (1, 'F'),
        Code::Delete => (3, '~'),
        Code::PageUp => (5, '~'),
        Code::PageDown => (6, '~'),
        Code::Function(number) => {
            let number = u32::from(number);
            let code = match number {
                1..=5 => number + 10,
                6..=10 => number + 11,
                11..=12 => number + 12,
                _ => return None,
            };
            (code, '~')
        }
    };
    Some(format!("[{number};{modifiers}{end}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(map: &Value, name: &str) -> Option<String> {
        Some(map.get(name)?.get("Text")?.as_str()?.to_string())
    }

    #[test]
    fn a_shortcut_is_passed_on_whatever_the_input_source() {
        let map = key_map(&[]);
        for name in ["0x70-0x100000", "0x3154-0x100000"] {
            assert_eq!(sent(&map, name).as_deref(), Some("[112;9u"), "{name}");
        }
        // Korean types the same for most letters with Shift.
        for name in ["0x46-0x120000", "0x66-0x120000", "0x3139-0x120000"] {
            assert_eq!(sent(&map, name).as_deref(), Some("[70;9u"), "{name}");
        }
        assert_eq!(
            sent(&map, "0xf702-0x300000").as_deref(),
            Some("[1;9D"),
            "arrows count as the numeric pad"
        );
    }

    #[test]
    fn other_keys_stay_with_iterm() {
        let map = key_map(&[Key::parse("cmd-p").unwrap()]);
        assert_eq!(sent(&map, "0x70-0x100000"), None, "left to it");
        assert_eq!(sent(&map, "0x31-0x100000"), None, "cmd-1 picks its tab");
        assert_eq!(sent(&map, "0x76-0x100000"), None, "cmd-v pastes");
        assert_eq!(sent(&map, "0x61-0x40000"), None, "ctrl-a arrives anyway");
    }

    #[test]
    fn no_key_is_mapped_to_two_shortcuts() {
        let mut seen: Vec<(String, Key)> = Vec::new();
        for key in BINDINGS.iter().flat_map(|binding| sequences(binding.keys)) {
            for key in key {
                for name in names(key) {
                    let other = seen.iter().find(|(seen, _)| *seen == name);
                    assert!(other.is_none_or(|(_, other)| *other == key), "{key}");
                    seen.push((name, key));
                }
            }
        }
    }
}
