//! Talks to the Paseo daemon: its wire format, a reconnecting client, and the
//! model of a chat's timeline.

mod client;
mod protocol;
mod request;
mod timeline;

pub mod testing;

pub use client::{Client, Config, Event, LiveItem, connect, is_listening, read_local_credential};
pub use protocol::{
    Agent, AgentStatus, DiffStat, Model, Page, Permission, PermissionAction, PermissionBehavior,
    PermissionDetail, ProjectKind, Question, QuestionOption, SelectOption, TimelinePage, Usage,
    Workspace, WorkspaceKind, WorkspaceStatus,
};
pub use request::{NewAgent, PermissionResponse, Request, WorkspaceSource};
pub use timeline::{Item, Timeline, Todo, ToolCall, ToolDetail, ToolStatus};
