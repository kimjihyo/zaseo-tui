use zaseo_editor::Grid;
use zaseo_shell::Screen;

use super::changes::Changes;
use super::comments::LineComment;
use super::commits::Commits;
use super::project::ProjectTree;
use super::pull_request::PullRequestPanel;
use super::search::SearchPanel;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitTab {
    #[default]
    Changes,
    Commits,
}

/// Everything about one directory. It is kept while another one shows, so
/// coming back finds it as it was.
#[derive(Default)]
pub struct Root {
    pub project: ProjectTree,
    pub changes: Changes,
    pub commits: Commits,
    pub pull_request: PullRequestPanel,
    pub search: SearchPanel,
    pub git_tab: GitTab,
    pub editor: EditorPane,
    pub shell: Option<ShellPane>,
    pub comments: Vec<LineComment>,
}

#[derive(Default)]
pub struct EditorPane {
    pub grid: Grid,
    /// The size Neovim was started with or last resized to.
    pub size: Option<(u16, u16)>,
    /// Neovim ended before it drew anything, so starting it again won't help.
    pub is_broken: bool,
    pub active_file: Option<String>,
    /// The files shown lately, the last one first.
    pub recent_files: Vec<String>,
    pub open_count: usize,
    pub unsaved_count: usize,
    /// What the language servers are asked or busy with.
    pub activity: Option<String>,
}

const MAX_RECENT_FILES: usize = 50;

impl EditorPane {
    pub fn remember(&mut self, path: &str) {
        self.recent_files.retain(|recent| recent != path);
        self.recent_files.insert(0, path.to_string());
        self.recent_files.truncate(MAX_RECENT_FILES);
    }
}

pub struct ShellPane {
    pub screen: Screen,
    pub size: (u16, u16),
}
