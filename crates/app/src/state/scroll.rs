use crate::input::motion::Motion;

/// A view of text that grows at its end, and stays at the end until scrolled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scroll {
    /// Lines below the view.
    below: usize,
    total: usize,
    viewport: usize,
    is_growing_above: bool,
}

const PAGE_OVERLAP: usize = 2;

impl Scroll {
    /// The first line that shows.
    pub fn top(&self) -> usize {
        self.total.saturating_sub(self.viewport + self.below)
    }

    pub fn is_at_end(&self) -> bool {
        self.below == 0
    }

    pub fn lines_below(&self) -> usize {
        self.below
    }

    pub fn to_end(&mut self) {
        self.below = 0;
    }

    /// The next growth is text put before what shows.
    pub fn expect_growth_above(&mut self) {
        self.is_growing_above = true;
    }

    pub fn apply(&mut self, motion: Motion, count: Option<usize>) {
        let steps = count.unwrap_or(1);
        let half = (self.viewport / 2).max(1);
        let page = self.viewport.saturating_sub(PAGE_OVERLAP).max(1);
        let highest = self.total.saturating_sub(self.viewport);
        let to_line = |line: usize| highest.saturating_sub(line.saturating_sub(1));
        self.below = match motion {
            Motion::Down => self.below.saturating_sub(steps),
            Motion::Up => self.below.saturating_add(steps),
            Motion::HalfPageDown => self.below.saturating_sub(half * steps),
            Motion::HalfPageUp => self.below.saturating_add(half * steps),
            Motion::PageDown => self.below.saturating_sub(page * steps),
            Motion::PageUp => self.below.saturating_add(page * steps),
            Motion::First => to_line(count.unwrap_or(1)),
            Motion::Last => count.map_or(0, to_line),
        }
        .min(highest);
    }

    /// Takes the text's size as it is about to be drawn, keeping what shows in
    /// place when text was added.
    pub fn fit(&mut self, total: usize, viewport: usize) {
        let growth = total.saturating_sub(self.total);
        if self.below > 0 && !self.is_growing_above {
            self.below += growth;
        }
        if growth > 0 {
            self.is_growing_above = false;
        }
        self.total = total;
        self.viewport = viewport;
        self.below = self.below.min(total.saturating_sub(viewport));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll() -> Scroll {
        let mut scroll = Scroll::default();
        scroll.fit(100, 10);
        scroll
    }

    #[test]
    fn it_follows_the_end_until_scrolled() {
        let mut scroll = scroll();
        assert_eq!(scroll.top(), 90);
        scroll.fit(110, 10);
        assert_eq!(scroll.top(), 100);
        scroll.apply(Motion::Up, Some(5));
        scroll.fit(120, 10);
        assert_eq!(scroll.top(), 95);
    }

    #[test]
    fn older_text_above_does_not_move_the_view() {
        let mut scroll = scroll();
        scroll.apply(Motion::First, None);
        scroll.expect_growth_above();
        scroll.fit(150, 10);
        assert_eq!(scroll.top(), 50);
    }

    #[test]
    fn motions_stop_at_the_ends_and_take_line_numbers() {
        let mut scroll = scroll();
        scroll.apply(Motion::Up, Some(1000));
        assert_eq!(scroll.top(), 0);
        scroll.apply(Motion::Last, Some(20));
        assert_eq!(scroll.top(), 19);
        scroll.apply(Motion::HalfPageDown, None);
        assert_eq!(scroll.top(), 24);
        scroll.apply(Motion::Last, None);
        assert!(scroll.is_at_end());
    }
}
