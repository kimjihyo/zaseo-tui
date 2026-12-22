use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr as _;

use super::text::{TextLine, cut, printable, span, wrap_text};
use super::theme;

const PICTURE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// The spans that name a picture, after the ones of the list or quote it is in.
pub(super) const PICTURE_LABEL_SPANS: usize = 2;

/// Lines, some of which are the place of a picture.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Rendered {
    pub lines: Vec<TextLine>,
    pub pictures: Vec<PictureLine>,
}

/// The line that names a picture until the picture takes its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PictureLine {
    pub line: usize,
    /// Relative to the directory the chat is about, unless it is absolute.
    pub path: PathBuf,
}

impl From<Vec<TextLine>> for Rendered {
    fn from(lines: Vec<TextLine>) -> Self {
        Self {
            lines,
            pictures: Vec::new(),
        }
    }
}

/// Renders Markdown to lines of at most this width.
pub(super) fn render(source: &str, width: usize) -> Rendered {
    let mut renderer = Renderer::new(width.max(10));
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(source, options) {
        renderer.take(event);
    }
    renderer.finish()
}

struct Renderer {
    width: usize,
    lines: Vec<TextLine>,
    /// The paragraph being read.
    inline: Vec<Span<'static>>,
    styles: Vec<Style>,
    /// What each open quote and list item puts before its lines.
    prefixes: Vec<Prefix>,
    /// The next number of each open list, if it is numbered.
    lists: Vec<Option<u64>>,
    code: Option<String>,
    table: Option<Table>,
    links: Vec<String>,
    /// The picture being read, and its description so far.
    picture: Option<(PathBuf, String)>,
    pictures: Vec<PictureLine>,
}

struct Prefix {
    first: Option<Span<'static>>,
    rest: Span<'static>,
    is_quote: bool,
}

#[derive(Default)]
struct Table {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<Vec<Span<'static>>>>,
}

impl Renderer {
    fn new(width: usize) -> Self {
        Self {
            width,
            lines: Vec::new(),
            inline: Vec::new(),
            styles: vec![Style::new().fg(theme::TEXT)],
            prefixes: Vec::new(),
            lists: Vec::new(),
            code: None,
            table: None,
            links: Vec::new(),
            picture: None,
            pictures: Vec::new(),
        }
    }

    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn push_style(&mut self, change: impl Fn(Style) -> Style) {
        self.styles.push(change(self.style()));
    }

    fn finish(mut self) -> Rendered {
        self.flush();
        while self.lines.last().is_some_and(|text| text.line.width() == 0) {
            self.lines.pop();
        }
        Rendered {
            lines: self.lines,
            pictures: self.pictures,
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::Text(text) => match &mut self.code {
                Some(code) => code.push_str(&text),
                None => self.write(&text, self.style()),
            },
            Event::Code(text) => self.write(&text, self.style().fg(theme::CODE)),
            Event::SoftBreak => self.write(" ", self.style()),
            Event::HardBreak => self.flush(),
            Event::Rule => {
                self.flush();
                let rule = Line::from(span("─".repeat(self.width), theme::BORDER));
                self.lines.push(rule.into());
                self.leave_gap();
            }
            Event::TaskListMarker(is_done) => {
                self.write(if is_done { "☑ " } else { "☐ " }, self.style());
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                self.write(&text, self.style().fg(theme::MUTED));
            }
            _ => {}
        }
    }

    fn write(&mut self, text: &str, style: Style) {
        if let Some((_, description)) = &mut self.picture {
            description.push_str(text);
            return;
        }
        // What follows a picture starts on a line of its own.
        let text = if self.inline.is_empty() {
            text.trim_start()
        } else {
            text
        };
        self.inline.push(Span::styled(printable(text), style));
    }

