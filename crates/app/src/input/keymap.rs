//! Every shortcut in one table. Dispatch, the help screen and `docs/keys.md`
//! all come from it.

use super::key::Key;
use crate::state::action::Action::{self, *};
use crate::state::panel::Panel;
use crate::state::panes::{Direction, Pane};
use crate::state::search::Toggle;

/// Where a shortcut applies. A focused place also takes the ones of the
/// contexts around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Global,
    Workspaces,
    History,
    Composer,
    Permission,
    Panel,
    Project,
    Changes,
    CommitMessage,
    Commits,
    PullRequest,
    Review,
    Search,
    SearchField,
    Terminal,
}

impl Context {
    pub const ALL: [Self; 15] = [
        Self::Global,
        Self::Workspaces,
        Self::History,
        Self::Composer,
        Self::Permission,
        Self::Panel,
        Self::Project,
        Self::Changes,
        Self::CommitMessage,
        Self::Commits,
        Self::PullRequest,
        Self::Review,
        Self::Search,
        Self::SearchField,
        Self::Terminal,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Global => "Anywhere",
            Self::Workspaces => "Workspace list",
            Self::History => "Chat history",
            Self::Composer => "Chat input",
            Self::Permission => "Permission request",
            Self::Panel => "Any panel",
            Self::Project => "Project panel",
            Self::Changes => "Git panel: changes",
            Self::CommitMessage => "Git panel: commit message",
            Self::Commits => "Git panel: history",
            Self::PullRequest => "Pull request panel",
            Self::Review => "Pull request files",
            Self::Search => "Search results",
            Self::SearchField => "Search fields",
            Self::Terminal => "Terminal",
        }
    }
}

pub struct Binding {
    pub context: Context,
    /// Alternatives are separated by `, ` and the keys of a sequence by a space.
    pub keys: &'static str,
    pub action: Action,
    pub help: &'static str,
}

const fn bind(context: Context, keys: &'static str, action: Action, help: &'static str) -> Binding {
    Binding {
        context,
        keys,
        action,
        help,
    }
}

