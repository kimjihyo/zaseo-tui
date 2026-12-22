use std::collections::HashMap;

/// Which line a lane draws: the branches the user is on, or one of a palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphColor {
    Local,
    Remote,
    Palette(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphCell {
    pub glyph: char,
    pub color: GraphColor,
}

const PALETTE_SIZE: usize = 5;

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// One commit's part of the graph, two cells to a lane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphRow {
    pub cells: Vec<GraphCell>,
    /// The lanes leaving this row downward, for rows shown under the commit.
    pub cells_below: Vec<GraphCell>,
}

#[derive(Debug, Clone)]
struct Lane {
    awaiting: String,
    color: GraphColor,
}

#[derive(Debug, Default)]
pub(crate) struct GraphBuilder {
    lanes: Vec<Option<Lane>>,
    next_palette: usize,
    head: Option<String>,
    ref_colors: HashMap<String, GraphColor>,
}

impl GraphBuilder {
    pub(crate) fn new(head: Option<String>, ref_colors: HashMap<String, GraphColor>) -> Self {
        Self {
            head,
            ref_colors,
            ..Self::default()
        }
    }

    pub(crate) fn next_row(&mut self, sha: &str, parents: &[String]) -> GraphRow {
        let above = self.lanes.clone();
        let awaits = |lane: &Option<Lane>| lane.as_ref().is_some_and(|lane| lane.awaiting == sha);
        let continued = above.iter().position(awaits);
        let node = continued.unwrap_or_else(|| self.free_slot());
        let own_color = self.ref_colors.get(sha).copied();

        let mut canvas = Canvas::default();
        for (index, lane) in above.iter().enumerate() {
            let Some(lane) = lane else { continue };
            if lane.awaiting != sha {
                canvas.connect(column(index), UP | DOWN, lane.color);
            } else if index != node {
                canvas.connect(column(index), UP, lane.color);
                canvas.horizontal(index, node, lane.color);
                self.put(index, None);
            }
        }

        let incoming = above.get(node).cloned().flatten().map(|lane| lane.color);
        let node_color = own_color
            .or(incoming)
            .unwrap_or_else(|| self.take_palette_color());
        self.put(
            node,
            parents.first().map(|parent| Lane {
                awaiting: parent.clone(),
                color: node_color,
            }),
        );
        for parent in parents.iter().skip(1) {
            let slot = self.free_slot();
            let known = self.ref_colors.get(parent).copied();
            let color = known.unwrap_or_else(|| self.take_palette_color());
            canvas.connect(column(slot), DOWN, color);
            canvas.horizontal(node, slot, color);
            self.put(
                slot,
                Some(Lane {
                    awaiting: parent.clone(),
                    color,
                }),
            );
        }
        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }

        let glyph = if self.head.as_deref() == Some(sha) {
            '◉'
        } else if parents.len() > 1 {
            '◎'
        } else {
            '●'
        };
        let lane_count = above.len().max(self.lanes.len()).max(node + 1);
        GraphRow {
            cells: canvas.finish(
                lane_count,
                node,
                GraphCell {
                    glyph,
                    color: node_color,
                },
            ),
            cells_below: self.passing_lanes(),
        }
    }

    fn passing_lanes(&self) -> Vec<GraphCell> {
        self.lanes
            .iter()
            .flat_map(|lane| {
                let (glyph, color) = lane
                    .as_ref()
                    .map_or((' ', GraphColor::Local), |lane| ('│', lane.color));
                [glyph, ' '].map(|glyph| GraphCell { glyph, color })
            })
            .collect()
    }

    /// Lanes never move once placed, so a line is easy to follow; a lane that
    /// ends leaves its column to the next one that starts.
    fn free_slot(&self) -> usize {
        self.lanes
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.lanes.len())
    }

    fn put(&mut self, slot: usize, lane: Option<Lane>) {
        if self.lanes.len() <= slot {
            self.lanes.resize(slot + 1, None);
        }
        if let Some(place) = self.lanes.get_mut(slot) {
            *place = lane;
        }
    }

    fn take_palette_color(&mut self) -> GraphColor {
        let color = GraphColor::Palette(self.next_palette);
        self.next_palette = (self.next_palette + 1) % PALETTE_SIZE;
        color
    }
}

/// Lines drawn through a row, kept as the directions each cell connects to so
/// lines that cross or meet get the right box-drawing character.
#[derive(Default)]
struct Canvas {
    cells: HashMap<usize, (u8, GraphColor)>,
}

