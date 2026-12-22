use std::ops::Range;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use super::theme;
use crate::state::text_area::Wrapped;

pub(super) fn span(text: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(text.into(), Style::new().fg(color))
}

pub(super) fn bold(text: impl Into<String>, color: Color) -> Span<'static> {
    Span::styled(
        text.into(),
        Style::new().fg(color).add_modifier(Modifier::BOLD),
    )
}

pub(super) fn count(amount: usize, noun: &str) -> String {
    let plural = if amount == 1 { "" } else { "s" };
    format!("{amount} {noun}{plural}")
}

/// Cuts text to a width, marking that something is missing.
pub(super) fn truncate(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut shown = String::new();
    let mut used = 1;
    for grapheme in text.graphemes(true) {
        used += grapheme.width();
        if used > width {
            break;
        }
        shown.push_str(grapheme);
    }
    if width > 0 {
        shown.push('…');
    }
    shown
}

/// The rows of a text being edited, with the selection marked.
pub(super) fn input_rows(wrapped: &Wrapped) -> impl Iterator<Item = Line<'static>> {
    let rows = wrapped.rows.iter().zip(&wrapped.selected);
    rows.map(|(row, selected)| {
        let part = |range: Range<usize>| row.get(range).unwrap_or_default().to_string();
        let marked = Style::new().fg(theme::TEXT).bg(theme::TEXT_SELECTION);
        Line::from(vec![
            span(part(0..selected.start), theme::TEXT),
            Span::styled(part(selected.clone()), marked),
            span(part(selected.end..row.len()), theme::TEXT),
        ])
    })
}

/// Tabs and control characters would upset the terminal.
pub(super) fn printable(text: &str) -> String {
    text.replace('\t', "    ")
        .chars()
        .filter(|character| !character.is_control())
        .collect()
}

/// Puts `right` at the end of the line, cutting `left` if they don't fit.
pub(super) fn spread(
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: usize,
) -> Line<'static> {
    let right_width: usize = right.iter().map(Span::width).sum();
    let gap = usize::from(right_width > 0);
    let available = width.saturating_sub(right_width + gap);
    let mut spans = cut(left, available);
    let used: usize = spans.iter().map(Span::width).sum();
    let padding = width.saturating_sub(used + right_width);
    if right_width > 0 {
        spans.push(Span::raw(" ".repeat(padding)));
        spans.extend(right);
    }
    Line::from(spans)
}

/// Cuts a run of spans to a width.
pub(super) fn cut(spans: Vec<Span<'static>>, width: usize) -> Vec<Span<'static>> {
    let mut left = width;
    let total: usize = spans.iter().map(Span::width).sum();
    if total <= width {
        return spans;
    }
    let mut kept = Vec::new();
    for span in spans {
        if left == 0 {
            break;
        }
        let span_width = span.width();
        if span_width < left {
            left -= span_width;
            kept.push(span);
        } else {
            // Something follows or this one is too long, so it ends here.
            let mut text = truncate(&span.content, left);
            if !text.ends_with('…') {
                text = truncate(&format!("{} ", span.content), left);
            }
            kept.push(Span::styled(text, span.style));
            left = 0;
        }
    }
    kept
}

/// A line of a chat, and what to make of it when it is copied.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TextLine {
    pub line: Line<'static>,
    /// Columns at the start that only decorate it.
    pub margin: usize,
    /// Columns at the end that only fill it up.
    pub padding: usize,
    /// What was between it and the line before, if they are apart only for
    /// lack of room.
    pub joint: Option<&'static str>,
}

impl From<Line<'static>> for TextLine {
    fn from(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }
}

impl TextLine {
    /// Those of the columns that hold its text.
    pub(super) fn within(&self, columns: &Range<usize>) -> Range<usize> {
        let end = self.line.width().saturating_sub(self.padding);
        columns.start.max(self.margin)..columns.end.min(end)
    }
}

/// Splits a line into what is before, inside and after some columns. A wide
/// character that is partly inside counts as inside.
fn split(line: &Line<'static>, columns: &Range<usize>) -> [Vec<Span<'static>>; 3] {
    let (mut before, mut inside, mut after) = (Vec::new(), Vec::new(), Vec::new());
    let mut column = 0;
    for span in &line.spans {
        for grapheme in span.content.graphemes(true) {
            let end = column + grapheme.width();
            let part: &mut Vec<Span<'static>> = if end <= columns.start {
                &mut before
            } else if column < columns.end {
                &mut inside
            } else {
                &mut after
            };
            match part.last_mut() {
                Some(last) if last.style == span.style => last.content.to_mut().push_str(grapheme),
                _ => part.push(Span::styled(grapheme.to_string(), span.style)),
            }
            column = end;
        }
    }
    [before, inside, after]
}

