use zaseo_paseo::{Item, Request};

use super::super::action::Action;
use super::super::chats::{ChatId, Starting};
use super::super::job::Effect;
use super::super::overlay::{
    Confirm, Confirmed, Overlay, Picked, Picker, PickerItem, Prompt, Purpose,
};
use super::super::panes::Focus;
use super::super::permission::Confirmed as FormConfirmed;
use super::super::text_area::TextArea;
use super::App;
use crate::input::motion::Motion;

/// How close to the top the view gets before older messages load.
const LOAD_OLDER_WITHIN: usize = 20;

impl App {
    pub(super) fn run_chat_action(&mut self, action: Action) -> bool {
        match action {
            Action::FocusComposer => self.panes.focus_on(Focus::Composer),
            Action::FocusHistory => self.panes.focus_on(Focus::History),
            Action::NextChat => self.show_neighbor_chat(true),
            Action::PreviousChat => self.show_neighbor_chat(false),
            Action::CopySelection => self.copy_selected(),
            Action::NewChat => self.show_new_chat(),
            Action::ArchiveChat => self.ask_to_archive_chat(),
            Action::PickModel => self.pick_model(),
            Action::PickThinking => self.pick_thinking(),
            Action::PickMode => self.pick_mode(),
            Action::CycleMode => self.cycle_mode(),
            Action::CycleDetail => {
                self.chats.show_next_detail();
                self.hold_history();
            }
            Action::CopyReply => self.copy_reply(),
            Action::Interrupt => self.interrupt(),
            Action::StopOrLeave => self.stop_or_leave(),
            Action::SendMessage => self.send_message(),
            Action::AnswerRequest => self.chats.is_request_picked = self.chats.form.is_some(),
            _ => return self.run_permission_action(action),
        }
        true
    }

    fn run_permission_action(&mut self, action: Action) -> bool {
        let Some(form) = &mut self.chats.form else {
            return matches!(
                action,
                Action::ConfirmChoice
                    | Action::ToggleChoice
                    | Action::NextQuestion
                    | Action::PreviousQuestion
            );
        };
        let confirmed = match action {
            Action::ConfirmChoice => Some(form.confirm()),
            Action::ToggleChoice => form.toggle(),
            Action::NextQuestion | Action::PreviousQuestion => {
                form.move_question(action == Action::NextQuestion);
                None
            }
            _ => return false,
        };
        if let Some(confirmed) = confirmed {
            self.continue_form(confirmed);
        }
        true
    }

    fn continue_form(&mut self, confirmed: FormConfirmed) {
        match confirmed {
            FormConfirmed::Continue => {}
            FormConfirmed::TypeAnswer => {
                let question = self.chats.form.as_ref().and_then(|form| form.question());
                let title = question.map_or_else(
                    || "Answer".to_string(),
                    |(_, question)| question.question.clone(),
                );
                self.overlay = Some(Overlay::Prompt(Prompt {
                    title,
                    text: TextArea::default(),
                    takes_lines: true,
                    purpose: Purpose::Answer,
                }));
            }
            FormConfirmed::Respond(response) => {
                let Some(form) = self.chats.form.take() else {
                    return;
                };
                let permission_id = form.permission.id;
                // Answered here, so it doesn't come back until the daemon says so.
                if let Some(agent) = self.chats.agent_mut(&form.agent_id) {
                    agent
                        .pending_permissions
                        .retain(|pending| pending.id != permission_id);
                }
                self.ask_daemon(Request::Respond {
                    agent_id: form.agent_id,
                    permission_id,
                    response,
                });
            }
        }
    }

    pub(super) fn type_answer(&mut self, text: String) {
        if let Some(form) = &mut self.chats.form {
            let confirmed = form.type_answer(text);
            self.continue_form(confirmed);
        }
    }

    pub(super) fn move_choice(&mut self, motion: Motion, count: Option<usize>) {
        if let Some(form) = &mut self.chats.form {
            let (is_down, steps) = match motion {
                Motion::Down => (true, count.unwrap_or(1)),
                Motion::Up => (false, count.unwrap_or(1)),
                Motion::HalfPageDown | Motion::PageDown | Motion::Last => (true, usize::MAX),
                Motion::HalfPageUp | Motion::PageUp | Motion::First => (false, usize::MAX),
            };
            form.move_choice(is_down, steps);
        }
    }

    pub(super) fn has_draft(&self) -> bool {
        let draft = self.chats.draft(&self.shown_chat());
        draft.is_some_and(|draft| !draft.is_blank())
    }

    fn active_workspace_id(&self) -> Option<String> {
        Some(self.workspaces.active()?.id.clone())
    }

    /// Loads the shown chat and follows it live.
    pub(super) fn enter_chat(&mut self) {
        let chat = self.shown_chat();
        let provider = self.chats.provider(&chat).to_string();
        if self.chats.models(&provider).is_none() {
            self.ask_daemon(Request::FetchModels { provider });
        }
        let ChatId::Agent(agent_id) = chat else {
            return;
        };
        self.ask_daemon(Request::WatchTimelines {
            agent_ids: vec![agent_id.clone()],
        });
        self.ask_daemon(Request::FetchTimelineTail {
            agent_id: agent_id.clone(),
        });
        self.clear_attention(&agent_id);
    }

