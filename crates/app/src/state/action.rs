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
    FindFile,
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

    NewWorktree,
    ArchiveWorkspace,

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
    ToggleDetails,
    CopyReply,
    Interrupt,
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

    ScrollTerminalUp,
    ScrollTerminalDown,
}
