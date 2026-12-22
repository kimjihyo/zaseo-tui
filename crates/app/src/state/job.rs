use std::path::PathBuf;
use std::time::Duration;

use zaseo_editor::Command as EditorCommand;
use zaseo_paseo::Request;
use zaseo_repo::{
    ChangedFile, Entry, FileDiff, History, PullRequestOverview, ReplaceTarget, SearchOptions,
    SearchResults, StackCommand, Status, StatusEntry,
};

use super::event::{LoadedPicture, Timer};

/// Something the app wants done. The runtime does it and answers with events.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Paseo(Request),
    /// Blocking work on a root's files, done in the background.
    Job {
        root: PathBuf,
        job: Job,
    },
    After {
        delay: Duration,
        timer: Timer,
    },
    /// Watches this root's files instead of the last one's.
    Watch {
        root: PathBuf,
    },
    StartEditor {
        root: PathBuf,
        width: u16,
        height: u16,
    },
    Editor {
        root: PathBuf,
        call: EditorCall,
    },
    StopEditor {
        root: PathBuf,
    },
    StartShell {
        root: PathBuf,
        width: u16,
        height: u16,
    },
    StopShell {
        root: PathBuf,
    },
    ShellInput {
        root: PathBuf,
        bytes: Vec<u8>,
    },
    ResizeShell {
        root: PathBuf,
        width: u16,
        height: u16,
    },
    OpenUrl(String),
    /// Shows a picture file in the program the user has for it.
    OpenPicture(PathBuf),
    LoadPicture(PathBuf),
    /// Hands a picture to the terminal under this id.
    KeepPicture {
        id: u32,
        picture: LoadedPicture,
    },
    DropPicture {
        id: u32,
    },
    Copy(String),
    SaveState,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditorCall {
    Command(EditorCommand),
    Input(String),
    Paste(String),
    Resize {
        width: u16,
        height: u16,
    },
    Mouse {
        button: &'static str,
        action: &'static str,
        row: u16,
        column: u16,
    },
}

/// Which diff the editor shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffSource {
    Worktree(StatusEntry),
    Commit {
        parent: Option<String>,
        sha: String,
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    LoadStatus,
    LoadHistory {
        limit: usize,
    },
    LoadCommitFiles {
        parent: Option<String>,
        sha: String,
    },
    LoadDiff {
        source: DiffSource,
        /// Updates a diff that is already open instead of showing it.
        is_update: bool,
    },
    ListDirectory {
        directory: String,
    },
    ListFiles,
    CreateEntry {
        path: String,
    },
    RenameEntry {
        from: String,
        to: String,
    },
    TrashEntry {
        path: String,
    },
    Stage(Vec<String>),
    Unstage(Vec<String>),
    StageAll,
    UnstageAll,
    Restore(StatusEntry),
    Commit {
        message: String,
    },
    Push {
        branch: String,
        has_upstream: bool,
    },
    Pull,
    Fetch,
    Search {
        generation: u64,
        options: SearchOptions,
    },
    Replace {
        options: SearchOptions,
        replacement: String,
        target: ReplaceTarget,
    },
    LoadPullRequest,
    LoadPullRequestFiles {
        number: u64,
    },
    RunStackCommand(StackCommand),
}

/// What a finished job found.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// `None` if the root isn't a git repository.
    Status(Option<Status>),
    History(History),
    CommitFiles {
        sha: String,
        files: Vec<ChangedFile>,
    },
    Diff {
        source: DiffSource,
        diff: FileDiff,
        is_update: bool,
    },
    Directory {
        directory: String,
        entries: Vec<Entry>,
    },
    Files(Vec<String>),
    Created {
        path: String,
    },
    Renamed {
        to: String,
    },
    Search {
        generation: u64,
        result: Result<SearchResults, String>,
    },
    /// How many matches a replacement took the place of.
    Replaced(usize),
    PullRequest(Result<PullRequestOverview, String>),
    PullRequestFiles {
        number: u64,
        files: Vec<FileDiff>,
    },
    Committed,
    /// A change to the repository is done; this says what to show for it.
    Changed(Option<&'static str>),
    StackChanged(&'static str),
}