    fn clear_attention(&mut self, agent_id: &str) {
        if let Some(agent) = self.chats.agent_mut(agent_id)
            && agent.requires_attention
        {
            agent.requires_attention = false;
            self.ask_daemon(Request::ClearAttention {
                agent_id: agent_id.to_string(),
            });
        }
    }

    /// The shown chat can change without a key press: one was created,
    /// archived, or asks for attention while it is being read.
    pub(super) fn follow_shown_chat(&mut self, before: &ChatId) {
        let chat = self.shown_chat();
        if chat != *before {
            self.enter_chat();
        } else if let ChatId::Agent(agent_id) = chat {
            self.clear_attention(&agent_id);
        }
    }

    pub(super) fn show_chat(&mut self, chat: ChatId) {
        if let Some(workspace_id) = self.active_workspace_id() {
            self.new_workspace = None;
            self.chats.show(&workspace_id, chat);
            self.enter_chat();
        }
    }

    fn show_neighbor_chat(&mut self, is_next: bool) {
        if self.leave_new_workspace() {
            return;
        }
        let neighbor = self
            .active_workspace_id()
            .and_then(|workspace_id| self.chats.neighbor(&workspace_id, is_next));
        if let Some(chat) = neighbor {
            self.show_chat(chat);
        }
    }

    fn show_new_chat(&mut self) {
        if let Some(workspace_id) = self.active_workspace_id() {
            self.show_chat(ChatId::New { workspace_id });
        }
        self.panes.focus_on(Focus::Composer);
    }

    fn ask_to_archive_chat(&mut self) {
        let ChatId::Agent(agent_id) = self.shown_chat() else {
            return;
        };
        let label = self.chats.agent(&agent_id).map(|agent| agent.label());
        self.overlay = Some(Overlay::Confirm(Confirm {
            question: format!("Archive “{}”?", label.unwrap_or_default()),
            confirmed: Confirmed::ArchiveChat(agent_id),
        }));
    }

    fn interrupt(&mut self) {
        let chat = self.shown_chat();
        if !self.chats.is_running(&chat) {
            return;
        }
        if let ChatId::Agent(agent_id) = chat {
            self.ask_daemon(Request::Interrupt { agent_id });
            self.say("Stopping the agent");
        }
    }

    /// An agent that waits for an answer goes on waiting, as its request would
    /// be lost.
    fn stop_or_leave(&mut self) {
        if self.leave_new_workspace() {
            return;
        }
        if self.chats.can_stop(&self.shown_chat()) {
            self.interrupt();
        } else {
            self.panes.focus_on(Focus::History);
        }
    }

    fn send_message(&mut self) {
        let chat = self.shown_chat();
        let text = self.chats.draft_mut(&chat).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        if self.connection != super::Connection::Connected {
            self.complain("Not connected to Paseo");
            return;
        }
        if chat != ChatId::NewWorkspace && self.workspaces.is_active_gone() {
            self.complain("No workspace is open · ctrl-a N makes one");
            return;
        }
        match chat.clone() {
            ChatId::Agent(agent_id) => {
                self.chats.draft_mut(&chat).take();
                self.send_to(agent_id, text);
            }
            ChatId::New { workspace_id } => {
                if !self.chats.start(chat.clone(), text) {
                    self.complain("Another chat is still starting");
                    return;
                }
                self.chats.draft_mut(&chat).take();
                let directory = self.root_path.display().to_string();
                let agent = self.chats.new_agent(workspace_id, directory);
                self.ask_daemon(Request::CreateAgent(agent));
            }
            ChatId::NewWorkspace => self.create_workspace(text),
        }
        self.chats.scroll_mut(&chat).to_end();
    }

    fn send_to(&mut self, agent_id: String, text: String) {
        self.sent_messages += 1;
        let message_id = format!("zaseo-{}-{}", self.session_id, self.sent_messages);
        self.chats
            .timeline_mut(&agent_id)
            .push_sent_message(message_id.clone(), text.clone());
        self.ask_daemon(Request::SendMessage {
            agent_id,
            text,
            message_id,
        });
    }

    /// Sends the first message of a chat this app started.
    pub(super) fn greet_new_chat(&mut self, agent_id: &str) {
        let Some(Starting { chat, message }) = self.chats.take_started() else {
            return;
        };
        let created = ChatId::Agent(agent_id.to_string());
        self.chats.move_draft(&chat, &created);
        if let ChatId::New { workspace_id } = chat {
            self.chats.show(&workspace_id, created);
        }
        self.send_to(agent_id.to_string(), message);
        self.enter_chat();
    }

    /// Leaves what shows where it is while something opens or closes.
    pub(super) fn hold_history(&mut self) {
        let chat = self.shown_chat();
        self.chats.scroll_mut(&chat).hold();
    }

