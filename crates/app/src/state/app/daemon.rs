use zaseo_paseo::{Event as PaseoEvent, Request};

use super::super::chats::ChatId;
use super::super::job::Effect;
use super::{App, Connection};

impl App {
    pub(super) fn ask_daemon(&mut self, request: Request) {
        self.effects.push(Effect::Paseo(request));
    }

    pub(super) fn hear_daemon(&mut self, event: PaseoEvent) {
        match event {
            PaseoEvent::Connected => {
                self.connection = Connection::Connected;
                self.ask_daemon(Request::FetchWorkspaces { cursor: None });
                self.ask_daemon(Request::FetchAgents { cursor: None });
            }
            PaseoEvent::Disconnected { reason } => {
                self.connection = Connection::Lost(reason);
                // The answer that a chat waits for won't come anymore.
                self.chats.cancel_start();
            }
            PaseoEvent::Workspaces(page) => {
                let cursor = page.next_cursor.clone();
                if self.workspaces.apply_page(page) {
                    self.find_workspace();
                } else {
                    self.ask_daemon(Request::FetchWorkspaces { cursor });
                }
            }
            PaseoEvent::WorkspaceChanged(workspace) => {
                self.workspaces.upsert(*workspace);
                self.find_workspace();
            }
            PaseoEvent::WorkspaceCreated(workspace) => self.enter_new_workspace(*workspace),
            PaseoEvent::WorkspaceRemoved(id) => self.remove_workspace(&id),
            PaseoEvent::WorkspaceArchived(id) => self.report_archived(&id),
            PaseoEvent::ArchiveUndone(id) => self.return_to_workspace(&id),
            PaseoEvent::Agents(page) => {
                let cursor = page.next_cursor.clone();
                if self.chats.apply_page(page) {
                    self.enter_chat();
                } else {
                    self.ask_daemon(Request::FetchAgents { cursor });
                }
            }
            PaseoEvent::AgentChanged(agent) => {
                let before = self.shown_chat();
                self.chats.upsert(*agent);
                self.follow_shown_chat(&before);
            }
            PaseoEvent::AgentRemoved(id) => {
                let before = self.shown_chat();
                self.chats.remove(&id);
                self.follow_shown_chat(&before);
            }
            PaseoEvent::AgentCreated { agent_id } => self.greet_new_chat(&agent_id),
            PaseoEvent::Models { provider, models } => self.chats.set_models(provider, models),
            other => self.hear_timeline(other),
        }
    }

    fn hear_timeline(&mut self, event: PaseoEvent) {
        match event {
            PaseoEvent::Timeline(page) => {
                let agent_id = page.agent_id.clone();
                if self.chats.timeline_mut(&agent_id).apply_page(&page) > 0 {
                    self.chats.finish_loading_older(&agent_id);
                }
                if let Some(error) = page.error {
                    self.complain(error);
                }
            }
            PaseoEvent::TimelineReplaced { agent_id } => {
                if self.shown_chat() == ChatId::Agent(agent_id.clone()) {
                    self.ask_daemon(Request::FetchTimelineTail { agent_id });
                }
            }
            PaseoEvent::Live(live) => {
                let agent_id = live.agent_id.clone();
                self.chats.timeline_mut(&agent_id).apply(&live);
            }
            PaseoEvent::RequestFailed { message } => {
                self.chats.cancel_start();
                self.complain(message);
            }
            _ => {}
        }
    }

    /// Matches the directory with its workspace once the list has arrived.
    fn find_workspace(&mut self) {
        if self.workspaces.active().is_some() {
            return;
        }
        let directory = self.root_path.display().to_string();
        let here = self.workspaces.for_directory(&directory);
        // A chosen directory stays, unless it was that of a workspace now gone.
        let is_free = !self.is_root_chosen || self.workspaces.is_active_gone();
        let fallback = self.workspaces.first().filter(|_| is_free);
        if let Some(workspace) = here.or(fallback).cloned() {
            self.activate_workspace(&workspace);
        }
    }
}
