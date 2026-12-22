use std::path::PathBuf;

use zaseo_editor::Event as EditorEvent;
use zaseo_paseo::Event as PaseoEvent;
use zaseo_shell::Event as ShellEvent;

use super::job::Outcome;
use crate::input::key::Key;

/// Everything that can change the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Key(Key),
    Paste(String),
    Mouse(Mouse),
    Resize {
        width: u16,
        height: u16,
    },
    Timer(Timer),
    Paseo(PaseoEvent),
    /// The daemon can't be reached or started.
    PaseoUnavailable(String),
    /// A background job of this root finished.
    Job {
        root: PathBuf,
        outcome: Outcome,
    },
    JobFailed {
        root: PathBuf,
        message: String,
    },
    FilesChanged {
        root: PathBuf,
    },
    Editor {
        root: PathBuf,
        event: EditorEvent,
    },
    Shell {
        root: PathBuf,
        event: ShellEvent,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub column: u16,
    pub row: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Press,
    Drag,
    Release,
    WheelUp,
    WheelDown,
}

/// Something to do later, unless a newer timer of the same kind replaced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// A key sequence was left unfinished.
    KeySequence(u64),
    Search(u64),
    ClearNotice(u64),
    Shimmer,
}
