use std::path::Path;

use zaseo_paseo::{Request, Workspace, WorkspaceKind};

use super::super::action::Action;
use super::super::overlay::{Confirm, Confirmed, Overlay};
use super::super::panes::Focus;
use super::super::workspaces::WorkspaceRow;
use super::{App, Connection};

impl App {
    pub(super) fn run_workspace_action(&mut self, action: Action) -> bool {
        match action {
            Action::NewWorkspace => self.pick_project(),
            Action::NewWorkspaceHere => self.make_workspace_here(),
            Action::ArchiveWorkspace => self.ask_to_archive_workspace(),
            Action::UndoArchive => self.undo_archive(),
            _ => return false,
        }
        true
    }

    pub(super) fn open_workspace_row(&mut self) {
        match self.workspaces.selected() {
            Some(WorkspaceRow::Project { id, .. }) => {
                let id = id.to_string();
                self.workspaces.toggle_project(&id);
            }
            Some(WorkspaceRow::Workspace(workspace)) => {
                let workspace = workspace.clone();
                self.go_to_workspace(&workspace);
                if self.panes.is_open(Focus::Composer.pane()) {
                    self.panes.focus_on(Focus::Composer);
                }
            }
            None => {}
        }
    }

    pub(super) fn activate_workspace(&mut self, workspace: &Workspace) {
        self.workspaces.activate(&workspace.id);
        self.switch_root(workspace.workspace_directory.clone().into());
        self.enter_chat();
    }

    /// Shows a workspace that the user chose.
    pub(super) fn go_to_workspace(&mut self, workspace: &Workspace) {
        self.new_workspace = None;
        self.activate_workspace(workspace);
    }

    fn ask_to_archive_workspace(&mut self) {
        let workspace = if self.panes.focus() == Focus::Workspaces {
            match self.workspaces.selected() {
                Some(WorkspaceRow::Workspace(workspace)) => Some(workspace),
                _ => None,
            }
        } else {
            self.workspaces.active()
        };
        let Some(workspace) = workspace.cloned() else {
            self.complain("Select a workspace to archive");
            return;
        };
        if self.connection != Connection::Connected {
            self.complain("Not connected to Paseo");
            return;
        }
        if workspace.archiving_at.is_some() {
            self.say(format!("Already archiving {}…", workspace.label()));
            return;
        }
        self.overlay = Some(Overlay::Confirm(Confirm {
            question: self.archive_question(&workspace),
            confirmed: Confirmed::ArchiveWorkspace(workspace.id),
        }));
    }

    fn archive_question(&mut self, workspace: &Workspace) -> String {
        let mut question = format!("Archive {} and its chats?", workspace.label());
        if self.is_workspace_working(workspace) {
            question.push_str(" An agent is still working there and will be stopped.");
        }
        if !self.takes_directory_along(workspace) {
            question.push_str(" Its files stay where they are.");
            return question;
        }
        question.push_str(" Its worktree is deleted, but the branch stays.");
        if workspace.has_uncommitted_changes() {
            question.push_str(" Uncommitted changes are lost for good.");
        }
        if self.has_unsaved_files(workspace) {
            question.push_str(" The unsaved files in the editor are lost too.");
        }
        question
    }

    /// Whether the daemon deletes the directory of a workspace it archives.
    fn takes_directory_along(&self, workspace: &Workspace) -> bool {
        let directory = &workspace.workspace_directory;
        let mut others = self.workspaces.all().filter(|it| it.id != workspace.id);
        workspace.workspace_kind == WorkspaceKind::Worktree
            && !others.any(|other| other.workspace_directory == *directory)
    }

    fn has_unsaved_files(&mut self, workspace: &Workspace) -> bool {
        self.root_at(Path::new(&workspace.workspace_directory))
            .is_some_and(|root| root.editor.unsaved_count > 0)
    }

    pub(super) fn archive_workspace(&mut self, id: &str) {
        let Some(workspace) = self.workspaces.find(id).cloned() else {
            return;
        };
        self.say(format!("Archiving {}…", workspace.label()));
        self.archived.retain(|archived| archived.id != id);
        self.archived.push(workspace);
        self.ask_daemon(Request::ArchiveWorkspace {
            workspace_id: id.to_string(),
        });
    }

    pub(super) fn report_archived(&mut self, id: &str) {
        let archived = self.archived.iter().find(|archived| archived.id == id);
        if let Some(name) = archived.map(|archived| archived.label().to_string()) {
            self.say(format!("Archived {name} · ctrl-a u brings it back"));
        }
    }

    pub(super) fn remove_workspace(&mut self, id: &str) {
        let Some(gone) = self.workspaces.find(id).cloned() else {
            return;
        };
        let is_open = self.workspaces.active().is_some_and(|open| open.id == id);
        let is_expected = self.archived.iter().any(|archived| archived.id == id);
        let next = self.workspaces.neighbor(id).cloned();
        self.workspaces.remove(id);
        let is_writing = self.new_workspace.is_none() && self.panes.focus() == Focus::Composer;
        if is_open && !is_expected && is_writing {
            // What is being typed must not end up in another chat.
            self.panes.focus_on(Focus::History);
        }
        if let Some(next) = next.filter(|_| is_open) {
            self.activate_workspace(&next);
        }
        // Archived elsewhere, nobody here agreed to lose unsaved files.
        if self.takes_directory_along(&gone) && (is_expected || !self.has_unsaved_files(&gone)) {
            self.forget_root(Path::new(&gone.workspace_directory));
        }
    }

    fn undo_archive(&mut self) {
        let Some(workspace) = self.archived.last() else {
            self.complain("No workspace was archived here");
            return;
        };
        let (id, name) = (workspace.id.clone(), workspace.label().to_string());
        if self.connection != Connection::Connected {
            self.complain("Not connected to Paseo");
            return;
        }
        self.say(format!("Bringing back {name}…"));
        self.ask_daemon(Request::UndoArchive { workspace_id: id });
    }

    pub(super) fn return_to_workspace(&mut self, id: &str) {
        self.archived.retain(|archived| archived.id != id);
        if let Some(workspace) = self.workspaces.find(id).cloned() {
            self.say(format!("{} is back", workspace.label()));
            self.go_to_workspace(&workspace);
        }
    }
}
