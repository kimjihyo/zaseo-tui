use std::path::Path;

use zaseo_paseo::{ProjectKind, Request, Workspace, WorkspaceSource};

use super::super::chats::{ChatId, Starting};
use super::super::overlay::{Overlay, Picked, Picker, PickerItem, Prompt, Purpose};
use super::super::panes::Focus;
use super::super::text_area::TextArea;
use super::super::workspaces::WorkspaceRow;
use super::App;

/// A workspace that is made once its first message is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorkspace {
    /// Where it will be, in words.
    pub place: String,
    source: WorkspaceSource,
}

impl App {
    pub(super) fn make_workspace_here(&mut self) {
        let project = match self.workspaces.selected() {
            Some(WorkspaceRow::Project { id, .. }) => id.to_string(),
            Some(WorkspaceRow::Workspace(workspace)) => workspace.project_id.clone(),
            None => return self.pick_project(),
        };
        self.pick_workspace_kind(&project);
    }

    /// First step of a new workspace. The project that shows starts selected.
    pub(super) fn pick_project(&mut self) {
        let active = self.workspaces.active().map(|active| &active.project_id);
        let mut items: Vec<PickerItem> = self
            .workspaces
            .projects()
            .into_iter()
            .map(|project| {
                let value = Picked::Project(project.project_id.clone());
                PickerItem::new(project.project_label(), value)
                    .described(&project.project_root_path)
                    .current(active == Some(&project.project_id))
            })
            .collect();
        if items.is_empty() {
            self.ask_for_directory();
            return;
        }
        items.push(PickerItem::new(
            "Another directory…",
            Picked::OtherDirectory,
        ));
        self.overlay = Some(Overlay::Picker(Picker::new("New workspace in", items)));
    }

    /// Second step, for projects that can have branches.
    pub(super) fn pick_workspace_kind(&mut self, project_id: &str) {
        let Some(project) = self.workspaces.project(project_id) else {
            return;
        };
        if project.project_kind != ProjectKind::Git {
            self.start_in_project(project_id);
            return;
        }
        let branch = Picked::NewBranch(project_id.to_string());
        let directory = Picked::ProjectDirectory(project_id.to_string());
        let items = vec![
            PickerItem::new("On a new branch", branch).described("in a worktree of its own"),
            PickerItem::new("In the project's directory", directory)
                .described(&project.project_root_path),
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

    pub(super) fn start_worktree(&mut self, project_id: &str, branch: String) {
        let project = self.workspaces.project(project_id);
        let project = project.map(Workspace::project_label).unwrap_or_default();
        let branch = Some(branch).filter(|branch| !branch.is_empty());
        let place = match &branch {
            Some(branch) => format!("{project} on {branch}"),
            None => format!("{project} on a new branch"),
        };
        let project_id = project_id.to_string();
        self.start_workspace(place, WorkspaceSource::Worktree { project_id, branch });
    }

    pub(super) fn start_in_project(&mut self, project_id: &str) {
        let Some(project) = self.workspaces.project(project_id) else {
            return;
        };
        let place = project.project_label().to_string();
        let source = WorkspaceSource::Directory {
            path: project.project_root_path.clone(),
            project_id: Some(project_id.to_string()),
        };
        self.start_workspace(place, source);
    }

    pub(super) fn start_in_directory(&mut self, directory: &str) {
        // The daemon knows where `~` is, but not which directory shows here.
        let path = if directory.starts_with('~') {
            directory.to_string()
        } else {
            self.root_path.join(directory).display().to_string()
        };
        let source = WorkspaceSource::Directory {
            path: path.clone(),
            project_id: None,
        };
        self.start_workspace(path, source);
    }

    /// Last step. Nothing is made until the first message, which names it.
    fn start_workspace(&mut self, place: String, source: WorkspaceSource) {
        if self.chats.is_running(&ChatId::NewWorkspace) {
            self.complain("Another workspace is still being created");
            return;
        }
        self.new_workspace = Some(NewWorkspace { place, source });
        self.panes.focus_on(Focus::Composer);
        self.enter_chat();
    }

    /// Goes back to the chats of the open workspace, if a new one shows. What
    /// was written stays for the next one.
    pub(super) fn leave_new_workspace(&mut self) -> bool {
        let was_shown = self.new_workspace.take().is_some();
        if was_shown {
            self.enter_chat();
        }
        was_shown
    }

    pub(super) fn create_workspace(&mut self, first_message: String) {
        let Some(new) = &self.new_workspace else {
            return;
        };
        let source = new.source.clone();
        if !self
            .chats
            .start(ChatId::NewWorkspace, first_message.clone())
        {
            self.complain("Another chat is still starting");
            return;
        }
        self.chats.draft_mut(&ChatId::NewWorkspace).take();
        self.say("Creating the workspace…");
        self.ask_daemon(Request::CreateWorkspace {
            source,
            first_message,
        });
    }

    /// Starts the chat that the workspace was made for. It only shows if the
    /// user didn't go elsewhere meanwhile.
    pub(super) fn enter_new_workspace(&mut self, workspace: Workspace) {
        self.say(format!("Created {}", workspace.label()));
        self.workspaces.upsert(workspace.clone());
        let chat = ChatId::New {
            workspace_id: workspace.id.clone(),
        };
        if self.new_workspace.is_some() {
            self.go_to_workspace(&workspace);
            self.chats.move_draft(&ChatId::NewWorkspace, &chat);
        }
        if !self.chats.is_running(&ChatId::NewWorkspace) {
            return;
        }
        if let Some(Starting { message, .. }) = self.chats.take_started() {
            self.chats.start(chat, message);
            let directory = workspace.workspace_directory;
            let agent = self.chats.new_agent(workspace.id, directory);
            self.ask_daemon(Request::CreateAgent(agent));
        }
    }
}