    fn open(&mut self, tag: Tag) {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush();
                let color = if level <= HeadingLevel::H2 {
                    theme::HEADING
                } else {
                    theme::TEXT
                };
                self.push_style(|style| style.fg(color).add_modifier(Modifier::BOLD));
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.prefixes.push(Prefix {
                    first: None,
                    rest: span("▎ ", theme::DISABLED),
                    is_quote: true,
                });
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.code = Some(String::new());
                if let CodeBlockKind::Fenced(language) = kind
                    && !language.is_empty()
                {
                    self.push_line(vec![span(language.to_string(), theme::DISABLED)]);
                }
            }
            Tag::List(start) => {
                self.flush();
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number += 1;
                        marker
                    }
                    _ => "• ".to_string(),
                };
                self.prefixes.push(Prefix {
                    rest: Span::raw(" ".repeat(marker.width())),
                    first: Some(span(marker, theme::ACCENT)),
                    is_quote: false,
                });
            }
            Tag::Emphasis => self.push_style(|style| style.add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.push_style(|style| style.add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => {
                self.push_style(|style| style.add_modifier(Modifier::CROSSED_OUT));
            }
            Tag::Image { dest_url, .. }
                if self.table.is_none() && local_picture(&dest_url).is_some() =>
            {
                self.flush();
                self.picture = local_picture(&dest_url).map(|path| (path, String::new()));
            }
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                self.links.push(dest_url.to_string());
                self.push_style(|style| style.fg(theme::ACCENT).add_modifier(Modifier::UNDERLINED));
            }
            Tag::Table(alignments) => {
                self.flush();
                self.table = Some(Table {
                    alignments,
                    rows: Vec::new(),
                });
            }
            Tag::TableHead => {
                self.push_style(|style| style.add_modifier(Modifier::BOLD));
                self.open_table_row();
            }
            Tag::TableRow => self.open_table_row(),
            _ => {}
        }
    }

    fn open_table_row(&mut self) {
        if let Some(table) = &mut self.table {
            table.rows.push(Vec::new());
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                self.flush();
                self.leave_gap();
            }
            TagEnd::Heading(_) => {
                self.flush();
                self.styles.pop();
                self.leave_gap();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.prefixes.pop();
                self.leave_gap();
            }
            TagEnd::CodeBlock => self.close_code(),
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                if self.lists.is_empty() {
                    self.leave_gap();
                }
            }
            TagEnd::Item => {
                self.flush();
                self.prefixes.pop();
            }
            TagEnd::Image if self.picture.is_some() => self.close_picture(),
            TagEnd::Link | TagEnd::Image => self.close_link(),
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::TableHead => {
                self.styles.pop();
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some(row) = self.table.as_mut().and_then(|table| table.rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => self.close_table(),
            _ => {}
        }
    }

    /// Shows where a link goes, unless its text already does.
    fn close_link(&mut self) {
        self.styles.pop();
        let Some(url) = self.links.pop() else { return };
        let is_shown = self
            .inline
            .last()
            .is_some_and(|text| url.ends_with(text.content.as_ref()));
        if !is_shown && url.contains("://") {
            self.write(&format!(" ({url})"), Style::new().fg(theme::MUTED));
        }
    }

    fn close_picture(&mut self) {
        let Some((path, description)) = self.picture.take() else {
            return;
        };
        let description = printable(&description);
        let name = if description.trim().is_empty() {
            "Image"
        } else {
            description.trim()
        };
        let label = vec![span("▣ ", theme::DISABLED), span(name, theme::MUTED)];
        let label = cut(label, self.available());
        self.pictures.push(PictureLine {
            line: self.lines.len(),
            path,
        });
        self.push_line(label);
    }

    fn close_code(&mut self) {
        let code = self.code.take().unwrap_or_default();
        for line in code.trim_end_matches('\n').split('\n') {
            let style = Style::new().fg(theme::CODE).bg(theme::RAISED);
            let text = printable(line);
            let available = self.available().saturating_sub(2).max(1);
            let rows = wrap_code(&text, available);
            for (index, row) in rows.into_iter().enumerate() {
                let padding = available.saturating_sub(row.width());
                let content = format!(" {row}{} ", " ".repeat(padding));
                self.push(TextLine {
                    line: Line::from(Span::styled(content, style)),
                    margin: 1,
                    padding: padding + 1,
                    joint: (index > 0).then_some(""),
                });
            }
        }
        self.leave_gap();
    }

    fn close_table(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let separators = (columns - 1) * 3;
        let widest = self.available().saturating_sub(separators) / columns;
        let widths: Vec<usize> = (0..columns)
            .map(|column| {
                let cells = table.rows.iter().filter_map(|row| row.get(column));
                let natural = cells
                    .map(|cell| cell.iter().map(Span::width).sum())
                    .max()
                    .unwrap_or(0);
                natural.min(widest.max(3))
            })
            .collect();
        for (index, row) in table.rows.into_iter().enumerate() {
            let mut spans = Vec::new();
            let mut cells = row.into_iter();
            for (column, width) in widths.iter().enumerate() {
                if column > 0 {
                    spans.push(span(" │ ", theme::BORDER));
                }
                let cell = cut(cells.next().unwrap_or_default(), *width);
                let used: usize = cell.iter().map(Span::width).sum();
                let padding = Span::raw(" ".repeat(width.saturating_sub(used)));
                if table.alignments.get(column) == Some(&Alignment::Right) {
                    spans.push(padding);
                    spans.extend(cell);
                } else {
                    spans.extend(cell);
                    spans.push(padding);
                }
            }
            self.push_line(spans);
            if index == 0 {
                let rules: Vec<String> = widths.iter().map(|width| "─".repeat(*width)).collect();
                self.push_line(vec![span(rules.join("─┼─"), theme::BORDER)]);
            }
        }
        self.leave_gap();
    }

    fn available(&self) -> usize {
        let used: usize = self.prefixes.iter().map(|prefix| prefix.rest.width()).sum();
        self.width.saturating_sub(used).max(1)
    }

    fn flush(&mut self) {
        if self.inline.is_empty() {
            return;
        }
        let inline = std::mem::take(&mut self.inline);
        for text in wrap_text(&inline, self.available()) {
            self.push(text);
        }
    }

    fn push_line(&mut self, spans: Vec<Span<'static>>) {
        self.push(Line::from(spans).into());
    }

    fn push(&mut self, mut text: TextLine) {
        // A copied list keeps its markers, and code its shape.
        let is_decoration =
            |prefix: &&Prefix| prefix.is_quote || text.joint.is_some() || text.margin > 0;
        let prefixes = self.prefixes.iter().take_while(is_decoration);
        let margin: usize = prefixes.map(|prefix| prefix.rest.width()).sum();
        text.margin += margin;
        let mut line: Vec<Span<'static>> = self
            .prefixes
            .iter_mut()
            .map(|prefix| prefix.first.take().unwrap_or_else(|| prefix.rest.clone()))
            .collect();
        line.append(&mut text.line.spans);
        text.line = Line::from(line);
        self.lines.push(text);
    }

    /// One blank line between blocks, but none inside a list.
    fn leave_gap(&mut self) {
        let is_last_blank = self.lines.last().is_none_or(|text| text.line.width() == 0);
        if !is_last_blank && self.lists.is_empty() {
            self.lines.push(TextLine::default());
        }
    }
}

