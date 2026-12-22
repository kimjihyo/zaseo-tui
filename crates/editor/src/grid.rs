use std::collections::HashMap;

use compact_str::CompactString;
use rmpv::Value;

use crate::value::{compact, field, flag, size, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    fn from_value(value: Option<&Value>) -> Option<Self> {
        let number = value.and_then(Value::as_i64)?;
        let [_, red, green, blue] = u32::try_from(number).ok()?.to_be_bytes();
        Some(Self(red, green, blue))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Highlight {
    pub foreground: Option<Color>,
    pub background: Option<Color>,
    pub is_reversed: bool,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Empty for the second half of a wide character.
    pub text: CompactString,
    pub highlight: u64,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            text: CompactString::const_new(" "),
            highlight: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Bar,
    Underline,
}

/// One step of Neovim's `ext_linegrid` protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridChange {
    Resize {
        width: usize,
        height: usize,
    },
    Clear,
    Line {
        row: usize,
        column: usize,
        cells: Vec<Cell>,
    },
    Scroll {
        top: usize,
        bottom: usize,
        left: usize,
        right: usize,
        rows: i64,
    },
    Cursor {
        row: usize,
        column: usize,
    },
    CursorShape(CursorShape),
    DefaultColors {
        foreground: Option<Color>,
        background: Option<Color>,
    },
    Highlight(u64, Highlight),
}

impl GridChange {
    /// Reads one `[name, args…]` entry of a `redraw` notification.
    pub(crate) fn parse(entry: &Value, changes: &mut Vec<Self>, shapes: &mut Vec<CursorShape>) {
        let Some((name, calls)) = entry
            .as_array()
            .and_then(|entry| entry.split_first())
            .and_then(|(name, calls)| Some((name.as_str()?, calls)))
        else {
            return;
        };
        for call in calls {
            let args = call.as_array().map(Vec::as_slice).unwrap_or_default();
            if name == "mode_info_set" {
                *shapes = parse_shapes(args.get(1));
            } else {
                changes.extend(Self::parse_call(name, args, shapes));
            }
        }
    }

    fn parse_call(name: &str, args: &[Value], shapes: &[CursorShape]) -> Option<Self> {
        let change = match name {
            "grid_resize" => Self::Resize {
                width: size(args.get(1)),
                height: size(args.get(2)),
            },
            "grid_clear" => Self::Clear,
            "grid_line" => Self::Line {
                row: size(args.get(1)),
                column: size(args.get(2)),
                cells: parse_cells(args.get(3)),
            },
            "grid_scroll" => Self::Scroll {
                top: size(args.get(1)),
                bottom: size(args.get(2)),
                left: size(args.get(3)),
                right: size(args.get(4)),
                rows: args.get(5).and_then(Value::as_i64)?,
            },
            "grid_cursor_goto" => Self::Cursor {
                row: size(args.get(1)),
                column: size(args.get(2)),
            },
            "mode_change" => {
                Self::CursorShape(shapes.get(size(args.get(1))).copied().unwrap_or_default())
            }
            "default_colors_set" => Self::DefaultColors {
                foreground: Color::from_value(args.first()),
                background: Color::from_value(args.get(1)),
            },
            "hl_attr_define" => {
                let id = args.first().and_then(Value::as_u64)?;
                Self::Highlight(id, parse_highlight(args.get(1)?))
            }
            _ => return None,
        };
        Some(change)
    }
}

fn parse_shapes(modes: Option<&Value>) -> Vec<CursorShape> {
    modes
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|mode| match text(field(mode, "cursor_shape")) {
            Some("vertical") => CursorShape::Bar,
            Some("horizontal") => CursorShape::Underline,
            _ => CursorShape::Block,
        })
        .collect()
}

