use zaseo_editor::Command;
use zaseo_repo::StackCommand;

use super::super::action::Action;
use super::super::job::{Effect, Job};
use super::super::overlay::{Confirm, Confirmed, Overlay};
use super::super::pull_request::{PullRequestRow, ReviewRow};
use super::App;
use super::jobs::diff_buffer;

impl App {
    pub(super) fn run_pull_request_action(&mut self, action: Action) -> bool {
        match action {
            Action::OpenOnGitHub => {
                if let Some(url) = self.root.pull_request.selected_url() {
                    self.effects.push(Effect::OpenUrl(url));
                }
            }
            Action::CheckoutBranch => self.check_out_branch(),
            Action::RefreshPullRequest => self.load_pull_request(),
            Action::SyncStack => self.run_stack("Syncing", StackCommand::Sync),
            Action::RebaseStack => self.run_stack("Rebasing", StackCommand::Rebase),
            Action::PushStack => self.run_stack("Pushing", StackCommand::Push),
            Action::SubmitStack => {
                self.overlay = Some(Overlay::Confirm(Confirm {
                    question: "Create or update the stack's pull requests on GitHub?".to_string(),
                    confirmed: Confirmed::SubmitStack,
                }));
            }
            Action::ToggleViewed => self.root.pull_request.toggle_viewed(),
            Action::CloseReview => self.root.pull_request.review = None,
            _ => return false,
        }
        true
    }

    pub(super) fn load_pull_request(&mut self) {
        if !self.root.pull_request.is_loading {
            self.root.pull_request.is_loading = true;
            self.start_job(Job::LoadPullRequest);
        }
    }

    pub(super) fn open_pull_request_row(&mut self) {
        match &mut self.root.pull_request.review {
            Some(review) => match review.selected() {
                Some(ReviewRow::Directory { .. }) => review.toggle_selected_directory(),
                Some(ReviewRow::File { .. }) => self.show_review_file(false),
                None => {}
            },
            None => {
                if let Some(number) = self.root.pull_request.selected_number() {
                    self.root.pull_request.open_review(number);
                    self.start_job(Job::LoadPullRequestFiles { number });
                }
            }
        }
    }

    /// Shows the selected file's diff alone in the editor.
    pub(super) fn show_review_file(&mut self, is_preview: bool) {
        let Some(review) = &self.root.pull_request.review else {
            return;
        };
        let Some(file) = review.selected_file() else {
            return;
        };
        let number = review.number;
        let diff = diff_buffer(
            format!("pr-{number}/{}", file.path),
            &format!("#{number}"),
            file,
        );
        self.show_editor(is_preview);
        self.command_editor(Command::ShowDiff {
            diff,
            is_preview: true,
        });
    }

    fn check_out_branch(&mut self) {
        let branch = match self.root.pull_request.selected() {
            Some(PullRequestRow::Branch(branch)) if !branch.is_current => branch.name.clone(),
            _ => return,
        };
        self.run_stack("Checking out", StackCommand::Checkout(branch));
    }

    pub(super) fn run_stack(&mut self, label: &'static str, command: StackCommand) {
        if self.root.pull_request.busy.is_none() {
            self.root.pull_request.busy = Some(label);
            self.start_job(Job::RunStackCommand(command));
        }
    }
}
