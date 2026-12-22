use ratatui::layout::{Position, Rect};

use super::chats::ChatId;
use super::scroll::Line;

/// What the last draw showed of a chat, to tell what the mouse points at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShownText {
    pub area: Rect,
    /// One for each row that has text.
    pub lines: Vec<Line>,
}

impl ShownText {
    /// The cell at a point or the closest to it. Above and below the text,
    /// that is its very start and end.
    fn cell_at(&self, point: Position) -> Option<Cell> {
        let first = Cell {
            line: *self.lines.first()?,
            column: 0,
        };
        let Some(row) = point.y.checked_sub(self.area.y) else {
            return Some(first);
        };
        let cell = match self.lines.get(usize::from(row)) {
            Some(line) => Cell {
                line: *line,
                column: usize::from(point.x.saturating_sub(self.area.x)),
            },
            None => Cell {
                line: *self.lines.last()?,
                column: usize::MAX,
            },
        };
        Some(cell)
    }
}

/// A cell of a chat's text, wherever that is scrolled to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    line: Line,
    column: usize,
}

/// Text of a chat that the mouse went over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub chat: ChatId,
    /// The text wraps differently at another width, which ends the selection.
    width: u16,
    start: Cell,
    end: Cell,
    /// Where the mouse is while its button is down. The text can move under
    /// it.
    pointer: Option<Position>,
    /// The next draw, which knows the text, passes it on.
    pub is_copy_wanted: bool,
}

impl Selection {
    pub fn new(chat: ChatId, shown: &ShownText, point: Position) -> Option<Self> {
        let cell = shown.cell_at(point)?;
        Some(Self {
            chat,
            width: shown.area.width,
            start: cell,
            end: cell,
            pointer: Some(point),
            is_copy_wanted: false,
        })
    }

    pub fn drag_to(&mut self, point: Position) {
        self.pointer = Some(point);
    }

    /// Whether the mouse is above the text, or below it, if it left it.
    pub fn is_dragged_above(&self, area: Rect) -> Option<bool> {
        let row = self.pointer?.y;
        (row < area.y || row >= area.bottom()).then_some(row < area.y)
    }

    pub fn release(&mut self) {
        self.is_copy_wanted = true;
    }

    pub fn fits(&self, chat: &ChatId, width: u16) -> bool {
        self.chat == *chat && self.width == width
    }

    /// Ends it where the mouse is on the text about to be drawn.
    pub fn follow(&mut self, shown: &ShownText) {
        if let Some(cell) = self.pointer.and_then(|point| shown.cell_at(point)) {
            self.end = cell;
        }
        if self.is_copy_wanted {
            self.pointer = None;
        }
    }

    /// The part of the text it covers. `find` tells where a line is now.
    pub fn range(&self, find: impl Fn(Line) -> usize) -> SelectedRange {
        let mut ends = [self.start, self.end].map(|cell| (find(cell.line), cell.column));
        ends.sort_unstable();
        let [first, last] = ends;
        SelectedRange { first, last }
    }
}

/// From one cell to another, each a line and a column, with both of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedRange {
    first: (usize, usize),
    last: (usize, usize),
}

impl SelectedRange {
    pub fn lines(&self) -> std::ops::RangeInclusive<usize> {
        self.first.0..=self.last.0
    }

    /// The columns it covers of a line.
    pub fn columns(&self, line: usize) -> std::ops::Range<usize> {
        if !self.lines().contains(&line) {
            return 0..0;
        }
        let start = if line == self.first.0 {
            self.first.1
        } else {
            0
        };
        let end = if line == self.last.0 {
            self.last.1.saturating_add(1)
        } else {
            usize::MAX
        };
        start..end
    }
}

#[cfg(test)]
mod tests {
    use super::super::transcript::Place;
    use super::*;

    fn line(offset: usize) -> Line {
        Line {
            place: Place::END,
            offset,
        }
    }

    fn shown(first: usize) -> ShownText {
        ShownText {
            area: Rect::new(10, 5, 20, 3),
            lines: (first..first + 3).map(line).collect(),
        }
    }

    fn chat() -> ChatId {
        ChatId::Agent("a".into())
    }

    fn selection(from: (u16, u16), to: (u16, u16)) -> Selection {
        let mut selection = Selection::new(chat(), &shown(0), from.into()).unwrap();
        selection.drag_to(to.into());
        selection.follow(&shown(0));
        selection
    }

    #[test]
    fn it_reads_forwards_whichever_way_it_was_dragged() {
        for (from, to) in [((14, 5), (12, 7)), ((12, 7), (14, 5))] {
            let range = selection(from, to).range(|line| line.offset);
            assert_eq!(range.lines(), 0..=2);
            assert_eq!(range.columns(0), 4..usize::MAX);
            assert_eq!(range.columns(1), 0..usize::MAX);
            assert_eq!(range.columns(2), 0..3);
            assert_eq!(range.columns(3), 0..0);
        }
    }

    #[test]
    fn past_the_text_it_ends_with_the_text() {
        let range = selection((14, 6), (0, 40)).range(|line| line.offset);
        assert_eq!(range.lines(), 1..=2);
        assert_eq!(range.columns(2), 0..usize::MAX);
        let range = selection((14, 6), (29, 0)).range(|line| line.offset);
        assert_eq!((range.lines(), range.columns(0)), (0..=1, 0..usize::MAX));
    }

    #[test]
    fn text_that_scrolls_under_the_button_is_added() {
        let mut selection = selection((10, 5), (10, 7));
        selection.follow(&shown(40));
        assert_eq!(selection.range(|line| line.offset).lines(), 0..=42);
        selection.release();
        selection.follow(&shown(40));
        selection.follow(&shown(90));
        assert_eq!(selection.range(|line| line.offset).lines(), 0..=42);
    }
}