fn parse_highlight(attributes: &Value) -> Highlight {
    Highlight {
        foreground: Color::from_value(field(attributes, "foreground")),
        background: Color::from_value(field(attributes, "background")),
        is_reversed: flag(attributes, "reverse"),
        is_bold: flag(attributes, "bold"),
        is_italic: flag(attributes, "italic"),
        is_underlined: ["underline", "undercurl", "underdouble", "underdotted"]
            .iter()
            .any(|name| flag(attributes, name)),
        is_struck: flag(attributes, "strikethrough"),
    }
}

/// `[text, highlight?, repeat?]`, where a missing highlight means the last one.
fn parse_cells(cells: Option<&Value>) -> Vec<Cell> {
    let mut parsed = Vec::new();
    let mut highlight = 0;
    let cells = cells.and_then(Value::as_array);
    for cell in cells.map(Vec::as_slice).unwrap_or_default() {
        let parts = cell.as_array().map(Vec::as_slice).unwrap_or_default();
        if let Some(id) = parts.get(1).and_then(Value::as_u64) {
            highlight = id;
        }
        let repeat = parts.get(2).map_or(1, |count| size(Some(count)));
        let cell = Cell {
            text: compact(parts.first()),
            highlight,
        };
        parsed.extend(std::iter::repeat_n(cell, repeat));
    }
    parsed
}

#[derive(Debug, Clone, Default)]
pub struct Grid {
    width: usize,
    height: usize,
    cells: Vec<Cell>,
    cursor: (usize, usize),
    cursor_shape: CursorShape,
    foreground: Option<Color>,
    background: Option<Color>,
    highlights: HashMap<u64, Highlight>,
}

impl Grid {
    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Row and column.
    pub fn cursor(&self) -> (usize, usize) {
        self.cursor
    }

    pub fn cursor_shape(&self) -> CursorShape {
        self.cursor_shape
    }

    pub fn row(&self, row: usize) -> &[Cell] {
        let start = row * self.width;
        self.cells
            .get(start..start + self.width)
            .unwrap_or_default()
    }

    /// The highlight with the default colors filled in.
    pub fn highlight(&self, id: u64) -> Highlight {
        let highlight = self.highlights.get(&id).copied().unwrap_or_default();
        Highlight {
            foreground: highlight.foreground.or(self.foreground),
            background: highlight.background.or(self.background),
            ..highlight
        }
    }

    pub fn text(&self) -> String {
        (0..self.height)
            .map(|row| {
                let line: String = self
                    .row(row)
                    .iter()
                    .map(|cell| cell.text.as_str())
                    .collect();
                format!("{}\n", line.trim_end())
            })
            .collect()
    }

    pub fn apply(&mut self, change: GridChange) {
        match change {
            GridChange::Resize { width, height } => self.resize(width, height),
            GridChange::Clear => self.cells.fill(Cell::default()),
            GridChange::Line { row, column, cells } => {
                let start = row * self.width + column;
                let row_end = (row + 1) * self.width;
                let end = (start + cells.len()).min(row_end);
                if let Some(target) = self.cells.get_mut(start..end) {
                    for (place, cell) in target.iter_mut().zip(cells) {
                        *place = cell;
                    }
                }
            }
            GridChange::Scroll {
                top,
                bottom,
                left,
                right,
                rows,
            } => self.scroll(top..bottom, left..right, rows),
            GridChange::Cursor { row, column } => self.cursor = (row, column),
            GridChange::CursorShape(shape) => self.cursor_shape = shape,
            GridChange::DefaultColors {
                foreground,
                background,
            } => {
                self.foreground = foreground;
                self.background = background;
            }
            GridChange::Highlight(id, highlight) => {
                self.highlights.insert(id, highlight);
            }
        }
    }

    fn resize(&mut self, width: usize, height: usize) {
        let mut cells = vec![Cell::default(); width * height];
        for row in 0..height.min(self.height) {
            let kept = self.row(row).iter().take(width).cloned();
            for (place, cell) in cells.iter_mut().skip(row * width).zip(kept) {
                *place = cell;
            }
        }
        self.cells = cells;
        self.width = width;
        self.height = height;
    }

