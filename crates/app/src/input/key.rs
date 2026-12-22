use std::fmt;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A key press with its modifiers. Shift is part of the character for keys
/// that type one, so `shift-o` is just `O`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub code: Code,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub command: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Code {
    Char(char),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Down,
    Up,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
}

const NAMES: [(&str, Code); 14] = [
    ("enter", Code::Enter),
    ("esc", Code::Escape),
    ("tab", Code::Tab),
    ("backspace", Code::Backspace),
    ("delete", Code::Delete),
    ("left", Code::Left),
    ("down", Code::Down),
    ("up", Code::Up),
    ("right", Code::Right),
    ("home", Code::Home),
    ("end", Code::End),
    ("pageup", Code::PageUp),
    ("pagedown", Code::PageDown),
    ("space", Code::Char(' ')),
];

impl Key {
    pub fn plain(code: Code) -> Self {
        Self {
            code,
            ctrl: false,
            alt: false,
            shift: false,
            command: false,
        }
    }

    pub fn from_event(event: KeyEvent) -> Option<Self> {
        let modifiers = event.modifiers;
        let mut shift = modifiers.contains(KeyModifiers::SHIFT);
        let is_command =
            modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);
        let code = match event.code {
            KeyCode::Char(' ') if is_command => Code::Char(' '),
            // Terminals name the key that was pressed, not what it types.
            KeyCode::Char(character) if is_command => {
                let latin = hangul_to_latin(character).unwrap_or(character);
                let character = if shift { shifted(latin) } else { latin };
                shift = false;
                Code::Char(character)
            }
            KeyCode::Char(character) => {
                let is_shifted_letter = shift && character.is_lowercase();
                shift = false;
                if is_shifted_letter {
                    Code::Char(character.to_uppercase().next().unwrap_or(character))
                } else {
                    Code::Char(character)
                }
            }
            KeyCode::BackTab => {
                shift = true;
                Code::Tab
            }
            KeyCode::Enter => Code::Enter,
            KeyCode::Esc => Code::Escape,
            KeyCode::Tab => Code::Tab,
            KeyCode::Backspace => Code::Backspace,
            KeyCode::Delete => Code::Delete,
            KeyCode::Left => Code::Left,
            KeyCode::Down => Code::Down,
            KeyCode::Up => Code::Up,
            KeyCode::Right => Code::Right,
            KeyCode::Home => Code::Home,
            KeyCode::End => Code::End,
            KeyCode::PageUp => Code::PageUp,
            KeyCode::PageDown => Code::PageDown,
            KeyCode::F(number) => Code::Function(number),
            _ => return None,
        };
        Some(Self {
            code,
            ctrl: modifiers.contains(KeyModifiers::CONTROL),
            alt: modifiers.contains(KeyModifiers::ALT),
            shift,
            command: modifiers.contains(KeyModifiers::SUPER),
        })
    }

    /// Reads names like `ctrl-a`, `shift-tab`, `O` or `enter`.
    pub fn parse(name: &str) -> Option<Self> {
        let mut key = Self::plain(Code::Escape);
        let mut rest = name;
        loop {
            if let Some(after) = rest.strip_prefix("ctrl-") {
                key.ctrl = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("alt-") {
                key.alt = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("shift-") {
                key.shift = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("cmd-") {
                key.command = true;
                rest = after;
            } else {
                break;
            }
        }
        let named = NAMES.iter().find(|(name, _)| *name == rest);
        key.code = match named {
            Some((_, code)) => *code,
            None => {
                let number = rest.strip_prefix('f').and_then(|rest| rest.parse().ok());
                if let Some(number) = number {
                    key.code = Code::Function(number);
                    return Some(key);
                }
                let mut characters = rest.chars();
                let character = characters.next()?;
                if characters.next().is_some() {
                    return None;
                }
                Code::Char(character)
            }
        };
        Some(key)
    }

    /// The same physical key on the Latin layout, so commands work while the
    /// Korean input source is on.
    pub fn latin(self) -> Self {
        let Code::Char(character) = self.code else {
            return self;
        };
        let latin = hangul_to_latin(character).unwrap_or(character);
        Self {
            code: Code::Char(latin),
            ..self
        }
    }

    /// The text this key types, if it types any.
    pub fn typed(self) -> Option<char> {
        match self.code {
            Code::Char(character) if !self.ctrl && !self.alt && !self.command => Some(character),
            _ => None,
        }
    }

    /// Neovim's notation, such as `<C-w>`.
    pub fn to_neovim(self) -> String {
        let name = match self.code {
            Code::Char('<') => "lt".to_string(),
            Code::Char(' ') => "Space".to_string(),
            Code::Char(character) => character.to_string(),
            Code::Enter => "CR".to_string(),
            Code::Escape => "Esc".to_string(),
            Code::Tab => "Tab".to_string(),
            Code::Backspace => "BS".to_string(),
            Code::Delete => "Del".to_string(),
            Code::Left => "Left".to_string(),
            Code::Down => "Down".to_string(),
            Code::Up => "Up".to_string(),
            Code::Right => "Right".to_string(),
            Code::Home => "Home".to_string(),
            Code::End => "End".to_string(),
            Code::PageUp => "PageUp".to_string(),
            Code::PageDown => "PageDown".to_string(),
            Code::Function(number) => format!("F{number}"),
        };
        let mut modifiers = String::new();
        for (is_held, letter) in [
            (self.ctrl, "C-"),
            (self.alt, "M-"),
            (self.shift, "S-"),
            (self.command, "D-"),
        ] {
            if is_held {
                modifiers.push_str(letter);
            }
        }
        if modifiers.is_empty() && name.chars().count() == 1 {
            return name;
        }
        format!("<{modifiers}{name}>")
    }

    /// The bytes a terminal sends for this key.
    pub fn to_terminal(self) -> Vec<u8> {
        if self.command {
            // What readline and its likes call the same thing.
            return match self.code {
                Code::Left => vec![0x01],
                Code::Right => vec![0x05],
                Code::Backspace => vec![0x15],
                Code::Delete => vec![0x0b],
                _ => Vec::new(),
            };
        }
        match self.code {
            Code::Left if self.alt => return b"\x1bb".to_vec(),
            Code::Right if self.alt => return b"\x1bf".to_vec(),
            _ => {}
        }
        let mut bytes = Vec::new();
        if self.alt {
            bytes.push(0x1b);
        }
        match self.code {
            Code::Char(character) if self.ctrl => bytes.extend(control_byte(character)),
            Code::Char(character) => {
                bytes.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
            }
            Code::Enter => bytes.push(b'\r'),
            Code::Escape => bytes.push(0x1b),
            Code::Tab if self.shift => bytes.extend_from_slice(b"\x1b[Z"),
            Code::Tab => bytes.push(b'\t'),
            Code::Backspace => bytes.push(0x7f),
            Code::Delete => bytes.extend_from_slice(b"\x1b[3~"),
            Code::Left => bytes.extend_from_slice(b"\x1b[D"),
            Code::Down => bytes.extend_from_slice(b"\x1b[B"),
            Code::Up => bytes.extend_from_slice(b"\x1b[A"),
            Code::Right => bytes.extend_from_slice(b"\x1b[C"),
            Code::Home => bytes.extend_from_slice(b"\x1b[H"),
            Code::End => bytes.extend_from_slice(b"\x1b[F"),
            Code::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
            Code::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
            Code::Function(number) => {
                bytes.extend_from_slice(function_key(number).as_bytes());
            }
        }
        bytes
    }
}

fn control_byte(character: char) -> Option<u8> {
    let upper = u8::try_from(character.to_ascii_uppercase()).ok()?;
    match upper {
        b' ' => Some(0),
        b'@'..=b'_' => Some(upper & 0x1f),
        _ => None,
    }
}

fn function_key(number: u8) -> &'static str {
    match number {
        1 => "\x1bOP",
        2 => "\x1bOQ",
        3 => "\x1bOR",
        4 => "\x1bOS",
        5 => "\x1b[15~",
        6 => "\x1b[17~",
        7 => "\x1b[18~",
        8 => "\x1b[19~",
        9 => "\x1b[20~",
        10 => "\x1b[21~",
        11 => "\x1b[23~",
        12 => "\x1b[24~",
        _ => "",
    }
}

const HANGUL: &str = "ㅁㅠㅊㅇㄷㄹㅎㅗㅑㅓㅏㅣㅡㅜㅐㅔㅂㄱㄴㅅㅕㅍㅈㅌㅛㅋㅃㅉㄸㄲㅆㅒㅖ₩";
const HANGUL_LATIN: &str = "abcdefghijklmnopqrstuvwxyzQWERTOP`";

fn hangul_to_latin(character: char) -> Option<char> {
    HANGUL
        .chars()
        .zip(HANGUL_LATIN.chars())
        .find(|(hangul, _)| *hangul == character)
        .map(|(_, latin)| latin)
}

/// What the Korean input source types with the key of a Latin character.
pub(super) fn latin_to_hangul(character: char) -> Option<char> {
    HANGUL
        .chars()
        .zip(HANGUL_LATIN.chars())
        .find(|(_, latin)| *latin == character)
        .map(|(hangul, _)| hangul)
}

const UNSHIFTED: &str = "`1234567890-=[]\\;',./";
const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";

/// What a key types with Shift, on the US layout.
fn shifted(character: char) -> char {
    let symbol = UNSHIFTED
        .chars()
        .zip(SHIFTED.chars())
        .find(|(plain, _)| *plain == character)
        .map(|(_, shifted)| shifted);
    symbol.unwrap_or_else(|| character.to_ascii_uppercase())
}

/// The key that types this with Shift, if it takes Shift.
pub(super) fn without_shift(character: char) -> Option<char> {
    if character.is_ascii_uppercase() {
        return Some(character.to_ascii_lowercase());
    }
    SHIFTED
        .chars()
        .zip(UNSHIFTED.chars())
        .find(|(shifted, _)| *shifted == character)
        .map(|(_, plain)| plain)
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (is_held, name) in [
            (self.ctrl, "ctrl-"),
            (self.alt, "alt-"),
            (self.shift, "shift-"),
            (self.command, "cmd-"),
        ] {
            if is_held {
                formatter.write_str(name)?;
            }
        }
        if let Some((name, _)) = NAMES.iter().find(|(_, code)| *code == self.code) {
            return formatter.write_str(name);
        }
        match self.code {
            Code::Char(character) => write!(formatter, "{character}"),
            Code::Function(number) => write!(formatter, "f{number}"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Key {
        Key::parse(name).unwrap()
    }

    #[test]
    fn names_round_trip() {
        for name in [
            "ctrl-a",
            "shift-tab",
            "O",
            "enter",
            "alt-enter",
            "cmd-F",
            "space",
            "-",
            "f",
            "f12",
            "shift-cmd-space",
            "ctrl--",
        ] {
            assert_eq!(key(name).to_string(), name);
        }
        assert_eq!(Key::parse("nonsense"), None);
    }

    #[test]
    fn shift_becomes_part_of_a_letter() {
        let event = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::SHIFT);
        assert_eq!(Key::from_event(event), Some(key("O")));
        let event = KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT);
        assert_eq!(Key::from_event(event), Some(key("shift-tab")));
    }

    #[test]
    fn a_command_is_named_by_what_its_key_types() {
        let command = |character, modifiers| {
            Key::from_event(KeyEvent::new(KeyCode::Char(character), modifiers)).unwrap()
        };
        let (shift, cmd) = (KeyModifiers::SHIFT, KeyModifiers::SUPER);
        assert_eq!(command('p', cmd), key("cmd-p"));
        assert_eq!(command('p', cmd | shift), key("cmd-P"));
        assert_eq!(command('ㅔ', cmd), key("cmd-p"));
        assert_eq!(command('ㄹ', cmd | shift), key("cmd-F"));
        assert_eq!(command('[', cmd | shift), key("cmd-{"));
        assert_eq!(command('-', KeyModifiers::CONTROL | shift), key("ctrl-_"));
        assert_eq!(command(' ', cmd | shift), key("cmd-shift-space"));
    }

    #[test]
    fn hangul_maps_to_the_key_it_sits_on() {
        assert_eq!(key("ㅓ").latin(), key("j"));
        assert_eq!(key("ㅐ").latin(), key("o"));
        assert_eq!(key("ㅒ").latin(), key("O"));
        assert_eq!(key("k").latin(), key("k"));
    }

    #[test]
    fn neovim_gets_its_own_notation() {
        for (name, expected) in [
            ("a", "a"),
            ("<", "<lt>"),
            ("ctrl-w", "<C-w>"),
            ("space", "<Space>"),
            ("shift-tab", "<S-Tab>"),
            ("한", "한"),
        ] {
            assert_eq!(key(name).to_neovim(), expected);
        }
    }

    #[test]
    fn a_terminal_gets_control_bytes_and_escapes() {
        assert_eq!(key("ctrl-c").to_terminal(), [3]);
        assert_eq!(key("ctrl-[").to_terminal(), [0x1b]);
        assert_eq!(key("alt-b").to_terminal(), b"\x1bb");
        assert_eq!(key("up").to_terminal(), b"\x1b[A");
        assert_eq!(key("alt-left").to_terminal(), b"\x1bb");
        assert_eq!(key("cmd-backspace").to_terminal(), [0x15]);
        assert_eq!(key("cmd-p").to_terminal(), b"");
        assert_eq!(key("한").to_terminal(), "한".as_bytes());
    }
}