#[rustfmt::skip]
pub const BINDINGS: &[Binding] = &[
    bind(Context::Global, "ctrl-a h", MoveFocus(Direction::Left), "Go to the pane on the left"),
    bind(Context::Global, "ctrl-a j", MoveFocus(Direction::Down), "Go to the pane below"),
    bind(Context::Global, "ctrl-a k", MoveFocus(Direction::Up), "Go to the pane above"),
    bind(Context::Global, "ctrl-a l", MoveFocus(Direction::Right), "Go to the pane on the right"),
    bind(Context::Global, "ctrl-a z", Maximize, "Show only this pane, or bring the others back"),
    bind(Context::Global, "ctrl-a m", Minimize, "Hide this pane"),
    bind(Context::Global, "ctrl-a >", Widen, "Widen this pane"),
    bind(Context::Global, "ctrl-a <", Narrow, "Narrow this pane"),
    bind(Context::Global, "ctrl-a 1", TogglePane(Pane::Workspaces), "Show or hide the workspace list"),
    bind(Context::Global, "ctrl-a 2", TogglePane(Pane::Chat), "Show or hide the chat"),
    bind(Context::Global, "ctrl-a 3", TogglePane(Pane::Panel), "Show or hide the panel"),
    bind(Context::Global, "ctrl-a 4", TogglePane(Pane::Editor), "Show or hide the editor"),
    bind(Context::Global, "ctrl-a t, ctrl-`", TogglePane(Pane::Terminal), "Show or hide the terminal"),
    bind(Context::Global, "ctrl-a e, cmd-E", ShowPanel(Panel::Project), "Project panel"),
    bind(Context::Global, "ctrl-a g, ctrl-G", ShowPanel(Panel::Git), "Git panel"),
    bind(Context::Global, "ctrl-a r", ShowPanel(Panel::PullRequest), "Pull request panel"),
    bind(Context::Global, "ctrl-a /, cmd-F", ShowPanel(Panel::Search), "Search the project"),
    bind(Context::Global, "ctrl-a p, cmd-p", FindFile, "Find a file by name"),
    bind(Context::Global, "ctrl-a c", AddComment, "Comment on the selected lines"),
    bind(Context::Global, "ctrl-a enter", SendComments, "Put the comments in the chat input"),
    bind(Context::Global, "ctrl-a C", DiscardComments, "Discard the comments"),
    bind(Context::Global, "ctrl-a ?", ShowHelp, "Show these shortcuts"),
    bind(Context::Global, "ctrl-a q", Quit, "Quit"),
    bind(Context::Global, "ctrl-a ctrl-a", PassThrough, "Send ctrl-a to the editor or terminal"),

    bind(Context::Workspaces, "o, enter", OpenRow, "Open the workspace, or fold the project"),
    bind(Context::Workspaces, "n", NewWorktree, "New workspace on its own branch"),
    bind(Context::Workspaces, "x", ArchiveWorkspace, "Archive the workspace"),

    bind(Context::History, "i, enter", FocusComposer, "Write a message"),
    bind(Context::History, "tab", NextChat, "Next chat"),
    bind(Context::History, "shift-tab", PreviousChat, "Previous chat"),
    bind(Context::History, "n", NewChat, "New chat"),
    bind(Context::History, "x", ArchiveChat, "Archive the chat"),
    bind(Context::History, "m", PickModel, "Choose the model"),
    bind(Context::History, "t", PickThinking, "Choose how much it thinks"),
    bind(Context::History, "p", PickMode, "Choose the permission mode"),
    bind(Context::History, "e", ToggleDetails, "Show or hide what tools did"),
    bind(Context::History, "y", CopyReply, "Copy the last reply"),
    bind(Context::History, "ctrl-c", Interrupt, "Stop the agent"),

    bind(Context::Composer, "enter", SendMessage, "Send"),
    bind(Context::Composer, "alt-enter, shift-enter, ctrl-j", InsertNewline, "New line"),
    bind(Context::Composer, "shift-tab", CycleMode, "Next permission mode"),
    bind(Context::Composer, "tab", AnswerRequest, "Answer the permission request"),
    bind(Context::Composer, "esc", FocusHistory, "Back to the history"),
    bind(Context::Composer, "ctrl-c", Interrupt, "Stop the agent"),

    bind(Context::Permission, "enter", ConfirmChoice, "Answer"),
    bind(Context::Permission, "space", ToggleChoice, "Select one of several"),
    bind(Context::Permission, "tab, l", NextQuestion, "Next question"),
    bind(Context::Permission, "shift-tab, h", PreviousQuestion, "Previous question"),
    bind(Context::Permission, "esc", FocusHistory, "Back to the history"),
    bind(Context::Permission, "ctrl-c", Interrupt, "Stop the agent"),

    bind(Context::Panel, "ctrl-p", ShowPanel(Panel::Project), "Project panel"),
    bind(Context::Panel, "ctrl-g", ShowPanel(Panel::Git), "Git panel"),

    bind(Context::Project, "o, enter", OpenRow, "Open the file, or fold the directory"),
    bind(Context::Project, "space", PreviewRow, "Preview the file"),
    bind(Context::Project, "l, right", ExpandRow, "Expand"),
    bind(Context::Project, "h, left", CollapseRow, "Collapse, or go to the parent"),
    bind(Context::Project, "a", CreateEntry, "New file, or directory with a / at the end"),
    bind(Context::Project, "r", RenameEntry, "Rename or move"),
    bind(Context::Project, "d", TrashEntry, "Move to the trash"),
    bind(Context::Project, "y", CopyPath, "Copy the path"),

    bind(Context::Changes, "o, enter", OpenRow, "Show the file's diff"),
    bind(Context::Changes, "O", OpenFile, "Open the file"),
    bind(Context::Changes, "x, space", ToggleStaged, "Stage or unstage"),
    bind(Context::Changes, "X", StageAll, "Stage everything"),
    bind(Context::Changes, "U", UnstageAll, "Unstage everything"),
    bind(Context::Changes, "d", RestoreFile, "Discard the file's changes"),
    bind(Context::Changes, "i, c", FocusCommitMessage, "Write a commit message"),
    bind(Context::Changes, "P", Push, "Push"),
    bind(Context::Changes, "p", Pull, "Pull"),
    bind(Context::Changes, "f", Fetch, "Fetch"),
    bind(Context::Changes, "tab, shift-tab", SwitchGitTab, "Go to the history"),

    bind(Context::CommitMessage, "enter", Commit, "Commit"),
    bind(Context::CommitMessage, "alt-enter, shift-enter, ctrl-j", InsertNewline, "New line"),
    bind(Context::CommitMessage, "esc, tab", LeaveField, "Back to the changes"),

    bind(Context::Commits, "o, enter", OpenRow, "Show the commit's files, or a file's diff"),
    bind(Context::Commits, "O", OpenFile, "Open the file"),
    bind(Context::Commits, "l, right", ExpandRow, "Expand"),
    bind(Context::Commits, "h, left", CollapseRow, "Collapse"),
    bind(Context::Commits, "y", CopySha, "Copy the commit's id"),
    bind(Context::Commits, "tab, shift-tab", SwitchGitTab, "Go to the changes"),

    bind(Context::PullRequest, "o, enter", OpenRow, "Review the changed files"),
    bind(Context::PullRequest, "O", OpenOnGitHub, "Open on GitHub"),
    bind(Context::PullRequest, "c", CheckoutBranch, "Check out the branch"),
    bind(Context::PullRequest, "r", RefreshPullRequest, "Refresh"),
    bind(Context::PullRequest, "s", SyncStack, "Sync the stack"),
    bind(Context::PullRequest, "b", RebaseStack, "Rebase the stack"),
    bind(Context::PullRequest, "P", PushStack, "Push the stack"),
    bind(Context::PullRequest, "S", SubmitStack, "Create or update the stack's pull requests"),

    bind(Context::Review, "o, enter", OpenRow, "Show the file's diff"),
    bind(Context::Review, "O", OpenFile, "Open the file"),
    bind(Context::Review, "v, space", ToggleViewed, "Mark as viewed"),
    bind(Context::Review, "l, right", ExpandRow, "Expand"),
    bind(Context::Review, "h, left", CollapseRow, "Collapse, or go to the parent"),
    bind(Context::Review, "esc, q", CloseReview, "Back to the pull request"),

    bind(Context::Search, "o, enter", OpenRow, "Open the match"),
    bind(Context::Search, "i, /", FocusQuery, "Edit the search"),
    bind(Context::Search, "l, right", ExpandRow, "Expand"),
    bind(Context::Search, "h, left", CollapseRow, "Collapse, or go to the file"),
    bind(Context::Search, "alt-c", ToggleSearch(Toggle::CaseSensitive), "Match case"),
    bind(Context::Search, "alt-w", ToggleSearch(Toggle::WholeWord), "Match whole words"),
    bind(Context::Search, "alt-r", ToggleSearch(Toggle::Regex), "Regular expression"),
    bind(Context::Search, "alt-i", ToggleSearch(Toggle::Ignored), "Include ignored files"),

    bind(Context::SearchField, "enter, esc", LeaveField, "Go to the results"),
    bind(Context::SearchField, "tab, down", NextField, "Next field"),
    bind(Context::SearchField, "shift-tab, up", PreviousField, "Previous field"),
    bind(Context::SearchField, "alt-c", ToggleSearch(Toggle::CaseSensitive), "Match case"),
    bind(Context::SearchField, "alt-w", ToggleSearch(Toggle::WholeWord), "Match whole words"),
    bind(Context::SearchField, "alt-r", ToggleSearch(Toggle::Regex), "Regular expression"),
    bind(Context::SearchField, "alt-i", ToggleSearch(Toggle::Ignored), "Include ignored files"),

    bind(Context::Terminal, "shift-pageup", ScrollTerminalUp, "Scroll back"),
    bind(Context::Terminal, "shift-pagedown", ScrollTerminalDown, "Scroll forward"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolved {
    Action(Action),
    /// The keys start a longer sequence.
    Pending,
    Nothing,
}

pub fn sequences(keys: &'static str) -> impl Iterator<Item = Vec<Key>> {
    keys.split(", ")
        .map(|sequence| sequence.split(' ').filter_map(Key::parse).collect())
}

/// Finds what the keys do, trying the contexts in order.
pub fn resolve(contexts: &[Context], keys: &[Key]) -> Resolved {
    let mut is_pending = false;
    for context in contexts {
        for binding in BINDINGS
            .iter()
            .filter(|binding| binding.context == *context)
        {
            for sequence in sequences(binding.keys) {
                if sequence == keys {
                    return Resolved::Action(binding.action);
                }
                is_pending |= sequence.starts_with(keys);
            }
        }
    }
    if is_pending {
        Resolved::Pending
    } else {
        Resolved::Nothing
    }
}

/// `docs/keys.md`, which a test keeps up to date.
pub fn to_markdown() -> String {
    let mut document = String::from(
        "# 단축키\n\n`crates/app/src/input/keymap.rs`에서 만들어요. 고치면 `script/keys`를 실행하세요.\n",
    );
    for context in Context::ALL {
        document.push_str(&format!("\n## {}\n\n", context.title()));
        for binding in BINDINGS.iter().filter(|binding| binding.context == context) {
            let keys: Vec<String> = binding
                .keys
                .split(", ")
                .map(|keys| {
                    if keys.contains('`') {
                        format!("`` {keys} ``")
                    } else {
                        format!("`{keys}`")
                    }
                })
                .collect();
            document.push_str(&format!("- {}: {}\n", keys.join(", "), binding.help));
        }
    }
    document
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(names: &str) -> Vec<Key> {
        names
            .split(' ')
            .map(|name| Key::parse(name).unwrap())
            .collect()
    }

    #[test]
    fn every_binding_can_be_typed() {
        for binding in BINDINGS {
            for (names, sequence) in binding.keys.split(", ").zip(sequences(binding.keys)) {
                assert_eq!(sequence.len(), names.split(' ').count(), "{names}");
            }
        }
    }

    #[test]
    fn no_two_bindings_of_a_context_collide() {
        for context in Context::ALL {
            let all: Vec<Vec<Key>> = BINDINGS
                .iter()
                .filter(|binding| binding.context == context)
                .flat_map(|binding| sequences(binding.keys))
                .collect();
            for (index, sequence) in all.iter().enumerate() {
                for other in all.iter().skip(index + 1) {
                    let collides = sequence.starts_with(other) || other.starts_with(sequence);
                    assert!(!collides, "{context:?}: {sequence:?} and {other:?}");
                }
            }
        }
    }

    #[test]
    fn the_nearest_context_wins() {
        let contexts = [Context::Project, Context::Panel, Context::Global];
        assert_eq!(
            resolve(&contexts, &keys("o")),
            Resolved::Action(Action::OpenRow)
        );
        assert_eq!(
            resolve(&contexts, &keys("ctrl-g")),
            Resolved::Action(Action::ShowPanel(Panel::Git))
        );
        assert_eq!(resolve(&contexts, &keys("ctrl-a")), Resolved::Pending);
        assert_eq!(resolve(&contexts, &keys("ctrl-a y")), Resolved::Nothing);
    }

    #[test]
    fn the_document_lists_every_shortcut() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/keys.md");
        if std::env::var_os("UPDATE_KEYS").is_some() {
            std::fs::write(&path, to_markdown()).unwrap();
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(current == to_markdown(), "run script/keys");
    }
}