/// The file a picture is in, if it is one on this computer. Others stay
/// links: showing a message must not fetch anything.
fn local_picture(url: &str) -> Option<PathBuf> {
    let path = match url.strip_prefix("file://") {
        Some(path) => path,
        None if url.contains(':') => return None,
        None => url,
    };
    let path = percent_decode_str(path).decode_utf8().ok()?;
    let path = Path::new(path.as_ref());
    let extension = path.extension()?.to_str()?.to_lowercase();
    PICTURE_EXTENSIONS
        .contains(&extension.as_str())
        .then(|| path.to_path_buf())
}

/// Code keeps its spaces, so it breaks anywhere.
fn wrap_code(text: &str, width: usize) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation as _;
    let mut rows = vec![String::new()];
    let mut column = 0;
    for grapheme in text.graphemes(true) {
        if column + grapheme.width() > width {
            rows.push(String::new());
            column = 0;
        }
        column += grapheme.width();
        if let Some(row) = rows.last_mut() {
            row.push_str(grapheme);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(source: &str, width: usize) -> String {
        let lines: Vec<String> = render(source, width)
            .lines
            .iter()
            .map(|text| text.line.to_string().trim_end().to_string())
            .collect();
        lines.join("\n")
    }

    #[test]
    fn blocks_are_separated_by_one_line() {
        assert_eq!(
            text("# Title\n\none\ntwo\n\n---\n\nend", 20),
            "Title\n\none two\n\n────────────────────\n\nend"
        );
    }

    #[test]
    fn lists_nest_and_hang() {
        assert_eq!(
            text("1. first item here\n2. second\n   - inner\n\nafter", 14),
            "1. first item\n   here\n2. second\n   • inner\n\nafter"
        );
    }

    #[test]
    fn code_keeps_its_shape_and_never_overflows() {
        assert_eq!(
            text("```rust\nfn main() {\n    x\n}\n```", 20),
            "rust\n fn main() {\n     x\n }"
        );
        let lines = render("```\n한글한글한글한글\n```", 10);
        assert!(lines.lines.iter().all(|text| text.line.width() <= 10));
    }

    #[test]
    fn tables_line_up() {
        assert_eq!(
            text("| a | b |\n|---|--:|\n| 한글 | 1 |\n| x | 22 |", 40),
            "a    │  b\n─────┼───\n한글 │  1\nx    │ 22"
        );
    }

    #[test]
    fn links_show_where_they_go_once() {
        assert_eq!(text("[docs](https://x.y/z)", 40), "docs (https://x.y/z)");
        assert_eq!(text("<https://x.y/z>", 40), "https://x.y/z");
    }

    #[test]
    fn a_picture_gets_a_line_of_its_own() {
        let source = "See ![the *new* page](file:///tmp/a%20b.png) here\n\n- ![](shots/c.JPG)";
        let rendered = render(source, 40);
        assert_eq!(text(source, 40), "See\n▣ the new page\nhere\n\n• ▣ Image");
        let found: Vec<(usize, &str)> = rendered
            .pictures
            .iter()
            .map(|picture| (picture.line, picture.path.to_str().unwrap()))
            .collect();
        assert_eq!(found, [(1, "/tmp/a b.png"), (4, "shots/c.JPG")]);
    }

    #[test]
    fn a_picture_from_elsewhere_stays_a_link() {
        for source in [
            "![x](https://x.y/a.png)",
            "![x](notes.txt)",
            "![x](data:image/png;base64,AA)",
        ] {
            assert_eq!(render(source, 40).pictures, [], "{source}");
        }
    }

    #[test]
    fn unfinished_markdown_still_renders() {
        assert_eq!(text("before\n\n```js\nlet a", 20), "before\n\njs\n let a");
    }
}
