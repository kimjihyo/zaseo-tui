use zaseo_paseo::{Request, Workspace};

use super::super::action::Action;
use super::super::overlay::{Confirm, Confirmed, Overlay, Prompt, Purpose};
use super::super::panes::Focus;
use super::super::text_area::TextArea;
use super::super::workspaces::WorkspaceRow;
use super::App;

impl App {
    pub(super) fn run_workspace_action(&mut self, action: Action) -> bool {
        match action {
            Action::NewWorktree => self.ask_for_worktree(),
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

    fn ask_for_worktree(&mut self) {
        let project = match self.workspaces.selected() {
            Some(WorkspaceRow::Project { id, name, .. }) => (id.to_string(), name.to_string()),
            Some(WorkspaceRow::Workspace(workspace)) => (
                workspace.project_id.clone(),
                workspace.project_label().to_string(),
            ),
            None => return,
        };
        let (project_id, name) = project;
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: format!("New branch in {name}"),
            text: TextArea::default(),
            takes_lines: false,
            purpose: Purpose::NewWorktree { project_id },
        }));
    }

    pub(super) fn create_worktree(&mut self, project_id: String, branch: String) {
        self.say(format!("Creating {branch}"));
        self.ask_daemon(Request::CreateWorktree { project_id, branch });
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