    /// Moves the region's content up by `rows`, or down when negative. Neovim
    /// redraws the rows this uncovers.
    fn scroll(
        &mut self,
        lines: std::ops::Range<usize>,
        columns: std::ops::Range<usize>,
        rows: i64,
    ) {
        let distance = usize::try_from(rows.unsigned_abs()).unwrap_or(usize::MAX);
        let count = lines.len().saturating_sub(distance);
        for step in 0..count {
            let (from, to) = if rows > 0 {
                (lines.start + distance + step, lines.start + step)
            } else {
                let to = lines.end - 1 - step;
                (to - distance, to)
            };
            for column in columns.clone() {
                let (from, to) = (from * self.width + column, to * self.width + column);
                if from.max(to) < self.cells.len() {
                    self.cells.swap(from, to);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<Cell> {
        text.chars()
            .map(|character| Cell {
                text: CompactString::new(character.to_string()),
                highlight: 0,
            })
            .collect()
    }

    fn grid(lines: &[&str]) -> Grid {
        let mut grid = Grid::default();
        grid.apply(GridChange::Resize {
            width: lines[0].len(),
            height: lines.len(),
        });
        for (row, line) in lines.iter().enumerate() {
            grid.apply(GridChange::Line {
                row,
                column: 0,
                cells: cells(line),
            });
        }
        grid
    }

    fn scroll(rows: i64, columns: (usize, usize)) -> GridChange {
        GridChange::Scroll {
            top: 0,
            bottom: 4,
            left: columns.0,
            right: columns.1,
            rows,
        }
    }

    #[test]
    fn scrolling_moves_only_the_region() {
        let mut up = grid(&["aa", "bb", "cc", "dd"]);
        up.apply(scroll(1, (0, 2)));
        assert!(up.text().starts_with("bb\ncc\ndd\n"));
        let mut down = grid(&["aa", "bb", "cc", "dd"]);
        down.apply(scroll(-2, (1, 2)));
        assert_eq!(down.text().lines().nth(2), Some("ca"));
        assert_eq!(down.text().lines().nth(3), Some("db"));
    }

    #[test]
    fn resizing_keeps_what_still_fits() {
        let mut grid = grid(&["abc", "def"]);
        grid.apply(GridChange::Resize {
            width: 2,
            height: 3,
        });
        assert_eq!(grid.text(), "ab\nde\n\n");
    }

    #[test]
    fn a_line_never_spills_into_the_next_row() {
        let mut grid = grid(&["abc", "def"]);
        grid.apply(GridChange::Line {
            row: 0,
            column: 2,
            cells: cells("xyz"),
        });
        assert_eq!(grid.text(), "abx\ndef\n");
    }

    #[test]
    fn cells_repeat_and_inherit_their_highlight() {
        let line = Value::Array(vec![
            Value::Array(vec!["a".into(), 7.into()]),
            Value::Array(vec!["b".into(), Value::Nil, 2.into()]),
        ]);
        let parsed = parse_cells(Some(&line));
        let summary: Vec<_> = parsed
            .iter()
            .map(|cell| (cell.text.as_str(), cell.highlight))
            .collect();
        assert_eq!(summary, [("a", 7), ("b", 7), ("b", 7)]);
    }

    #[test]
    fn a_highlight_falls_back_to_the_default_colors() {
        let mut grid = Grid::default();
        grid.apply(GridChange::DefaultColors {
            foreground: Some(Color(1, 2, 3)),
            background: None,
        });
        grid.apply(GridChange::Highlight(
            3,
            Highlight {
                background: Some(Color(4, 5, 6)),
                ..Highlight::default()
            },
        ));
        let highlight = grid.highlight(3);
        assert_eq!(highlight.foreground, Some(Color(1, 2, 3)));
        assert_eq!(highlight.background, Some(Color(4, 5, 6)));
    }
}
