use super::panel::Panel;
use super::panes::{Direction, Pane};
use super::search::Toggle;

/// Something a shortcut does. `input::keymap` says which keys do it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    MoveFocus(Direction),
    Maximize,
    Minimize,
    Widen,
    Narrow,
    TogglePane(Pane),
    ShowPanel(Panel),
    FocusPane(Pane),
    FindFile,
    FindCommand,
    FindSymbol,
    FindWorkspaceSymbol,
    GoToLine,
    ShowProblems,
    PickWorkspace,
    NewFile,
    SaveAs,
    OpenSettings,
    /// A function of `nvim/lua/zaseo/commands.lua`.
    Edit(&'static str),
    AddComment,
    SendComments,
    DiscardComments,
    ShowHelp,
    Quit,
    PassThrough,

    /// What Enter does on the selected row of whichever list is focused.
    OpenRow,
    PreviewRow,
    ExpandRow,
    CollapseRow,
    OpenFile,
    InsertNewline,
    LeaveField,

    NewWorkspace,
    /// In the project of the selected row.
    NewWorkspaceHere,
    /// The selected one in the list, and the open one elsewhere.
    ArchiveWorkspace,
    UndoArchive,

    FocusComposer,
    FocusHistory,
    NextChat,
    PreviousChat,
    NewChat,
    ArchiveChat,
    PickModel,
    PickThinking,
    PickMode,
    CycleMode,
    CycleDetail,
    CopyReply,
    CopySelection,
    Interrupt,
    /// Stops the agent if it works, and else goes back to the history.
    StopOrLeave,
    SendMessage,
    AnswerRequest,
    ConfirmChoice,
    ToggleChoice,
    NextQuestion,
    PreviousQuestion,

    CreateEntry,
    RenameEntry,
    TrashEntry,
    CopyPath,

    ToggleStaged,
    StageAll,
    UnstageAll,
    RestoreFile,
    FocusCommitMessage,
    Commit,
    Push,
    Pull,
    Fetch,
    SwitchGitTab,
    CopySha,

    OpenOnGitHub,
    CheckoutBranch,
    RefreshPullRequest,
    SyncStack,
    RebaseStack,
    PushStack,
    SubmitStack,
    ToggleViewed,
    CloseReview,

    FocusQuery,
    NextField,
    PreviousField,
    ToggleSearch(Toggle),
    ReplaceInProject,
    ReplaceSelected,
    ReplaceAll,

    ScrollTerminalUp,
    ScrollTerminalDown,
    ClearTerminal,
}

impl Action {
    /// Whether it makes no sense away from its key, such as in the list of
    /// commands.
    pub fn is_only_a_key(self) -> bool {
        matches!(
            self,
            Self::PassThrough
                | Self::FindCommand
                | Self::OpenRow
                | Self::ExpandRow
                | Self::CollapseRow
                | Self::InsertNewline
                | Self::LeaveField
                | Self::StopOrLeave
                | Self::NextField
                | Self::PreviousField
        )
    }
}
