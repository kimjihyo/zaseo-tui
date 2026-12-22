use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use crate::input::key::{Code, Key};

/// Editable text with a cursor, as in the chat composer and the prompts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextArea {
    text: String,
    /// A byte offset on a grapheme boundary.
    cursor: usize,
}

/// The text wrapped to a width, and where the cursor lands in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    pub rows: Vec<String>,
    pub cursor_row: usize,
    pub cursor_column: usize,
}

impl Wrapped {
    /// The first row to show for the cursor to be among this many rows.
    pub fn first_row(&self, height: u16) -> usize {
        (self.cursor_row + 1).saturating_sub(usize::from(height.max(1)))
    }
}

impl TextArea {
    pub fn with_text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            cursor: text.len(),
            text,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn take(&mut self) -> String {
        self.cursor = 0;
        std::mem::take(&mut self.text)
    }

    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }

    /// Edits or moves. Says whether the key meant anything here.
    pub fn handle(&mut self, key: Key) -> bool {
        if key.command {
            return self.handle_command(key.code);
        }
        match (key.code, key.ctrl, key.alt) {
            (Code::Char('b') | Code::Left, _, true) => self.cursor = self.word_start(),
            (Code::Char('f') | Code::Right, _, true) => self.cursor = self.word_end(),
            (Code::Backspace, _, true) | (Code::Char('w'), true, _) => {
                self.delete_to(self.word_start());
            }
            (Code::Backspace, ..) | (Code::Char('h'), true, _) => {
                self.delete_to(self.before_cursor());
            }
            (Code::Delete, ..) | (Code::Char('d'), true, _) => self.delete_to(self.after_cursor()),
            (Code::Char('u'), true, _) => self.delete_to(self.line_start()),
            (Code::Char('k'), true, _) => self.delete_to(self.line_end()),
            (Code::Left, ..) | (Code::Char('b'), true, _) => self.cursor = self.before_cursor(),
            (Code::Right, ..) | (Code::Char('f'), true, _) => self.cursor = self.after_cursor(),
            (Code::Up, ..) | (Code::Char('p'), true, _) => self.move_line(-1),
            (Code::Down, ..) | (Code::Char('n'), true, _) => self.move_line(1),
            (Code::Home, ..) | (Code::Char('a'), true, _) => self.cursor = self.line_start(),
            (Code::End, ..) | (Code::Char('e'), true, _) => self.cursor = self.line_end(),
            _ => match key.typed() {
                Some(character) => self.insert(character.encode_utf8(&mut [0; 4])),
                None => return false,
            },
        }
        true
    }

    fn handle_command(&mut self, code: Code) -> bool {
        match code {
            Code::Left => self.cursor = self.line_start(),
            Code::Right => self.cursor = self.line_end(),
            Code::Up => self.cursor = 0,
            Code::Down => self.cursor = self.text.len(),
            Code::Backspace => self.delete_to(self.line_start()),
            Code::Delete => self.delete_to(self.line_end()),
            _ => return false,
        }
        true
    }

    fn before(&self) -> &str {
        self.text.get(..self.cursor).unwrap_or_default()
    }

    fn after(&self) -> &str {
        self.text.get(self.cursor..).unwrap_or_default()
    }

    fn before_cursor(&self) -> usize {
        let last = self.before().graphemes(true).next_back();
        self.cursor - last.map_or(0, str::len)
    }

    fn after_cursor(&self) -> usize {
        let next = self.after().graphemes(true).next();
        self.cursor + next.map_or(0, str::len)
    }

    fn line_start(&self) -> usize {
        self.before().rfind('\n').map_or(0, |newline| newline + 1)
    }

    fn line_end(&self) -> usize {
        let length = self.after().find('\n').unwrap_or(self.after().len());
        self.cursor + length
    }

    fn word_start(&self) -> usize {
        let mut words = self.before().split_word_bound_indices().rev();
        words
            .find(|(_, word)| !word.trim().is_empty())
            .map_or(0, |(start, _)| start)
    }

    fn word_end(&self) -> usize {
        let mut words = self.after().split_word_bound_indices();
        words
            .find(|(_, word)| !word.trim().is_empty())
            .map_or(self.text.len(), |(start, word)| {
                self.cursor + start + word.len()
            })
    }

    fn delete_to(&mut self, target: usize) {
        let range = target.min(self.cursor)..target.max(self.cursor);
        self.cursor = range.start;
        self.text.replace_range(range, "");
    }

    fn move_line(&mut self, lines: isize) {
        let column = self
            .text
            .get(self.line_start()..self.cursor)
            .map_or(0, str::width);
        let (start, end) = if lines < 0 {
            let start = self.line_start();
            if start == 0 {
                return;
            }
            let previous = self.text.get(..start - 1).unwrap_or_default();
            (previous.rfind('\n').map_or(0, |at| at + 1), start - 1)
        } else {
            let end = self.line_end();
            if end == self.text.len() {
                return;
            }
            let rest = self.text.get(end + 1..).unwrap_or_default();
            (end + 1, end + 1 + rest.find('\n').unwrap_or(rest.len()))
        };
        let line = self.text.get(start..end).unwrap_or_default();
        let mut width = 0;
        self.cursor = start
            + line
                .grapheme_indices(true)
                .find(|(_, grapheme)| {
                    width += grapheme.width();
                    width > column
                })
                .map_or(line.len(), |(offset, _)| offset);
    }

    pub fn wrap(&self, width: usize) -> Wrapped {
        let width = width.max(2);
        let mut rows = vec![String::new()];
        let (mut column, mut cursor) = (0, (0, 0));
        for (offset, grapheme) in self.text.grapheme_indices(true) {
            let is_newline = grapheme == "\n";
            let grapheme_width = if is_newline { 0 } else { grapheme.width() };
            if column + grapheme_width > width {
                rows.push(String::new());
                column = 0;
            }
            if offset == self.cursor {
                cursor = (rows.len() - 1, column);
            }
            if is_newline {
                rows.push(String::new());
                column = 0;
            } else if let Some(row) = rows.last_mut() {
                row.push_str(grapheme);
                column += grapheme_width;
            }
        }
        if self.cursor == self.text.len() {
            if column >= width {
                rows.push(String::new());
                column = 0;
            }
            cursor = (rows.len() - 1, column);
        }
        Wrapped {
            rows,
            cursor_row: cursor.0,
            cursor_column: cursor.1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presses keys and shows the text with `|` at the cursor.
    fn edit(text: &str, keys: &str) -> String {
        let mut area = TextArea::with_text(text);
        for name in keys.split(' ').filter(|name| !name.is_empty()) {
            assert!(area.handle(Key::parse(name).unwrap()), "{name}");
        }
        let mut shown = area.text.clone();
        shown.insert(area.cursor, '|');
        shown
    }

    #[test]
    fn it_edits_by_character_word_and_line() {
        assert_eq!(edit("한글", "backspace a"), "한a|");
        assert_eq!(edit("one two", "ctrl-w"), "one |");
        assert_eq!(edit("one two  ", "alt-b"), "one |two  ");
        assert_eq!(edit("one\ntwo", "ctrl-u backspace"), "one|");
        assert_eq!(edit("one two", "home alt-f ctrl-k"), "one|");
        assert_eq!(edit("👨‍👩‍👧", "left delete"), "|");
        assert_eq!(edit("one\ntwo", "cmd-left x cmd-right y"), "one\nxtwoy|");
        assert_eq!(edit("one\ntwo", "cmd-backspace cmd-up x"), "x|one\n");
    }

    #[test]
    fn moving_between_lines_keeps_the_column() {
        assert_eq!(edit("abcd\nef\nghij", "left up"), "abcd\nef|\nghij");
        assert_eq!(edit("한글\nabcd", "left up"), "한|글\nabcd");
        assert_eq!(edit("abcd\nef", "home up down down"), "abcd\n|ef");
    }

    #[test]
    fn wrapping_tracks_the_cursor() {
        let wrapped = TextArea::with_text("abcdef\n한글").wrap(4);
        assert_eq!(wrapped.rows, ["abcd", "ef", "한글", ""]);
        assert_eq!((wrapped.cursor_row, wrapped.cursor_column), (3, 0));
        let wrapped = TextArea::default().wrap(4);
        assert_eq!((wrapped.cursor_row, wrapped.cursor_column), (0, 0));
    }

    #[test]
    fn pasted_line_endings_are_normalized() {
        let mut area = TextArea::default();
        area.insert("a\r\nb\rc");
        assert_eq!(area.text(), "a\nb\nc");
    }

    #[test]
    fn keys_that_mean_nothing_are_refused() {
        assert!(!TextArea::default().handle(Key::parse("ctrl-x").unwrap()));
        assert!(!TextArea::default().handle(Key::parse("tab").unwrap()));
        assert!(!TextArea::default().handle(Key::parse("cmd-b").unwrap()));
    }
}