impl Canvas {
    fn horizontal(&mut self, from: usize, to: usize, color: GraphColor) {
        let (left, right) = (column(from.min(to)), column(from.max(to)));
        self.connect(left, RIGHT, color);
        self.connect(right, LEFT, color);
        for cell in left + 1..right {
            self.connect(cell, LEFT | RIGHT, color);
        }
    }

    fn connect(&mut self, cell: usize, directions: u8, color: GraphColor) {
        self.cells.entry(cell).or_insert((0, color)).0 |= directions;
    }

    fn finish(&self, lane_count: usize, node: usize, node_cell: GraphCell) -> Vec<GraphCell> {
        (0..lane_count * 2)
            .map(|cell| {
                if cell == column(node) {
                    return node_cell;
                }
                let (directions, color) = self
                    .cells
                    .get(&cell)
                    .copied()
                    .unwrap_or((0, GraphColor::Local));
                GraphCell {
                    glyph: line_glyph(directions),
                    color,
                }
            })
            .collect()
    }
}

fn column(lane: usize) -> usize {
    lane * 2
}

fn line_glyph(directions: u8) -> char {
    const UP_DOWN: u8 = UP | DOWN;
    const LEFT_RIGHT: u8 = LEFT | RIGHT;
    match (directions & UP_DOWN, directions & LEFT_RIGHT) {
        (0, 0) => ' ',
        (0, _) => '─',
        (_, 0) => '│',
        (UP, LEFT) => '╯',
        (UP, RIGHT) => '╰',
        (DOWN, LEFT) => '╮',
        (DOWN, RIGHT) => '╭',
        (UP, _) => '┴',
        (DOWN, _) => '┬',
        (_, LEFT) => '┤',
        (_, RIGHT) => '├',
        _ => '┼',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(head: &str, commits: &[(&str, &[&str])]) -> Vec<String> {
        let mut builder = GraphBuilder::new(Some(head.to_string()), HashMap::new());
        commits
            .iter()
            .map(|(sha, parents)| {
                let parents: Vec<String> = parents.iter().map(ToString::to_string).collect();
                let row = builder.next_row(sha, &parents);
                let line: String = row.cells.iter().map(|cell| cell.glyph).collect();
                line.trim_end().to_string()
            })
            .collect()
    }

    #[test]
    fn a_straight_history_is_one_lane() {
        assert_eq!(
            draw("c", &[("c", &["b"]), ("b", &["a"]), ("a", &[])]),
            ["◉", "●", "●"]
        );
    }

    #[test]
    fn a_merged_branch_leaves_and_rejoins() {
        assert_eq!(
            draw(
                "m",
                &[("m", &["a", "t"]), ("t", &["b"]), ("a", &["b"]), ("b", &[]),]
            ),
            ["◉─╮", "│ ●", "● │", "●─╯"]
        );
    }

    #[test]
    fn a_lane_that_ends_leaves_the_others_where_they_are() {
        assert_eq!(
            draw(
                "x",
                &[
                    ("x", &["root"]),
                    ("y", &["b"]),
                    ("root", &[]),
                    ("z", &["b"]),
                    ("b", &[]),
                ]
            ),
            ["◉", "│ ●", "● │", "● │", "●─╯"]
        );
    }

    #[test]
    fn a_line_crossing_a_lane_shows_both() {
        assert_eq!(
            draw(
                "a",
                &[
                    ("a", &["z"]),
                    ("b", &["y"]),
                    ("c", &["z"]),
                    ("z", &["y"]),
                    ("y", &[]),
                ]
            ),
            ["◉", "│ ●", "│ │ ●", "●─┼─╯", "●─╯"]
        );
    }

    #[test]
    fn branches_keep_their_color_down_their_first_parents() {
        let colors = HashMap::from([
            ("l".to_string(), GraphColor::Local),
            ("r".to_string(), GraphColor::Remote),
        ]);
        let mut builder = GraphBuilder::new(Some("l".into()), colors);
        let local = builder.next_row("l", &["r".into()]);
        let remote = builder.next_row("r", &["a".into()]);
        assert_eq!(local.cells[0].color, GraphColor::Local);
        assert_eq!(remote.cells[0].color, GraphColor::Remote);
        assert_eq!(remote.cells_below[0].glyph, '│');
    }
}
