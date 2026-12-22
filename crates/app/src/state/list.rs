use crate::input::motion::Motion;

/// The selected row of a list and the part of it that shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListCursor {
    selected: usize,
    offset: usize,
    /// Rows that fit, as of the last draw.
    viewport: usize,
}

/// Rows kept visible around the selection.
const MARGIN: usize = 2;

impl ListCursor {
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index;
    }

    pub fn apply(&mut self, motion: Motion, count: Option<usize>, length: usize) {
        let last = length.saturating_sub(1);
        let steps = count.unwrap_or(1);
        let half = (self.viewport / 2).max(1);
        let page = self.viewport.saturating_sub(MARGIN).max(1);
        let target = match motion {
            Motion::Down => self.selected.saturating_add(steps),
            Motion::Up => self.selected.saturating_sub(steps),
            Motion::HalfPageDown => self.selected.saturating_add(half * steps),
            Motion::HalfPageUp => self.selected.saturating_sub(half * steps),
            Motion::PageDown => self.selected.saturating_add(page * steps),
            Motion::PageUp => self.selected.saturating_sub(page * steps),
            Motion::First => count.map_or(0, |line| line.saturating_sub(1)),
            Motion::Last => count.map_or(last, |line| line.saturating_sub(1)),
        };
        self.selected = target.min(last);
    }

    /// Fits the cursor to the list and the space it is drawn in.
    pub fn fit(&mut self, length: usize, viewport: usize) {
        self.viewport = viewport;
        self.selected = self.selected.min(length.saturating_sub(1));
        let margin = MARGIN.min(viewport.saturating_sub(1) / 2);
        let highest = self.selected.saturating_sub(margin);
        let lowest = (self.selected + margin + 1).saturating_sub(viewport);
        self.offset = self
            .offset
            .clamp(lowest.min(highest), highest)
            .min(length.saturating_sub(viewport));
    }

    /// The row number Vim's `relativenumber` shows.
    pub fn row_number(&self, index: usize) -> usize {
        if index == self.selected {
            index + 1
        } else {
            index.abs_diff(self.selected)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(selected: usize, length: usize, viewport: usize) -> ListCursor {
        let mut cursor = ListCursor::default();
        cursor.select(selected);
        cursor.fit(length, viewport);
        cursor
    }

    #[test]
    fn motions_stop_at_the_ends() {
        let mut cursor = cursor(0, 20, 10);
        let mut moved = |motion, count| {
            cursor.apply(motion, count, 20);
            cursor.selected()
        };
        assert_eq!(moved(Motion::Down, Some(5)), 5);
        assert_eq!(moved(Motion::Up, Some(50)), 0);
        assert_eq!(moved(Motion::HalfPageDown, None), 5);
        assert_eq!(moved(Motion::Last, None), 19);
        assert_eq!(moved(Motion::Last, Some(3)), 2);
        assert_eq!(moved(Motion::First, None), 0);
    }

    #[test]
    fn the_selection_stays_in_view_with_room_around_it() {
        assert_eq!(cursor(0, 100, 10).offset(), 0);
        assert_eq!(cursor(50, 100, 10).offset(), 43);
        assert_eq!(cursor(99, 100, 10).offset(), 90);
        assert_eq!(cursor(3, 4, 10).offset(), 0);
        assert_eq!(cursor(7, 4, 10).selected(), 3);
    }

    #[test]
    fn row_numbers_count_from_the_selection() {
        let cursor = cursor(4, 10, 10);
        assert_eq!(cursor.row_number(2), 2);
        assert_eq!(cursor.row_number(4), 5);
        assert_eq!(cursor.row_number(9), 5);
    }

    #[test]
    fn an_empty_list_has_nothing_to_move_through() {
        let mut cursor = cursor(0, 0, 10);
        cursor.apply(Motion::Down, None, 0);
        cursor.apply(Motion::Last, None, 0);
        assert_eq!(cursor.selected(), 0);
    }
}
