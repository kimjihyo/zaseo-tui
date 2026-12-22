use std::path::Path;

use zaseo_editor::{Command, DiffBuffer, DiffLine, LineKind};
use zaseo_repo::{DiffLineKind, FileDiff, Status};

use super::super::job::{DiffSource, Job, Outcome};
use super::super::panes::Focus;
use super::super::project::file_name;
use super::super::root::GitTab;
use super::super::text_area::TextArea;
use super::App;
use super::git::short_sha;

/// A diff as the editor takes it. `origin` says what it is a diff of.
pub(super) fn diff_buffer(key: String, origin: &str, diff: &FileDiff) -> DiffBuffer {
    let mut lines: Vec<DiffLine> = diff
        .lines
        .iter()
        .map(|line| DiffLine {
            kind: match line.kind {
                DiffLineKind::Context => LineKind::Context,
                DiffLineKind::Added => LineKind::Added,
                DiffLineKind::Removed => LineKind::Removed,
                DiffLineKind::Gap => LineKind::Gap,
            },
            file_line: line.new_line,
            text: line.text.clone(),
        })
        .collect();
    if diff.is_binary {
        lines.push(DiffLine {
            kind: LineKind::Context,
            file_line: 1,
            text: "Binary file".to_string(),
        });
    }
    DiffBuffer {
        key,
        title: format!("{} ({origin})", file_name(&diff.path)),
        path: diff.path.clone(),
        lines,
    }
}

impl App {
    /// Everything read from the files again, after something changed them.
    pub(super) fn refresh_files(&mut self, path: &Path) {
        // Other directories refresh when they show again.
        if path != self.root_path {
            return;
        }
        self.start_job(Job::LoadStatus);
        if self.root.project.is_loaded() {
            self.reload_directories();
        }
        if self.root.commits.is_loaded() {
            let limit = self.root.commits.limit();
            self.start_job(Job::LoadHistory { limit });
        }
        if self.is_editor_running() {
            self.command_editor(Command::Refresh);
        }
    }

    pub(super) fn fail_job(&mut self, path: &Path, message: String) {
        if let Some(root) = self.root_at(path) {
            root.changes.busy = None;
            root.pull_request.busy = None;
        }
        self.complain(message);
    }

    pub(super) fn finish_job(&mut self, path: &Path, outcome: Outcome) {
        if path == self.root_path {
            self.finish_shown_job(outcome);
        } else if let Some(root) = self.root_at(path) {
            root.changes.busy = None;
            root.pull_request.busy = None;
            root.pull_request.is_loading = false;
        }
    }

    fn finish_shown_job(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Status(Some(status)) => self.take_status(status),
            Outcome::Status(None) => self.root.changes.leave_git(),
            Outcome::History(history) => self.root.commits.set_history(history),
            Outcome::CommitFiles { sha, files } => self.root.commits.set_files(sha, files),
            Outcome::Diff {
                source,
                diff,
                is_update,
            } => self.show_diff(&source, &diff, is_update),
            Outcome::Directory { directory, entries } => {
                self.root.project.set_directory(directory, entries);
            }
            Outcome::Files(files) => self.offer_files(files),
            Outcome::Created { path } => self.finish_creating(&path),
            Outcome::Renamed { to } => self.show_entry(&to),
            Outcome::Search { generation, result } => {
                self.root.search.finish(generation, result);
            }
            Outcome::Replaced(count) => self.finish_replacing(count),
            Outcome::PullRequest(overview) => self.root.pull_request.set_overview(overview),
            Outcome::PullRequestFiles { number, files } => self.take_review_files(number, files),
            Outcome::Committed => {
                self.root.changes.message = TextArea::default();
                self.root.changes.is_writing_message = false;
                self.finish_change(Some("Committed"));
            }
            Outcome::Changed(message) => self.finish_change(message),
            Outcome::StackChanged(message) => {
                self.root.pull_request.busy = None;
                self.say(message);
                self.load_pull_request();
                self.refresh_shown_files();
            }
        }
    }

    pub(super) fn refresh_shown_files(&mut self) {
        let path = self.root_path.clone();
        self.refresh_files(&path);
    }

    fn finish_change(&mut self, message: Option<&'static str>) {
        self.root.changes.busy = None;
        if let Some(message) = message {
            self.say(message);
        }
        self.refresh_shown_files();
    }

    fn take_status(&mut self, status: Status) {
        let branch_before = self
            .root
            .changes
            .status()
            .map(|status| status.branch.clone());
        let is_branch_changed = branch_before.is_some_and(|before| before != status.branch);
        self.root.changes.set_status(status);
        if is_branch_changed && self.root.pull_request.is_loaded() {
            self.load_pull_request();
        }
        if self.is_editor_running() {
            for entry in self.root.changes.open_diffs() {
                self.start_job(Job::LoadDiff {
                    source: DiffSource::Worktree(entry),
                    is_update: true,
                });
            }
        }
    }

    fn show_diff(&mut self, source: &DiffSource, diff: &FileDiff, is_update: bool) {
        let diff = match source {
            DiffSource::Worktree(_) => diff_buffer(format!("worktree/{}", diff.path), "diff", diff),
            DiffSource::Commit { sha, .. } => {
                diff_buffer(format!("{sha}/{}", diff.path), short_sha(sha), diff)
            }
        };
        if !self.is_editor_running() {
            return;
        }
        self.command_editor(if is_update {
            Command::UpdateDiff(diff)
        } else {
            Command::ShowDiff {
                diff,
                is_preview: true,
            }
        });
    }

    fn take_review_files(&mut self, number: u64, files: Vec<FileDiff>) {
        let review = self.root.pull_request.review.as_mut();
        if let Some(review) = review.filter(|review| review.number == number) {
            review.set_files(files);
            self.show_review_file(self.panes.focus() != Focus::Editor);
        }
    }

    fn finish_creating(&mut self, path: &str) {
        self.show_entry(path);
        if !path.ends_with('/') {
            self.open_file(path.to_string(), None, false);
        }
    }

    fn show_entry(&mut self, path: &str) {
        for directory in self.root.project.reveal(path.trim_end_matches('/')) {
            self.load_directory(directory);
        }
        self.refresh_shown_files();
    }

    pub(super) fn is_history_shown(&self) -> bool {
        self.root.git_tab == GitTab::Commits
    }
}
