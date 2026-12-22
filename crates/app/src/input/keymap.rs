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
    Editor,
    Terminal,
}

impl Context {
    pub const ALL: [Self; 16] = [
        Self::Global,
        Self::Editor,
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
            Self::Editor => "Editor",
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
    bind(Context::Global, "ctrl-a h, cmd-k cmd-left", MoveFocus(Direction::Left), "Go to the pane on the left"),
    bind(Context::Global, "ctrl-a j, cmd-k cmd-down", MoveFocus(Direction::Down), "Go to the pane below"),
    bind(Context::Global, "ctrl-a k, cmd-k cmd-up", MoveFocus(Direction::Up), "Go to the pane above"),
    bind(Context::Global, "ctrl-a l, cmd-k cmd-right", MoveFocus(Direction::Right), "Go to the pane on the right"),
    bind(Context::Global, "ctrl-a z, cmd-k z", Maximize, "Show only this pane, or bring the others back"),
    bind(Context::Global, "ctrl-a m", Minimize, "Hide this pane"),
    bind(Context::Global, "ctrl-a >", Widen, "Widen this pane"),
    bind(Context::Global, "ctrl-a <", Narrow, "Narrow this pane"),
    bind(Context::Global, "ctrl-a 1", TogglePane(Pane::Workspaces), "Show or hide the workspace list"),
    bind(Context::Global, "ctrl-a 2, cmd-alt-b", TogglePane(Pane::Chat), "Show or hide the chat"),
    bind(Context::Global, "ctrl-a 3, cmd-b", TogglePane(Pane::Panel), "Show or hide the panel"),
    bind(Context::Global, "ctrl-a 4", TogglePane(Pane::Editor), "Show or hide the editor"),
    bind(Context::Global, "ctrl-a t, ctrl-`, cmd-j", TogglePane(Pane::Terminal), "Show or hide the terminal"),
    bind(Context::Global, "ctrl-a e, cmd-E", ShowPanel(Panel::Project), "Project panel"),
    bind(Context::Global, "ctrl-a g, ctrl-G", ShowPanel(Panel::Git), "Git panel"),
    bind(Context::Global, "ctrl-a r", ShowPanel(Panel::PullRequest), "Pull request panel"),
    bind(Context::Global, "ctrl-a /, cmd-F", ShowPanel(Panel::Search), "Search the project"),
    bind(Context::Global, "ctrl-a H, cmd-H", ReplaceInProject, "Replace in the project"),
    bind(Context::Global, "cmd-0", FocusPane(Pane::Panel), "Go to the panel"),
    bind(Context::Global, "ctrl-cmd-i", FocusPane(Pane::Chat), "Go to the chat"),
    bind(Context::Global, "ctrl-a p, cmd-p", FindFile, "Find a file by name"),
    bind(Context::Global, "ctrl-a :, cmd-P, f1", FindCommand, "Run a command by name"),
    bind(Context::Global, "ctrl-a @, cmd-O", FindSymbol, "Go to a symbol in the file"),
    bind(Context::Global, "ctrl-a #, cmd-t", FindWorkspaceSymbol, "Go to a symbol in the project"),
    bind(Context::Global, "ctrl-a !, cmd-M", ShowProblems, "Problems in the open files"),
    bind(Context::Global, "ctrl-a o, cmd-o", PickWorkspace, "Open another workspace"),
    bind(Context::Global, "ctrl-a n, cmd-alt-n", NewChat, "New chat"),
    bind(Context::Global, "ctrl-a N, cmd-N", NewWorkspace, "New workspace"),
    bind(Context::Global, "ctrl-a X, shift-cmd-backspace", ArchiveWorkspace, "Archive the workspace"),
    bind(Context::Global, "ctrl-a u", UndoArchive, "Bring back the workspace archived last"),
    bind(Context::Global, "cmd-n", NewFile, "New file"),
    bind(Context::Global, "cmd-s", Edit("save"), "Save"),
    bind(Context::Global, "cmd-S", SaveAs, "Save under another name"),
    bind(Context::Global, "cmd-alt-s, cmd-k s", Edit("save_all"), "Save all files"),
    bind(Context::Global, "cmd-w", Edit("close_tab"), "Close the file"),
    bind(Context::Global, "cmd-alt-t", Edit("close_other_tabs"), "Close the other files"),
    bind(Context::Global, "cmd-k cmd-w", Edit("close_all_tabs"), "Close all files"),
    bind(Context::Global, "cmd-k u", Edit("close_saved_tabs"), "Close the saved files"),
    bind(Context::Global, "cmd-T", Edit("reopen_tab"), "Reopen the file closed last"),
    bind(Context::Global, "cmd-}, cmd-alt-right", Edit("next_tab"), "Next file"),
    bind(Context::Global, "cmd-{, cmd-alt-left", Edit("previous_tab"), "Previous file"),
    bind(Context::Global, "ctrl-tab, ctrl-shift-tab", Edit("last_used_tab"), "Go back to the file shown before"),
    bind(Context::Global, "cmd-\\", Edit("split_right"), "Split the editor to the right"),
    bind(Context::Global, "cmd-k cmd-\\", Edit("split_down"), "Split the editor downwards"),
    bind(Context::Global, "cmd-,", OpenSettings, "Open the settings"),
    bind(Context::Global, "ctrl-a c", AddComment, "Comment on the selected lines"),
    bind(Context::Global, "ctrl-a enter", SendComments, "Put the comments in the chat input"),
    bind(Context::Global, "ctrl-a C", DiscardComments, "Discard the comments"),
    bind(Context::Global, "ctrl-a ?, cmd-k cmd-s", ShowHelp, "Show these shortcuts"),
    bind(Context::Global, "ctrl-a q, cmd-W", Quit, "Quit"),
    bind(Context::Global, "ctrl-a ctrl-a", PassThrough, "Send ctrl-a to the editor or terminal"),

    bind(Context::Editor, "f12", Edit("go_to_definition"), "Go to the definition"),
    bind(Context::Editor, "cmd-k f12", Edit("open_definition_to_the_side"), "Open the definition to the side"),
    bind(Context::Editor, "cmd-f12", Edit("go_to_implementation"), "Go to the implementation"),
    bind(Context::Editor, "cmd-k t", Edit("go_to_type_definition"), "Go to the type definition"),
    bind(Context::Editor, "shift-f12, alt-shift-f12", Edit("find_references"), "Find the references"),
    bind(Context::Editor, "f2", Edit("rename_symbol"), "Rename the symbol"),
    bind(Context::Editor, "cmd-.", Edit("quick_fix"), "Quick fix"),
    bind(Context::Editor, "alt-O", Edit("organize_imports"), "Organize the imports"),
    bind(Context::Editor, "alt-F", Edit("format_document"), "Format the file"),
    bind(Context::Editor, "cmd-k cmd-f", Edit("format_selection"), "Format the selection"),
    bind(Context::Editor, "cmd-k cmd-i", Edit("show_hover"), "Show the type and documentation"),
    bind(Context::Editor, "shift-cmd-space", Edit("show_signature"), "Show the parameters"),
    bind(Context::Editor, "ctrl-space, cmd-i", Edit("suggest"), "Suggest completions"),
    bind(Context::Editor, "f8", Edit("next_problem"), "Next problem"),
    bind(Context::Editor, "shift-f8", Edit("previous_problem"), "Previous problem"),
    bind(Context::Editor, "alt-f5", Edit("next_change"), "Next change"),
    bind(Context::Editor, "alt-shift-f5", Edit("previous_change"), "Previous change"),
    bind(Context::Editor, "cmd-k g", GoToLine, "Go to a line"),
    bind(Context::Editor, "ctrl--", Edit("go_back"), "Go back"),
    bind(Context::Editor, "ctrl-_", Edit("go_forward"), "Go forward"),
    bind(Context::Editor, "cmd-|", Edit("go_to_bracket"), "Go to the matching bracket"),
    bind(Context::Editor, "cmd-f", Edit("find"), "Find"),
    bind(Context::Editor, "cmd-g, f3", Edit("find_next"), "Find the next"),
    bind(Context::Editor, "cmd-G, shift-f3", Edit("find_previous"), "Find the previous"),
    bind(Context::Editor, "cmd-alt-f", Edit("replace"), "Replace"),
    bind(Context::Editor, "cmd-d", Edit("add_next_occurrence"), "Select the word, then also its next occurrence"),
    bind(Context::Editor, "cmd-L, cmd-f2", Edit("select_all_occurrences"), "Select every occurrence"),
    bind(Context::Editor, "cmd-alt-down", Edit("add_cursor_below"), "Add a cursor below"),
    bind(Context::Editor, "cmd-alt-up", Edit("add_cursor_above"), "Add a cursor above"),
    bind(Context::Editor, "ctrl-shift-cmd-right", Edit("expand_selection"), "Expand the selection"),
    bind(Context::Editor, "ctrl-shift-cmd-left", Edit("shrink_selection"), "Shrink the selection"),
    bind(Context::Editor, "cmd-a", Edit("select_all"), "Select everything"),
    bind(Context::Editor, "cmd-l", Edit("select_line"), "Select the line"),
    bind(Context::Editor, "cmd-c", Edit("copy"), "Copy the selection or line"),
    bind(Context::Editor, "cmd-x", Edit("cut"), "Cut the selection or line"),
    bind(Context::Editor, "cmd-z", Edit("undo"), "Undo"),
    bind(Context::Editor, "cmd-Z, cmd-y", Edit("redo"), "Redo"),
    bind(Context::Editor, "cmd-/, cmd-k cmd-c, cmd-k cmd-u", Edit("toggle_comment"), "Comment or uncomment"),
    bind(Context::Editor, "alt-down", Edit("move_line_down"), "Move the line down"),
    bind(Context::Editor, "alt-up", Edit("move_line_up"), "Move the line up"),
    bind(Context::Editor, "alt-shift-down", Edit("copy_line_down"), "Copy the line down"),
    bind(Context::Editor, "alt-shift-up", Edit("copy_line_up"), "Copy the line up"),
    bind(Context::Editor, "cmd-K", Edit("delete_line"), "Delete the line"),
    bind(Context::Editor, "cmd-enter", Edit("insert_line_below"), "New line below"),
    bind(Context::Editor, "cmd-shift-enter", Edit("insert_line_above"), "New line above"),
    bind(Context::Editor, "cmd-]", Edit("indent"), "Indent"),
    bind(Context::Editor, "cmd-[", Edit("outdent"), "Outdent"),
    bind(Context::Editor, "cmd-k cmd-x", Edit("trim_trailing_whitespace"), "Trim trailing whitespace"),
    bind(Context::Editor, "cmd-alt-[", Edit("fold"), "Fold"),
    bind(Context::Editor, "cmd-alt-]", Edit("unfold"), "Unfold"),
    bind(Context::Editor, "cmd-k cmd-l", Edit("toggle_fold"), "Fold or unfold"),
    bind(Context::Editor, "cmd-k cmd-0", Edit("fold_all"), "Fold everything"),
    bind(Context::Editor, "cmd-k cmd-j", Edit("unfold_all"), "Unfold everything"),
    bind(Context::Editor, "alt-z", Edit("toggle_word_wrap"), "Wrap long lines or not"),
    bind(Context::Editor, "cmd-k enter", Edit("keep_tab"), "Keep the previewed file open"),
    bind(Context::Editor, "cmd-alt-c, cmd-k p", Edit("copy_path"), "Copy the file's path"),
    bind(Context::Editor, "cmd-alt-C", Edit("copy_relative_path"), "Copy the file's path in the project"),
    bind(Context::Editor, "cmd-alt-r, cmd-k r", Edit("reveal_in_finder"), "Show the file in Finder"),

    bind(Context::Workspaces, "o, enter", OpenRow, "Open the workspace, or fold the project"),
    bind(Context::Workspaces, "n", NewWorkspaceHere, "New workspace in this project"),
    bind(Context::Workspaces, "x", ArchiveWorkspace, "Archive the workspace"),
    bind(Context::Workspaces, "u, cmd-z", UndoArchive, "Bring back the workspace archived last"),

    bind(Context::History, "i, enter", FocusComposer, "Write a message"),
    bind(Context::History, "tab", NextChat, "Next chat"),
    bind(Context::History, "shift-tab", PreviousChat, "Previous chat"),
    bind(Context::History, "n", NewChat, "New chat"),
    bind(Context::History, "x", ArchiveChat, "Archive the chat"),
    bind(Context::History, "m", PickModel, "Choose the model"),
    bind(Context::History, "t", PickThinking, "Choose how much it thinks"),
    bind(Context::History, "p", PickMode, "Choose the permission mode"),
    bind(Context::History, "e", CycleDetail, "Show more of the work: steps, then output"),
    bind(Context::History, "y", CopyReply, "Copy the last reply"),
    bind(Context::History, "cmd-c", CopySelection, "Copy the selection"),
    bind(Context::History, "ctrl-c", Interrupt, "Stop the agent"),
    bind(Context::History, "esc", StopOrLeave, "Stop the agent while it works"),

    bind(Context::Composer, "enter, cmd-enter", SendMessage, "Send"),
    bind(Context::Composer, "alt-enter, shift-enter, ctrl-j", InsertNewline, "New line"),
    bind(Context::Composer, "shift-tab", CycleMode, "Next permission mode"),
    bind(Context::Composer, "tab", AnswerRequest, "Answer the permission request"),
    bind(Context::Composer, "esc", StopOrLeave, "Stop the agent while it works, or back to the history"),
    bind(Context::Composer, "cmd-c", CopySelection, "Copy the selection"),
    bind(Context::Composer, "ctrl-c", Interrupt, "Stop the agent"),

    bind(Context::Permission, "enter", ConfirmChoice, "Answer"),
    bind(Context::Permission, "space", ToggleChoice, "Select one of several"),
    bind(Context::Permission, "tab, l", NextQuestion, "Next question"),
    bind(Context::Permission, "shift-tab, h", PreviousQuestion, "Previous question"),
    bind(Context::Permission, "esc", FocusHistory, "Back to the history"),
    bind(Context::Permission, "ctrl-c", Interrupt, "Stop the agent"),

    bind(Context::Panel, "ctrl-p", ShowPanel(Panel::Project), "Project panel"),
    bind(Context::Panel, "ctrl-g", ShowPanel(Panel::Git), "Git panel"),

    bind(Context::Project, "o, enter, cmd-down", OpenRow, "Open the file, or fold the directory"),
    bind(Context::Project, "space", PreviewRow, "Preview the file"),
    bind(Context::Project, "l, right", ExpandRow, "Expand"),
    bind(Context::Project, "h, left", CollapseRow, "Collapse, or go to the parent"),
    bind(Context::Project, "a", CreateEntry, "New file, or directory with a / at the end"),
    bind(Context::Project, "r, f2", RenameEntry, "Rename or move"),
    bind(Context::Project, "d, cmd-backspace", TrashEntry, "Move to the trash"),
    bind(Context::Project, "y, cmd-alt-c, cmd-alt-C", CopyPath, "Copy the path"),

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

    bind(Context::CommitMessage, "enter, cmd-enter", Commit, "Commit"),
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
    bind(Context::Search, "r", ReplaceSelected, "Replace in the line or file"),
    bind(Context::Search, "R, cmd-alt-enter", ReplaceAll, "Replace in every file found"),
    bind(Context::Search, "l, right", ExpandRow, "Expand"),
    bind(Context::Search, "h, left", CollapseRow, "Collapse, or go to the file"),
    bind(Context::Search, "alt-c, cmd-alt-c", ToggleSearch(Toggle::CaseSensitive), "Match case"),
    bind(Context::Search, "alt-w, cmd-alt-w", ToggleSearch(Toggle::WholeWord), "Match whole words"),
    bind(Context::Search, "alt-r, cmd-alt-r", ToggleSearch(Toggle::Regex), "Regular expression"),
    bind(Context::Search, "alt-i", ToggleSearch(Toggle::Ignored), "Include ignored files"),

    bind(Context::SearchField, "enter, esc", LeaveField, "Go to the results"),
    bind(Context::SearchField, "cmd-alt-enter", ReplaceAll, "Replace in every file found"),
    bind(Context::SearchField, "tab, down", NextField, "Next field"),
    bind(Context::SearchField, "shift-tab, up", PreviousField, "Previous field"),
    bind(Context::SearchField, "alt-c, cmd-alt-c", ToggleSearch(Toggle::CaseSensitive), "Match case"),
    bind(Context::SearchField, "alt-w, cmd-alt-w", ToggleSearch(Toggle::WholeWord), "Match whole words"),
    bind(Context::SearchField, "alt-r, cmd-alt-r", ToggleSearch(Toggle::Regex), "Regular expression"),
    bind(Context::SearchField, "alt-i", ToggleSearch(Toggle::Ignored), "Include ignored files"),

    bind(Context::Terminal, "cmd-k", ClearTerminal, "Clear"),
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