/// Marks some columns of a line as selected.
pub(super) fn mark(line: &Line<'static>, columns: &Range<usize>) -> Line<'static> {
    let [mut spans, inside, after] = split(line, columns);
    let marked = inside.into_iter().map(|mut span| {
        span.style = span.style.bg(theme::TEXT_SELECTION);
        span
    });
    spans.extend(marked);
    spans.extend(after);
    Line::from(spans)
}

/// The text in some columns of a line.
pub(super) fn text_in(line: &Line<'static>, columns: &Range<usize>) -> String {
    let [_, inside, _] = split(line, columns);
    Line::from(inside).to_string()
}

pub(super) fn wrap(spans: &[Span<'static>], width: usize) -> Vec<Line<'static>> {
    let lines = wrap_text(spans, width).into_iter();
    lines.map(|text| text.line).collect()
}

/// Wraps styled text at words, breaking those longer than a line.
pub(super) fn wrap_text(spans: &[Span<'static>], width: usize) -> Vec<TextLine> {
    let width = width.max(1);
    let mut joints = vec![None];
    let mut joint = "";
    let mut lines = vec![Vec::<Span<'static>>::new()];
    let mut column = 0;
    let mut push = |text: &str, style: Style, starts_line: bool, joint: &'static str| {
        if starts_line {
            lines.push(Vec::new());
            joints.push(Some(joint));
        }
        let Some(line) = lines.last_mut() else { return };
        match line.last_mut() {
            Some(last) if last.style == style => last.content.to_mut().push_str(text),
            _ => line.push(Span::styled(text.to_string(), style)),
        }
    };
    for word in words(spans) {
        let word_width: usize = word.iter().map(|(text, _)| text.width()).sum();
        let is_space = word.iter().all(|(text, _)| text.trim().is_empty());
        if column > 0 && column + word_width > width {
            if is_space {
                joint = " ";
                continue;
            }
            push("", Style::new(), true, joint);
            joint = "";
            column = 0;
        }
        if column == 0 && is_space && word_width > width {
            continue;
        }
        for (text, style) in word {
            for grapheme in text.graphemes(true) {
                let grapheme_width = grapheme.width();
                let is_full = column + grapheme_width > width;
                push(grapheme, style, is_full, "");
                column = if is_full { 0 } else { column } + grapheme_width;
            }
        }
    }
    lines
        .into_iter()
        .zip(joints)
        .map(|(line, joint)| {
            let spans = line.into_iter().filter(|span| !span.content.is_empty());
            TextLine {
                line: Line::from(spans.collect::<Vec<_>>()),
                joint,
                ..TextLine::default()
            }
        })
        .collect()
}

/// Splits at spaces, keeping together words whose parts differ in style.
fn words(spans: &[Span<'static>]) -> Vec<Vec<(String, Style)>> {
    let mut words: Vec<Vec<(String, Style)>> = Vec::new();
    let mut previous: Option<bool> = None;
    for span in spans {
        for piece in span.content.split_word_bounds() {
            let is_space = piece.trim().is_empty();
            // CJK text breaks between any two characters, so its pieces are
            // words of their own.
            let is_wide = piece.width() > piece.chars().count();
            let continues = previous == Some(false) && !is_space && !is_wide;
            match words.last_mut() {
                Some(word) if continues => word.push((piece.to_string(), span.style)),
                _ => words.push(vec![(piece.to_string(), span.style)]),
            }
            previous = Some(is_space || is_wide);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(text: &str, width: usize) -> Vec<String> {
        wrap(&[Span::raw(text.to_string())], width)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn text_wraps_at_words_and_breaks_long_ones() {
        assert_eq!(wrapped("one two three", 8), ["one two ", "three"]);
        assert_eq!(wrapped("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrapped("src/a.rs:3 ok", 11), ["src/a.rs:3 ", "ok"]);
        assert_eq!(wrapped("", 4), [""]);
    }

    #[test]
    fn wrapped_text_can_be_put_together_again() {
        for text in ["one two three", "abcdefghij kl", "한글 입니다 abc", "a b"] {
            for width in 1..12 {
                let lines = wrap_text(&[Span::raw(text.to_string())], width);
                let whole: String = lines
                    .iter()
                    .flat_map(|it| [it.joint.unwrap_or("").to_string(), it.line.to_string()])
                    .collect();
                assert_eq!(whole, text, "{width}");
            }
        }
    }

    #[test]
    fn columns_are_marked_and_read_with_the_wide_text_they_touch() {
        let line = Line::from(vec![span("a한", theme::TEXT), span("글b", theme::MUTED)]);
        assert_eq!(text_in(&line, &(2..4)), "한글");
        assert_eq!(text_in(&line, &(0..usize::MAX)), "a한글b");
        let marked = mark(&line, &(2..4));
        assert_eq!(marked.to_string(), line.to_string());
        let selected: Vec<bool> = marked
            .spans
            .iter()
            .map(|span| span.style.bg == Some(theme::TEXT_SELECTION))
            .collect();
        assert_eq!(selected, [false, true, true, false]);
    }

    #[test]
    fn wide_text_fits_its_columns() {
        assert_eq!(wrapped("한글입니다", 4), ["한글", "입니", "다"]);
        for line in wrapped("가나다 abc 라마바사 def", 7) {
            assert!(line.width() <= 7, "{line}");
        }
    }

    #[test]
    fn truncating_marks_what_is_missing() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("한글입니다", 5), "한글…");
        assert_eq!(truncate("abc", 3), "abc");
    }

    #[test]
    fn the_right_side_stays_when_the_left_is_cut() {
        let line = spread(
            vec![Span::raw("a long name".to_string())],
            vec![Span::raw("+1".to_string())],
            9,
        );
        assert_eq!(line.to_string(), "a lon… +1");
    }

    #[test]
    fn tabs_and_escapes_do_not_reach_the_terminal() {
        assert_eq!(printable("\ta\x1b[31m"), "    a[31m");
    }
}