    /// Loads older messages when the ones here don't fill the view, which
    /// folding makes likely.
    pub(super) fn fill_history(&mut self) {
        let is_connected = self.connection == super::Connection::Connected;
        if is_connected && self.areas().chat.is_some() {
            let chat = self.shown_chat();
            if self.chats.scroll_mut(&chat).is_filled() {
                return;
            }
            self.load_older(chat);
        }
    }

    pub(super) fn scroll_history(&mut self, motion: Motion, count: Option<usize>) {
        let chat = self.shown_chat();
        let scroll = self.chats.scroll_mut(&chat);
        scroll.apply(motion, count);
        if scroll.top() < LOAD_OLDER_WITHIN {
            self.load_older(chat);
        }
    }

    fn load_older(&mut self, chat: ChatId) {
        if let ChatId::Agent(agent_id) = chat
            && let Some((epoch, seq)) = self.chats.begin_loading_older(&agent_id)
        {
            self.ask_daemon(Request::FetchTimelineBefore {
                agent_id,
                epoch,
                seq,
            });
        }
    }

    fn copy_reply(&mut self) {
        let ChatId::Agent(agent_id) = self.shown_chat() else {
            return;
        };
        let items = self
            .chats
            .timeline(&agent_id)
            .map(|timeline| timeline.items.as_slice());
        let reply = items
            .unwrap_or_default()
            .iter()
            .rev()
            .find_map(|item| match item {
                Item::Assistant { text, .. } => Some(text.clone()),
                _ => None,
            });
        if let Some(reply) = reply {
            self.effects.push(Effect::Copy(reply));
            self.say("Copied the last reply");
        }
    }

    fn pick_model(&mut self) {
        let chat = self.shown_chat();
        let current = self.chats.model(&chat).map(|model| model.id.clone());
        let provider = self.chats.provider(&chat);
        let Some(models) = self.chats.models(provider) else {
            self.complain("The models haven't loaded yet");
            return;
        };
        let items = models
            .iter()
            .map(|model| {
                PickerItem::new(&model.label, Picked::Model(model.id.clone()))
                    .described(model.description.as_deref().unwrap_or_default())
                    .current(current.as_ref() == Some(&model.id))
            })
            .collect();
        self.overlay = Some(Overlay::Picker(Picker::new("Model", items)));
    }

    fn pick_thinking(&mut self) {
        let chat = self.shown_chat();
        let current = self.chats.thinking(&chat).map(|option| option.id.clone());
        let options = self.chats.thinking_options(&chat);
        if options.is_empty() {
            self.complain("This model has no thinking levels");
            return;
        }
        let items = options
            .iter()
            .map(|option| {
                PickerItem::new(&option.label, Picked::Thinking(option.id.clone()))
                    .current(current.as_ref() == Some(&option.id))
            })
            .collect();
        self.overlay = Some(Overlay::Picker(Picker::new("Thinking", items)));
    }

    fn pick_mode(&mut self) {
        let chat = self.shown_chat();
        let current = self.chats.mode(&chat).map(|mode| mode.id.clone());
        let items: Vec<PickerItem> = self
            .chats
            .modes(&chat)
            .iter()
            .map(|mode| {
                PickerItem::new(&mode.label, Picked::Mode(mode.id.clone()))
                    .current(current.as_ref() == Some(&mode.id))
            })
            .collect();
        if items.is_empty() {
            self.complain("No permission modes to choose from yet");
            return;
        }
        self.overlay = Some(Overlay::Picker(Picker::new("Permission mode", items)));
    }

    fn cycle_mode(&mut self) {
        let chat = self.shown_chat();
        let current = self.chats.mode(&chat).map(|mode| mode.id.clone());
        let modes = self.chats.modes(&chat);
        let index = modes
            .iter()
            .position(|mode| Some(&mode.id) == current.as_ref())
            .map_or(0, |index| index + 1);
        let next = modes.iter().cycle().nth(index).map(|mode| mode.id.clone());
        if let Some(mode) = next {
            self.set_mode(mode);
        }
    }

    pub(super) fn set_model(&mut self, model_id: String) {
        self.chats.settings.model = Some(model_id.clone());
        self.effects.push(Effect::SaveState);
        if let ChatId::Agent(agent_id) = self.shown_chat() {
            self.ask_daemon(Request::SetModel { agent_id, model_id });
        }
    }

    pub(super) fn set_thinking(&mut self, option_id: String) {
        self.chats.settings.thinking = Some(option_id.clone());
        self.effects.push(Effect::SaveState);
        if let ChatId::Agent(agent_id) = self.shown_chat() {
            self.ask_daemon(Request::SetThinking {
                agent_id,
                option_id,
            });
        }
    }

    pub(super) fn set_mode(&mut self, mode_id: String) {
        self.chats.settings.mode = Some(mode_id.clone());
        self.effects.push(Effect::SaveState);
        if let ChatId::Agent(agent_id) = self.shown_chat() {
            self.ask_daemon(Request::SetMode { agent_id, mode_id });
        }
    }
}
