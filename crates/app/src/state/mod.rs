//! What the app knows and how events change it. Nothing here does IO: changes
//! that need the outside world come back as [`job::Effect`]s for the runtime.

pub mod action;
pub mod app;
pub mod changes;
pub mod chats;
pub mod comments;
pub mod commits;
pub mod event;
pub mod job;
pub mod layout;
pub mod list;
pub mod overlay;
pub mod panel;
pub mod panes;
pub mod permission;
pub mod pictures;
pub mod project;
pub mod pull_request;
pub mod root;
pub mod saved;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod text_area;
pub mod transcript;
pub mod workspaces;
