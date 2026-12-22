//! Pictures in chats. The terminal keeps the pictures themselves; this knows
//! which ones it has and how large they are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Pictures the terminal keeps at once. One that shows again after it was let
/// go is loaded again.
const MAX_LOADED: usize = 40;
const MAX_ROWS: u32 = 24;

/// A size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

/// A size in cells of the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub columns: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// What the terminal calls it.
    pub id: u32,
    pub size: PixelSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loading {
    Asked,
    Loaded {
        picture: Picture,
        placed: Option<Grid>,
        /// Which draw showed it last.
        seen: u64,
    },
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub id: u32,
    pub grid: Grid,
}

#[derive(Debug, Clone, Default)]
pub struct Pictures {
    /// The size of a cell. `None` if the terminal can't show pictures.
    pub cell: Option<PixelSize>,
    known: HashMap<PathBuf, Loading>,
    wanted: Vec<PathBuf>,
    placements: Vec<Placement>,
    last_id: u32,
    draw: u64,
}

impl Pictures {
    /// A picture that is ready, and the cells it takes at most this wide.
    pub fn get(&self, path: &Path, max_columns: usize) -> Option<(Picture, Grid)> {
        match self.known.get(path)? {
            Loading::Loaded { picture, .. } => {
                Some((*picture, fit(picture.size, self.cell?, max_columns)))
            }
            Loading::Asked | Loading::Failed => None,
        }
    }

    pub fn is_missing(&self, path: &Path) -> bool {
        self.known.get(path) == Some(&Loading::Failed)
    }

    /// Notes that a picture, or the place for it, shows.
    pub fn see(&mut self, path: &Path, grid: Option<Grid>) {
        if self.cell.is_none() {
            return;
        }
        match (self.known.get_mut(path), grid) {
            (None, _) => {
                self.known.insert(path.to_path_buf(), Loading::Asked);
                self.wanted.push(path.to_path_buf());
            }
            (
                Some(Loading::Loaded {
                    picture,
                    placed,
                    seen,
                }),
                Some(grid),
            ) => {
                *seen = self.draw;
                if placed.replace(grid) != Some(grid) {
                    let id = picture.id;
                    self.placements.push(Placement { id, grid });
                }
            }
            _ => {}
        }
    }

    /// What the terminal has to know before the text that shows pictures.
    pub fn take_placements(&mut self) -> Vec<Placement> {
        std::mem::take(&mut self.placements)
    }

    /// Which pictures the draw that ends here found missing.
    pub(super) fn end_draw(&mut self) -> Vec<PathBuf> {
        self.draw += 1;
        std::mem::take(&mut self.wanted)
    }

    /// Takes a loaded picture and gives it the name the terminal is to use.
    pub(super) fn load(&mut self, path: PathBuf, size: PixelSize) -> u32 {
        self.last_id += 1;
        let id = self.last_id;
        let loaded = Loading::Loaded {
            picture: Picture { id, size },
            placed: None,
            seen: self.draw,
        };
        self.known.insert(path, loaded);
        id
    }

    pub(super) fn fail(&mut self, path: PathBuf) {
        self.known.insert(path, Loading::Failed);
    }

    /// Lets go of the picture that hasn't shown for longest, if there are too
    /// many.
    pub(super) fn drop_oldest(&mut self) -> Option<u32> {
        let loaded = self.known.iter().filter_map(|(path, state)| match state {
            Loading::Loaded { picture, seen, .. } => Some((*seen, picture.id, path)),
            Loading::Asked | Loading::Failed => None,
        });
        if loaded.clone().count() <= MAX_LOADED {
            return None;
        }
        let (_, id, path) = loaded.min()?;
        let path = path.clone();
        self.known.remove(&path);
        Some(id)
    }
}

/// The cells a picture covers without growing or changing its shape.
fn fit(size: PixelSize, cell: PixelSize, max_columns: usize) -> Grid {
    let (width, height) = (size.width.max(1), size.height.max(1));
    let (cell_width, cell_height) = (cell.width.max(1), cell.height.max(1));
    let max_columns = u32::try_from(max_columns).unwrap_or(u32::MAX).max(1);
    let max_width = width.min(max_columns.saturating_mul(cell_width));
    let max_height = height.min(MAX_ROWS * cell_height);
    // The same scale for both sides, whichever limit is nearer.
    let by_width = u64::from(max_width) * u64::from(height);
    let by_height = u64::from(max_height) * u64::from(width);
    let (fitted_width, fitted_height) = if by_width <= by_height {
        (u64::from(max_width), by_width / u64::from(width))
    } else {
        (by_height / u64::from(height), u64::from(max_height))
    };
    let cells = |pixels: u64, cell: u32| {
        u16::try_from(pixels.div_ceil(u64::from(cell)).max(1)).unwrap_or(u16::MAX)
    };
    Grid {
        columns: cells(fitted_width, cell_width),
        rows: cells(fitted_height, cell_height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: PixelSize = PixelSize {
        width: 10,
        height: 20,
    };

    fn grid(width: u32, height: u32, max_columns: usize) -> (u16, u16) {
        let grid = fit(PixelSize { width, height }, CELL, max_columns);
        (grid.columns, grid.rows)
    }

    #[test]
    fn a_picture_shrinks_to_fit_but_never_grows() {
        assert_eq!(grid(200, 100, 80), (20, 5));
        assert_eq!(grid(1600, 400, 80), (80, 10));
        assert_eq!(grid(1000, 4800, 80), (10, 24));
        assert_eq!(grid(5, 5, 80), (1, 1));
        assert_eq!(grid(0, 0, 0), (1, 1));
    }

    #[test]
    fn a_picture_is_asked_for_once_and_placed_when_its_size_changes() {
        let mut pictures = Pictures {
            cell: Some(CELL),
            ..Pictures::default()
        };
        let path = Path::new("/a.png");
        pictures.see(path, None);
        pictures.see(path, None);
        assert_eq!(pictures.end_draw(), [path]);
        let size = PixelSize {
            width: 100,
            height: 100,
        };
        let id = pictures.load(path.into(), size);
        let (picture, grid) = pictures.get(path, 80).unwrap();
        assert_eq!(picture.id, id);
        for expected in [vec![Placement { id, grid }], vec![]] {
            pictures.see(path, Some(grid));
            assert_eq!(pictures.take_placements(), expected);
        }
    }

    #[test]
    fn the_picture_not_seen_for_longest_goes_first() {
        let mut pictures = Pictures {
            cell: Some(CELL),
            ..Pictures::default()
        };
        let path = |number: usize| PathBuf::from(format!("/{number}.png"));
        for number in 0..=MAX_LOADED {
            assert_eq!(pictures.drop_oldest(), None);
            pictures.load(path(number), CELL);
            pictures.end_draw();
        }
        let grid = pictures.get(&path(0), 80).unwrap().1;
        pictures.see(&path(0), Some(grid));
        let second = pictures.get(&path(1), 80).unwrap().0.id;
        assert_eq!(pictures.drop_oldest(), Some(second));
        assert_eq!(pictures.get(&path(1), 80), None);
    }

    #[test]
    fn a_terminal_without_pictures_asks_for_none() {
        let mut pictures = Pictures::default();
        pictures.see(Path::new("/a.png"), None);
        assert!(pictures.end_draw().is_empty());
    }
}
