//! The editor pane: a real Neovim, run as a child process that draws into a
//! grid the app shows.
//!
//! `nvim/` at the root of the repository holds the Neovim side. Its
//! `lua/zaseo/bridge.lua` has one function per [`Command`] and sends the
//! notifications that become [`Event`]s.

mod bundle;
mod grid;
mod outbox;
mod session;
mod value;

pub use bundle::install_config;
pub use grid::{Cell, Color, CursorShape, Grid, GridChange, Highlight};
pub use session::{Options, Session, check_program};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

/// Where to put the cursor, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    /// In bytes.
    pub column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    /// The line this one leads to in the file, from 1.
    pub file_line: u32,
    pub text: String,
}

/// A read-only diff of one file, shown in its own buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffBuffer {
    /// Showing a diff with the same key again updates its buffer.
    pub key: String,
    pub title: String,
    /// Relative to the root.
    pub path: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentMark {
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// A list that Neovim knows and the app picks from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceList {
    /// The symbols of the file shown.
    Symbols,
    /// The symbols of the project that match.
    WorkspaceSymbols { query: String },
    /// What language servers complain about in the open files.
    Problems,
    /// Where the symbol under the cursor is used. It arrives when the user
    /// asks for it in Neovim.
    References,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub detail: String,
    /// Relative to the root if it is inside.
    pub path: String,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Opens a file. A preview takes the place of the last preview.
    Open {
        path: String,
        position: Option<Position>,
        is_preview: bool,
    },
    ShowDiff {
        diff: DiffBuffer,
        is_preview: bool,
    },
    /// Updates the buffer of a diff if it is open, without showing it.
    UpdateDiff(DiffBuffer),
    /// Moves to the window in this direction; answered by [`Event::Moved`].
    Move(Direction),
    /// Asks which lines are selected; answered by [`Event::Selection`].
    AskSelection,
    ShowComments(Vec<CommentMark>),
    /// Picks up files that changed on disk.
    Refresh,
    /// Moves the cursor in the file shown.
    GoTo(Position),
    /// Saves the file shown under this path.
    SaveAs(String),
    /// Answered by [`Event::Places`].
    List(PlaceList),
    /// Runs a function of `nvim/lua/zaseo/commands.lua`, after the keys sent
    /// before it.
    Run(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Redraw(Vec<GridChange>),
    /// The file now shown, relative to the root, and what is open around it.
    ActiveFile {
        path: Option<String>,
        open_count: usize,
    },
    UnsavedCount(usize),
    Saved,
    Moved {
        direction: Direction,
        did_move: bool,
    },
    Selection {
        path: String,
        first_line: u32,
        last_line: u32,
    },
    /// Nothing that belongs to a file is selected.
    NoSelection,
    Places {
        list: PlaceList,
        places: Vec<Place>,
    },
    /// What a language server is asked or busy with, while it takes long.
    Activity(Option<String>),
    /// A file without a name is to be saved.
    NameNeeded,
    Failed(String),
    Exited,
}
