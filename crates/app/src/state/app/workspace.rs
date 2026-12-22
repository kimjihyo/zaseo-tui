use std::path::Path;

use zaseo_paseo::{ProjectKind, Request, Workspace, WorkspaceKind};

use super::super::action::Action;
use super::super::overlay::{
    Confirm, Confirmed, Overlay, Picked, Picker, PickerItem, Prompt, Purpose,
};
use super::super::panes::Focus;
use super::super::text_area::TextArea;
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
                self.activate_workspace(&workspace);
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

    fn make_workspace_here(&mut self) {
        let project = match self.workspaces.selected() {
            Some(WorkspaceRow::Project { id, .. }) => id.to_string(),
            Some(WorkspaceRow::Workspace(workspace)) => workspace.project_id.clone(),
            None => return self.pick_project(),
        };
        self.pick_workspace_kind(&project);
    }

    /// First step of a new workspace. The project that shows starts selected.
    fn pick_project(&mut self) {
        let active = self.workspaces.active().map(|active| &active.project_id);
        let mut items: Vec<PickerItem> = self
            .workspaces
            .projects()
            .into_iter()
            .map(|project| PickerItem {
                label: project.project_label().to_string(),
                detail: project.project_root_path.clone(),
                is_current: active == Some(&project.project_id),
                value: Picked::Project(project.project_id.clone()),
            })
            .collect();
        if items.is_empty() {
            self.ask_for_directory();
            return;
        }
        items.push(PickerItem {
            label: "Another directory…".to_string(),
            detail: String::new(),
            is_current: false,
            value: Picked::OtherDirectory,
        });
        self.overlay = Some(Overlay::Picker(Picker::new("New workspace in", items)));
    }

    /// Second step, for projects that can have branches.
    pub(super) fn pick_workspace_kind(&mut self, project_id: &str) {
        let Some(project) = self.workspaces.project(project_id) else {
            return;
        };
        if project.project_kind != ProjectKind::Git {
            self.create_in_project(project_id);
            return;
        }
        let item = |label: &str, detail: &str, value| PickerItem {
            label: label.to_string(),
            detail: detail.to_string(),
            is_current: false,
            value,
        };
        let items = vec![
            item(
                "On a new branch",
                "in a worktree of its own",
                Picked::NewBranch(project_id.to_string()),
            ),
            item(
                "In the project's directory",
                &project.project_root_path,
                Picked::ProjectDirectory(project_id.to_string()),
            ),
        ];
        self.overlay = Some(Overlay::Picker(Picker::new("New workspace", items)));
    }

    pub(super) fn ask_for_branch(&mut self, project_id: String) {
        let project = self.workspaces.project(&project_id);
        let name = project.map(Workspace::project_label).unwrap_or_default();
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: format!("New branch in {name} · leave empty to have it named"),
            text: TextArea::default(),
            takes_lines: false,
            purpose: Purpose::NewBranch { project_id },
        }));
    }

    /// Starts next to the directory that shows, where others often are.
    pub(super) fn ask_for_directory(&mut self) {
        let parent = self.root_path.parent().unwrap_or(Path::new("/"));
        let parent = parent.display().to_string();
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: "New workspace in the directory".to_string(),
            text: TextArea::with_text(format!("{}/", parent.trim_end_matches('/'))),
            takes_lines: false,
            purpose: Purpose::OpenDirectory,
        }));
    }

    pub(super) fn create_worktree(&mut self, project_id: String, branch: String) {
        let branch = Some(branch).filter(|branch| !branch.is_empty());
        self.request_workspace(Request::CreateWorktree { project_id, branch });
    }

    pub(super) fn create_in_project(&mut self, project_id: &str) {
        let project = self.workspaces.project(project_id);
        if let Some(root) = project.map(|project| project.project_root_path.clone()) {
            self.create_workspace(&root, Some(project_id.to_string()));
        }
    }

    pub(super) fn create_workspace(&mut self, directory: &str, project_id: Option<String>) {
        // The daemon knows where `~` is, but not which directory shows here.
        let directory = if directory.starts_with('~') {
            directory.to_string()
        } else {
            self.root_path.join(directory).display().to_string()
        };
        self.request_workspace(Request::CreateWorkspace {
            directory,
            project_id,
        });
    }

    fn request_workspace(&mut self, request: Request) {
        if self.connection != Connection::Connected {
            self.complain("Not connected to Paseo");
            return;
        }
        self.say("Creating the workspace…");
        self.ask_daemon(request);
    }

    pub(super) fn enter_new_workspace(&mut self, workspace: Workspace) {
        self.say(format!("Created {}", workspace.label()));
        self.workspaces.upsert(workspace.clone());
        self.activate_workspace(&workspace);
        self.panes.focus_on(Focus::Composer);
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
        if is_open && !is_expected && self.panes.focus() == Focus::Composer {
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
            self.activate_workspace(&workspace);
        }
    }
}
