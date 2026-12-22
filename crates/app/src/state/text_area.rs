use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use crate::input::key::{Code, Key};

/// Editable text with a cursor, as in the chat composer and the prompts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextArea {
    text: String,
    /// A byte offset on a grapheme boundary.
    cursor: usize,
    /// Where the selection starts; it ends at the cursor.
    anchor: Option<usize>,
}

/// The text wrapped to a width, and where the cursor lands in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    pub rows: Vec<String>,
    /// Where each row starts in the text.
    starts: Vec<usize>,
    /// The selected bytes of each row.
    pub selected: Vec<Range<usize>>,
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
            anchor: None,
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
        self.anchor = None;
        std::mem::take(&mut self.text)
    }

    fn selection(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        let range = anchor.min(self.cursor)..anchor.max(self.cursor);
        (!range.is_empty()).then_some(range)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.text.get(self.selection()?).map(str::to_string)
    }

    /// What a key puts on the clipboard. `handle` does the rest of cutting.
    pub fn clip(&self, key: Key) -> Option<String> {
        let is_clip = key.command && matches!(key.code, Code::Char('c' | 'x'));
        self.selected_text().filter(|_| is_clip)
    }

    /// Moves the cursor to a cell of the wrapped text, selecting what is in
    /// between or nothing.
    pub fn point_at(&mut self, width: usize, row: usize, column: usize, is_selecting: bool) {
        let wrapped = self.wrap(width);
        let row = row.min(wrapped.rows.len() - 1);
        let text = wrapped.rows.get(row).map_or("", String::as_str);
        let start = wrapped.starts.get(row).copied().unwrap_or_default();
        self.anchor = is_selecting.then_some(self.anchor.unwrap_or(self.cursor));
        self.cursor = start + offset_at(text, column);
    }

    fn delete_selection(&mut self) -> bool {
        let selection = self.selection();
        self.anchor = None;
        let is_any = selection.is_some();
        if let Some(range) = selection {
            self.cursor = range.start;
            self.text.replace_range(range, "");
        }
        is_any
    }

    pub fn insert(&mut self, text: &str) {
        self.delete_selection();
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }

    /// Edits or moves. Says whether the key meant anything here.
    pub fn handle(&mut self, key: Key) -> bool {
        let is_move = matches!(
            key.code,
            Code::Left | Code::Right | Code::Up | Code::Down | Code::Home | Code::End
        );
        if is_move && key.shift {
            self.anchor.get_or_insert(self.cursor);
            return self.edit(key);
        }
        let is_plain = !key.command && !key.alt && !key.ctrl;
        match (key.code, self.selection()) {
            (Code::Char('a'), _) if key.command => {
                self.anchor = Some(0);
                self.cursor = self.text.len();
                true
            }
            (Code::Char('c'), _) if key.command => false,
            (Code::Char('x'), _) if key.command => self.delete_selection(),
            (Code::Backspace | Code::Delete, Some(_)) => self.delete_selection(),
            (Code::Left, Some(range)) if is_plain => self.leave_selection(range.start),
            (Code::Right, Some(range)) if is_plain => self.leave_selection(range.end),
            _ => {
                let selected = self.anchor;
                let is_typed = key.typed().is_some();
                if !is_typed {
                    self.anchor = None;
                }
                let is_known = self.edit(key);
                if !is_known {
                    self.anchor = selected;
                }
                is_known
            }
        }
    }

    fn leave_selection(&mut self, cursor: usize) -> bool {
        self.anchor = None;
        self.cursor = cursor;
        true
    }

    fn edit(&mut self, key: Key) -> bool {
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
        self.cursor = start + offset_at(line, column);
    }

    pub fn wrap(&self, width: usize) -> Wrapped {
        let width = width.max(2);
        let mut rows = vec![String::new()];
        let mut starts = vec![0];
        let mut selected = vec![0..0];
        let selection = self.selection().unwrap_or_default();
        let (mut column, mut cursor) = (0, (0, 0));
        for (offset, grapheme) in self.text.grapheme_indices(true) {
            let is_newline = grapheme == "\n";
            let grapheme_width = if is_newline { 0 } else { grapheme.width() };
            if column + grapheme_width > width {
                rows.push(String::new());
                starts.push(offset);
                column = 0;
            }
            if offset == self.cursor {
                cursor = (rows.len() - 1, column);
            }
            let rows_before = rows.len() - 1;
            if is_newline {
                rows.push(String::new());
                starts.push(offset + grapheme.len());
                column = 0;
            } else if let Some(row) = rows.last_mut() {
                if selection.contains(&offset) {
                    selected.resize(rows_before + 1, 0..0);
                    if let Some(range) = selected.last_mut() {
                        if range.start == range.end {
                            range.start = row.len();
                        }
                        range.end = row.len() + grapheme.len();
                    }
                }
                row.push_str(grapheme);
                column += grapheme_width;
            }
        }
        if self.cursor == self.text.len() {
            if column >= width {
                rows.push(String::new());
                starts.push(self.text.len());
                column = 0;
            }
            cursor = (rows.len() - 1, column);
        }
        selected.resize(rows.len(), 0..0);
        Wrapped {
            rows,
            starts,
            selected,
            cursor_row: cursor.0,
            cursor_column: cursor.1,
        }
    }
}

