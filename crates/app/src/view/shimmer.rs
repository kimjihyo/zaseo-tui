//! A light that runs over the text of what is working.

use ratatui::style::{Color, Style};
use ratatui::text::Span;
use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use super::theme;

/// Steps the light takes from one end to the other, however wide that is.
const STEPS: usize = 20;
/// How far the light reaches to each side.
const REACH: usize = 6;

/// Where the light is in a stretch of this many columns.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shimmer {
    step: usize,
    width: usize,
}

impl Shimmer {
    pub(super) fn new(step: usize, width: usize) -> Self {
        Self { step, width }
    }

    /// The text starts at a column of the stretch.
    pub(super) fn light(self, text: &str, column: usize, style: Style) -> Vec<Span<'static>> {
        let base = style.fg.unwrap_or(theme::TEXT);
        let mut column = column;
        text.graphemes(true)
            .map(|grapheme| {
                let color = self.color(base, column);
                column += grapheme.width();
                Span::styled(grapheme.to_string(), style.fg(color))
            })
            .collect()
    }

    fn color(self, base: Color, column: usize) -> Color {
        // It starts and ends out of sight. Hundredths of a column keep it
        // from jumping.
        let path = (self.width + 2 * REACH) * 100;
        let center = self.step % STEPS * path / STEPS;
        let distance = center.abs_diff((column + REACH) * 100);
        theme::blend(
            base,
            theme::SHIMMER,
            100_usize.saturating_sub(distance / REACH),
        )
    }
}

/// Lights a text that stands alone.
pub(super) fn shimmer(text: &str, step: usize, style: Style) -> Vec<Span<'static>> {
    Shimmer::new(step, text.width()).light(text, 0, style)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightest(step: usize) -> Option<usize> {
        let style = Style::new().fg(theme::MUTED);
        let spans = shimmer("a long enough text", step, style);
        let lit = |span: &Span| match span.style.fg {
            Some(Color::Rgb(red, ..)) => red,
            _ => 0,
        };
        let peak = spans.iter().map(lit).max()?;
        let is_lit = Some(Color::Rgb(peak, peak, peak)) != style.fg;
        spans
            .iter()
            .position(|span| lit(span) == peak)
            .filter(|_| is_lit)
    }

    #[test]
    fn the_light_runs_from_left_to_right_and_starts_over() {
        assert_eq!(brightest(0), None);
        let path: Vec<usize> = (0..STEPS).filter_map(brightest).collect();
        assert!(path.len() > STEPS / 2, "{path:?}");
        assert!(path.is_sorted(), "{path:?}");
        assert_eq!(brightest(STEPS + 8), brightest(8));
    }

    #[test]
    fn the_text_stays_the_same() {
        let spans = shimmer("탈퇴 사유…", 9, Style::new().fg(theme::INFO));
        let text: String = spans.iter().map(|span| span.content.as_ref()).collect();
        assert_eq!(text, "탈퇴 사유…");
    }
}
