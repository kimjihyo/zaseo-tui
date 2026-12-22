use super::super::action::Action;
use super::super::changes::ChangeRow;
use super::super::commits::CommitRow;
use super::super::job::{DiffSource, Effect, Job};
use super::super::overlay::{Confirm, Confirmed, Overlay};
use super::super::panel::Panel;
use super::super::root::GitTab;
use super::App;

const SHORT_SHA: usize = 7;

pub(super) fn short_sha(sha: &str) -> &str {
    sha.get(..SHORT_SHA).unwrap_or(sha)
}

impl App {
    pub(super) fn run_git_action(&mut self, action: Action) -> bool {
        match action {
            Action::ToggleStaged => self.toggle_staged(),
            Action::StageAll => self.start_job(Job::StageAll),
            Action::UnstageAll => self.start_job(Job::UnstageAll),
            Action::RestoreFile => self.ask_to_restore(),
            Action::FocusCommitMessage => self.root.changes.is_writing_message = true,
            Action::Commit => self.commit(),
            Action::Push => self.push(),
            Action::Pull => self.run_git("Pulling", Job::Pull),
            Action::Fetch => self.run_git("Fetching", Job::Fetch),
            Action::SwitchGitTab => self.switch_git_tab(),
            Action::CopySha => self.copy_sha(),
            _ => return false,
        }
        true
    }

    fn switch_git_tab(&mut self) {
        let next = match self.root.git_tab {
            GitTab::Changes => GitTab::Commits,
            GitTab::Commits => GitTab::Changes,
        };
        self.show_git_tab(next);
    }

    pub(super) fn show_git_tab(&mut self, tab: GitTab) {
        self.root.git_tab = tab;
        self.root.changes.is_writing_message = false;
        self.load_panel();
    }

    pub(super) fn open_git_row(&mut self) {
        match self.root.git_tab {
            GitTab::Changes => self.show_change(),
            GitTab::Commits => self.open_commit_row(),
        }
    }

    fn show_change(&mut self) {
        let Some(ChangeRow::File(entry)) = self.root.changes.selected() else {
            return;
        };
        let entry = entry.clone();
        self.root.changes.remember_open_diff(&entry);
        self.load_diff(DiffSource::Worktree(entry));
    }

    fn load_diff(&mut self, source: DiffSource) {
        self.show_editor(false);
        self.start_job(Job::LoadDiff {
            source,
            is_update: false,
        });
    }

    fn open_commit_row(&mut self) {
        match self.root.commits.selected() {
            Some(CommitRow::Commit {
                is_expanded: true, ..
            }) => self.root.commits.collapse_selected(),
            Some(CommitRow::Commit { .. }) => self.expand_commit(),
            Some(CommitRow::File { commit, file }) => {
                let source = DiffSource::Commit {
                    parent: commit.parents.first().cloned(),
                    sha: commit.sha.clone(),
                    path: file.path.clone(),
                };
                self.load_diff(source);
            }
            Some(CommitRow::Loading(_)) | None => {}
        }
    }

    pub(super) fn expand_commit(&mut self) {
        if let Some((parent, sha)) = self.root.commits.expand_selected() {
            self.start_job(Job::LoadCommitFiles { parent, sha });
        }
    }

    pub(super) fn load_more_commits(&mut self) {
        if let Some(limit) = self.root.commits.next_limit() {
            self.start_job(Job::LoadHistory { limit });
        }
    }

    /// Opens the file of the selected row itself rather than its diff.
    pub(super) fn open_selected_file(&mut self) {
        let path = match self.panel {
            Panel::Git => match self.root.git_tab {
                GitTab::Changes => match self.root.changes.selected() {
                    Some(ChangeRow::File(entry)) => Some(entry.path.clone()),
                    _ => None,
                },
                GitTab::Commits => match self.root.commits.selected() {
                    Some(CommitRow::File { file, .. }) => Some(file.path.clone()),
                    _ => None,
                },
            },
            Panel::PullRequest => {
                let review = self.root.pull_request.review.as_ref();
                review
                    .and_then(|review| review.selected_file())
                    .map(|file| file.path.clone())
            }
            Panel::Project | Panel::Search => None,
        };
        if let Some(path) = path {
            self.open_file(path, None, false);
        }
    }

    fn toggle_staged(&mut self) {
        if let Some((paths, stages)) = self.root.changes.staging_target() {
            self.start_job(if stages {
                Job::Stage(paths)
            } else {
                Job::Unstage(paths)
            });
        }
    }

    fn ask_to_restore(&mut self) {
        if let Some(ChangeRow::File(entry)) = self.root.changes.selected() {
            self.overlay = Some(Overlay::Confirm(Confirm {
                question: format!("Discard the changes to {}?", entry.path),
                confirmed: Confirmed::Restore(entry.clone()),
            }));
        }
    }

    fn commit(&mut self) {
        let message = self.root.changes.message.text().trim().to_string();
        if message.is_empty() {
            self.complain("Write a commit message first");
            return;
        }
        self.run_git("Committing", Job::Commit { message });
    }

    fn push(&mut self) {
        let Some(status) = self.root.changes.status() else {
            return;
        };
        let Some(branch) = status.branch.clone() else {
            self.complain("Check out a branch to push it");
            return;
        };
        let has_upstream = status.upstream.is_some();
        self.run_git(
            "Pushing",
            Job::Push {
                branch,
                has_upstream,
            },
        );
    }

    /// One slow git command at a time.
    fn run_git(&mut self, label: &'static str, job: Job) {
        if self.root.changes.busy.is_none() {
            self.root.changes.busy = Some(label);
            self.start_job(job);
        }
    }

    fn copy_sha(&mut self) {
        let sha = match self.root.commits.selected() {
            Some(
                CommitRow::Commit { commit, .. }
                | CommitRow::File { commit, .. }
                | CommitRow::Loading(commit),
            ) => commit.sha.clone(),
            None => return,
        };
        self.say(format!("Copied {}", short_sha(&sha)));
        self.effects.push(Effect::Copy(sha));
    }
}