/// The start of the grapheme in a column of a line.
fn offset_at(line: &str, column: usize) -> usize {
    let mut width = 0;
    line.grapheme_indices(true)
        .find(|(_, grapheme)| {
            width += grapheme.width();
            width > column
        })
        .map_or(line.len(), |(offset, _)| offset)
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
    fn everything_can_be_selected_and_replaced() {
        assert_eq!(edit("one\n한글", "cmd-a x"), "x|");
        assert_eq!(edit("one\ntwo", "home cmd-a backspace"), "|");
        assert_eq!(edit("one two", "cmd-a cmd-x"), "|");
        assert_eq!(edit("one two", "cmd-a left x"), "x|one two");
        assert_eq!(edit("one two", "home cmd-a right x"), "one twox|");
        assert_eq!(edit("one two", "cmd-a ctrl-a x"), "x|one two");
    }

    #[test]
    fn shift_selects_while_moving() {
        assert_eq!(edit("one two", "shift-left shift-left x"), "one tx|");
        assert_eq!(edit("one two", "alt-shift-left delete"), "one |");
        assert_eq!(edit("one\ntwo", "shift-up backspace"), "one|");
        assert_eq!(edit("one\ntwo", "cmd-shift-left x"), "one\nx|");
        assert_eq!(edit("one", "shift-left shift-right backspace"), "on|");
    }

    #[test]
    fn a_selection_is_copied_and_pasted_over() {
        let key = |name: &str| Key::parse(name).unwrap();
        let mut area = TextArea::with_text("one two");
        assert_eq!(area.clip(key("cmd-c")), None);
        area.handle(key("cmd-a"));
        assert_eq!(area.clip(key("cmd-c")).as_deref(), Some("one two"));
        assert_eq!(area.clip(key("cmd-x")).as_deref(), Some("one two"));
        assert_eq!(area.clip(key("c")), None);
        area.insert("three");
        assert_eq!(area.text(), "three");
    }

    #[test]
    fn wrapping_tracks_the_selection() {
        let mut area = TextArea::with_text("abcdef\n\n한글");
        area.handle(Key::parse("cmd-a").unwrap());
        assert_eq!(area.wrap(4).selected, [0..4, 0..2, 0..0, 0..6, 0..0]);
        area.handle(Key::parse("shift-left").unwrap());
        assert_eq!(area.wrap(8).selected, [0..6, 0..0, 0..3]);
    }

    #[test]
    fn the_mouse_places_the_cursor_and_selects() {
        let mut area = TextArea::with_text("abcdef\n한글");
        let mut point = |row, column, is_selecting| {
            area.point_at(4, row, column, is_selecting);
            (area.cursor, area.selected_text())
        };
        assert_eq!(point(1, 1, false), (5, None));
        assert_eq!(point(2, 3, true), (10, Some("f\n한".into())));
        assert_eq!(point(0, 0, true), (0, Some("abcde".into())));
        assert_eq!(point(9, 9, true).0, 13);
        assert_eq!(point(1, 9, false), (6, None));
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
