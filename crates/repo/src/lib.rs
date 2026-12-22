//! What zaseo knows about a working directory: its files, its git state, its
//! pull request, and searches through it. Every call blocks; the app runs them
//! off its event loop.

mod diff;
mod files;
mod git;
mod graph;
mod history;
mod place;
mod process;
mod pull_request;
mod search;
mod status;
mod watch;

pub mod testing;

pub use diff::{DiffLine, DiffLineKind, FileDiff, commit_file_diff, worktree_diff};
pub use files::{
    Entry, create_entry, list_directory, list_files, move_to_trash, rename_entry, validate_new_name,
};
pub use git::{commit, fetch, pull, push, restore, stage, stage_all, unstage, unstage_all};
pub use graph::{GraphCell, GraphColor, GraphRow};
pub use history::{ChangedFile, Commit, History, RefBadge, commit_files, load_history};
pub use pull_request::{
    CheckCounts, PullRequest, PullRequestOverview, Stack, StackBranch, StackCommand, load_overview,
    load_pull_request_files, run_stack_command,
};
pub use search::{
    Cancel, FileMatches, LineMatch, ReplaceTarget, SearchOptions, SearchResults, replace, search,
};
pub use status::{Change, Staging, Status, StatusEntry, load_status};
pub use watch::{Watcher, watch};
