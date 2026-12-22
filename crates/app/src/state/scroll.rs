use super::transcript::Place;
use crate::input::motion::Motion;

/// A view of a chat that grows at its end, and stays at the end until
/// scrolled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scroll {
    /// Lines below the view.
    below: usize,
    total: usize,
    viewport: usize,
    anchor: Option<Anchor>,
    /// Something at the end opened or closed, which isn't a reason to move.
    is_held: bool,
}

/// What showed at the top when the view was last drawn. Text above it can
/// grow or fold without moving the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Anchor {
    line: Line,
    top: usize,
}

/// A line of a chat, whatever comes before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub place: Place,
    /// Lines from the start of that place.
    pub offset: usize,
}

const PAGE_OVERLAP: usize = 2;

impl Scroll {
    /// The first line that shows.
    pub fn top(&self) -> usize {
        self.total.saturating_sub(self.viewport + self.below)
    }

    /// Whether there is more text than fits.
    pub fn is_filled(&self) -> bool {
        self.viewport == 0 || self.total >= self.viewport
    }

    pub fn is_at_end(&self) -> bool {
        self.below == 0
    }

    pub fn lines_below(&self) -> usize {
        self.below
    }

    pub fn to_end(&mut self) {
        self.below = 0;
        self.is_held = false;
    }

    /// Keeps the next change of the text from moving the view, even at the
    /// end.
    pub fn hold(&mut self) {
        self.is_held = true;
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

    /// Takes the text's size as it is about to be drawn. `find` tells where a
    /// line is now.
    pub fn fit(&mut self, total: usize, viewport: usize, find: impl FnOnce(Line) -> usize) {
        let is_held = std::mem::take(&mut self.is_held);
        let anchor = self.anchor.filter(|_| self.below > 0 || is_held);
        if let Some(anchor) = anchor {
            let top = (find(anchor.line) + self.top()).saturating_sub(anchor.top);
            self.below = total.saturating_sub(viewport + top);
        }
        self.total = total;
        self.viewport = viewport;
        self.below = self.below.min(total.saturating_sub(viewport));
    }

    /// Remembers what is drawn at the top.
    pub fn remember(&mut self, line: Option<Line>) {
        let top = self.top();
        self.anchor = line.map(|line| Anchor { line, top });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chat of lines that are places of their own, `above` of them before
    /// the one with number 0.
    fn draw(scroll: &mut Scroll, above: usize, total: usize) {
        let find = |line: Line| above + line.offset;
        scroll.fit(total, 10, find);
        let offset = scroll.top().saturating_sub(above);
        let place = Place::END;
        scroll.remember(Some(Line { place, offset }));
    }

    fn scroll() -> Scroll {
        let mut scroll = Scroll::default();
        draw(&mut scroll, 0, 100);
        scroll
    }

    #[test]
    fn it_follows_the_end_until_scrolled() {
        let mut scroll = scroll();
        assert_eq!(scroll.top(), 90);
        draw(&mut scroll, 0, 110);
        assert_eq!(scroll.top(), 100);
        scroll.apply(Motion::Up, Some(5));
        draw(&mut scroll, 0, 120);
        assert_eq!(scroll.top(), 95);
        draw(&mut scroll, 0, 107);
        assert_eq!(scroll.top(), 95);
    }

    #[test]
    fn older_text_above_does_not_move_the_view() {
        let mut scroll = scroll();
        scroll.apply(Motion::First, None);
        draw(&mut scroll, 0, 100);
        draw(&mut scroll, 50, 150);
        assert_eq!(scroll.top(), 50);
        scroll.apply(Motion::Up, Some(3));
        draw(&mut scroll, 60, 160);
        assert_eq!(scroll.top(), 57);
    }

    #[test]
    fn what_opens_at_the_end_grows_downwards_when_held() {
        let mut scroll = scroll();
        scroll.hold();
        draw(&mut scroll, 0, 130);
        assert_eq!(scroll.top(), 90);
        scroll.hold();
        draw(&mut scroll, 0, 100);
        assert!(scroll.is_at_end());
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
