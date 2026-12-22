use std::path::Path;

use zaseo_paseo::{ProjectKind, Request, Workspace};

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
        let Some(WorkspaceRow::Workspace(workspace)) = self.workspaces.selected() else {
            return;
        };
        self.overlay = Some(Overlay::Confirm(Confirm {
            question: format!("Archive {}? Paseo removes its worktree.", workspace.label()),
            confirmed: Confirmed::ArchiveWorkspace(workspace.id.clone()),
        }));
    }
}
