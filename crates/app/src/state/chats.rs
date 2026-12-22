use std::collections::{HashMap, HashSet};

use ratatui::layout::Rect;
use zaseo_paseo::{Agent, Model, NewAgent, Page, SelectOption, Timeline};

use super::permission::PermissionForm;
use super::scroll::Scroll;
use super::selection::{Selection, ShownText};
use super::text_area::TextArea;
use super::transcript::Detail;

const DEFAULT_PROVIDER: &str = "claude";

/// Which chat of a workspace shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChatId {
    Agent(String),
    /// A chat that starts with its first message.
    New {
        workspace_id: String,
    },
    /// The first chat of a workspace that is made with its first message.
    NewWorkspace,
}

impl ChatId {
    pub fn agent_id(&self) -> Option<&str> {
        match self {
            Self::Agent(id) => Some(id),
            Self::New { .. } | Self::NewWorkspace => None,
        }
    }
}

/// How the next new chat runs, taken from the last choices.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatSettings {
    pub provider: String,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub mode: Option<String>,
}

impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            provider: DEFAULT_PROVIDER.to_string(),
            model: None,
            thinking: None,
            mode: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starting {
    pub chat: ChatId,
    pub message: String,
}

/// Where the last draw put the text of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownInput {
    pub area: Rect,
    pub first_row: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Chats {
    agents: Vec<Agent>,
    incoming: Vec<Agent>,
    timelines: HashMap<String, Timeline>,
    /// The chat last shown in each workspace.
    shown: HashMap<String, ChatId>,
    drafts: HashMap<ChatId, TextArea>,
    scrolls: HashMap<ChatId, Scroll>,
    models: HashMap<String, Vec<Model>>,
    loading_older: HashSet<String>,
    starting: Option<Starting>,
    pub form: Option<PermissionForm>,
    /// The user turned to the request, so the keyboard answers it even though
    /// a message is half written.
    pub is_request_picked: bool,
    pub settings: ChatSettings,
    pub selection: Option<Selection>,
    /// Taken from the last draw, which knows the text.
    pub selected_text: Option<String>,
    pub shown_text: ShownText,
    /// `None` while the input doesn't show.
    pub shown_input: Option<ShownInput>,
    detail: Detail,
    /// Folds and steps opened, or closed while `detail` opens them, one by
    /// one.
    flipped: HashSet<String>,
}

impl Chats {
    /// Takes a page and says whether the listing is complete.
    pub fn apply_page(&mut self, page: Page<Agent>) -> bool {
        if page.is_first {
            self.incoming.clear();
        }
        self.incoming.extend(page.entries);
        if page.next_cursor.is_some() {
            return false;
        }
        self.agents = std::mem::take(&mut self.incoming);
        self.sort();
        true
    }

    fn sort(&mut self) {
        self.agents.retain(|agent| agent.archived_at.is_none());
        self.agents
            .sort_by(|left, right| left.created_at.cmp(&right.created_at));
    }

    pub fn upsert(&mut self, agent: Agent) {
        match self.agents.iter_mut().find(|known| known.id == agent.id) {
            Some(known) => *known = agent,
            None => self.agents.push(agent),
        }
        self.sort();
    }

    pub fn remove(&mut self, id: &str) {
        self.agents.retain(|agent| agent.id != id);
        self.timelines.remove(id);
    }

    pub fn agent(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|agent| agent.id == id)
    }

    pub fn agent_mut(&mut self, id: &str) -> Option<&mut Agent> {
        self.agents.iter_mut().find(|agent| agent.id == id)
    }

    /// The workspace's chats, oldest first.
    pub fn in_workspace(&self, workspace_id: &str) -> Vec<&Agent> {
        self.agents
            .iter()
            .filter(|agent| agent.workspace_id.as_deref() == Some(workspace_id))
            .collect()
    }

    /// The tabs of a workspace: its chats, and the new one while it is open.
    pub fn tabs(&self, workspace_id: &str) -> Vec<ChatId> {
        let agents = self.in_workspace(workspace_id);
        let mut tabs: Vec<ChatId> = agents
            .iter()
            .map(|agent| ChatId::Agent(agent.id.clone()))
            .collect();
        let new = ChatId::New {
            workspace_id: workspace_id.to_string(),
        };
        if tabs.is_empty() || self.shown.get(workspace_id) == Some(&new) {
            tabs.push(new);
        }
        tabs
    }

    /// The chat last shown, or else the newest.
    pub fn shown_in(&self, workspace_id: &str) -> ChatId {
        let tabs = self.tabs(workspace_id);
        let shown = self
            .shown
            .get(workspace_id)
            .filter(|chat| tabs.contains(chat));
        shown
            .cloned()
            .or_else(|| tabs.last().cloned())
            .unwrap_or_else(|| ChatId::New {
                workspace_id: workspace_id.to_string(),
            })
    }

    pub fn show(&mut self, workspace_id: &str, chat: ChatId) {
        self.shown.insert(workspace_id.to_string(), chat);
    }

    pub fn neighbor(&self, workspace_id: &str, is_next: bool) -> Option<ChatId> {
        let tabs = self.tabs(workspace_id);
        let shown = self.shown_in(workspace_id);
        let index = tabs.iter().position(|tab| *tab == shown)?;
        let step = if is_next { 1 } else { tabs.len() - 1 };
        tabs.iter().cycle().nth(index + step).cloned()
    }

    pub fn timeline(&self, id: &str) -> Option<&Timeline> {
        self.timelines.get(id)
    }

    pub fn timeline_mut(&mut self, id: &str) -> &mut Timeline {
        self.timelines.entry(id.to_string()).or_default()
    }

    pub fn draft(&self, chat: &ChatId) -> Option<&TextArea> {
        self.drafts.get(chat)
    }

    pub fn draft_mut(&mut self, chat: &ChatId) -> &mut TextArea {
        self.drafts.entry(chat.clone()).or_default()
    }

    /// Takes along what was written while the chat it goes to was being made.
    pub fn move_draft(&mut self, from: &ChatId, to: &ChatId) {
        if let Some(draft) = self.drafts.remove(from) {
            self.drafts.insert(to.clone(), draft);
        }
    }

    pub fn scroll_mut(&mut self, chat: &ChatId) -> &mut Scroll {
        self.scrolls.entry(chat.clone()).or_default()
    }

    /// Where to load older messages from, once per page.
    pub fn begin_loading_older(&mut self, id: &str) -> Option<(String, u64)> {
        let cursor = self.timelines.get(id)?.older_cursor()?;
        self.loading_older.insert(id.to_string()).then_some(cursor)
    }

    pub fn finish_loading_older(&mut self, id: &str) {
        self.loading_older.remove(id);
    }

    pub fn show_next_detail(&mut self) {
        self.detail = self.detail.next();
        self.flipped.clear();
    }

    pub fn flip(&mut self, id: String) {
        if !self.flipped.remove(&id) {
            self.flipped.insert(id);
        }
    }

    pub fn is_fold_open(&self, id: &str) -> bool {
        (self.detail != Detail::Folded) != self.flipped.contains(id)
    }

    /// Whether a tool call or a thought shows whole.
    pub fn is_step_open(&self, id: &str) -> bool {
        (self.detail == Detail::Output) != self.flipped.contains(id)
    }

    pub fn set_models(&mut self, provider: String, models: Vec<Model>) {
        self.models.insert(provider, models);
    }

    pub fn models(&self, provider: &str) -> Option<&[Model]> {
        self.models.get(provider).map(Vec::as_slice)
    }

    pub fn provider(&self, chat: &ChatId) -> &str {
        chat.agent_id()
            .and_then(|id| self.agent(id))
            .map_or(&self.settings.provider, |agent| &agent.provider)
    }

    fn model_id(&self, chat: &ChatId) -> Option<&str> {
        match chat {
            ChatId::Agent(id) => self.agent(id)?.model.as_deref(),
            ChatId::New { .. } | ChatId::NewWorkspace => self.settings.model.as_deref(),
        }
    }

    pub fn model(&self, chat: &ChatId) -> Option<&Model> {
        let models = self.models(self.provider(chat))?;
        match self.model_id(chat) {
            Some(id) => models.iter().find(|model| model.id == id),
            None => models.iter().find(|model| model.is_default),
        }
    }

    pub fn model_label(&self, chat: &ChatId) -> String {
        self.model(chat)
            .map(|model| model.label.clone())
            .or_else(|| self.model_id(chat).map(str::to_string))
            .unwrap_or_else(|| "Default model".to_string())
    }

    pub fn thinking_options(&self, chat: &ChatId) -> &[SelectOption] {
        self.model(chat)
            .map(|model| model.thinking_options.as_slice())
            .unwrap_or_default()
    }

    pub fn thinking(&self, chat: &ChatId) -> Option<&SelectOption> {
        let id = match chat {
            ChatId::Agent(id) => self.agent(id)?.effective_thinking_option_id.as_deref(),
            ChatId::New { .. } | ChatId::NewWorkspace => self.settings.thinking.as_deref(),
        };
        let options = self.thinking_options(chat);
        match id {
            Some(id) => options.iter().find(|option| option.id == id),
            None => options.iter().find(|option| option.is_default),
        }
    }

    /// The modes to choose from. A new chat borrows them from another chat of
    /// its provider, since the daemon only lists them for running ones.
    pub fn modes(&self, chat: &ChatId) -> &[SelectOption] {
        let provider = self.provider(chat);
        let own = chat.agent_id().and_then(|id| self.agent(id));
        own.or_else(|| {
            self.agents
                .iter()
                .rev()
                .find(|agent| agent.provider == provider && !agent.available_modes.is_empty())
        })
        .map(|agent| agent.available_modes.as_slice())
        .unwrap_or_default()
    }

    pub fn mode(&self, chat: &ChatId) -> Option<&SelectOption> {
        let id = match chat {
            ChatId::Agent(id) => self.agent(id)?.current_mode_id.as_deref(),
            ChatId::New { .. } | ChatId::NewWorkspace => self.settings.mode.as_deref(),
        };
        let modes = self.modes(chat);
        match id {
            Some(id) => modes.iter().find(|mode| mode.id == id),
            None => modes.iter().find(|mode| mode.is_default),
        }
    }

    pub fn is_running(&self, chat: &ChatId) -> bool {
        match chat {
            ChatId::Agent(id) => self.agent(id).is_some_and(Agent::is_running),
            ChatId::New { .. } | ChatId::NewWorkspace => self
                .starting
                .as_ref()
                .is_some_and(|starting| starting.chat == *chat),
        }
    }

    /// Whether the agent is busy rather than waiting for an answer.
    pub fn is_working(&self, chat: &ChatId) -> bool {
        let is_waiting = chat
            .agent_id()
            .and_then(|id| self.agent(id))
            .is_some_and(|agent| !agent.pending_permissions.is_empty());
        self.is_running(chat) && !is_waiting
    }

    /// A chat that is still being created has no agent to stop yet.
    pub fn can_stop(&self, chat: &ChatId) -> bool {
        matches!(chat, ChatId::Agent(_)) && self.is_working(chat)
    }

    /// Whether all that goes on in a workspace are tasks its agents left
    /// running after their turns.
    pub fn is_only_background_work(&self, workspace_id: &str) -> bool {
        let agents = self.in_workspace(workspace_id);
        !agents.iter().any(|agent| agent.is_running())
            && agents
                .iter()
                .any(|agent| agent.background_work.running() > 0)
    }

    /// Notes the first message of a chat until there is one to send it to, and
    /// says whether it could: only one chat starts at a time.
    pub fn start(&mut self, chat: ChatId, message: String) -> bool {
        if self.starting.is_some() {
            return false;
        }
        self.starting = Some(Starting { chat, message });
        true
    }

    pub fn new_agent(&self, workspace_id: String, directory: String) -> NewAgent {
        NewAgent {
            provider: self.settings.provider.clone(),
            cwd: directory,
            workspace_id,
            model: self.settings.model.clone(),
            mode_id: self.settings.mode.clone(),
            thinking_option_id: self.settings.thinking.clone(),
        }
    }

    pub fn take_started(&mut self) -> Option<Starting> {
        self.starting.take()
    }

    /// Puts the message of a chat that couldn't start back in its draft.
    pub fn cancel_start(&mut self) {
        if let Some(Starting { chat, message }) = self.take_started() {
            let draft = self.draft_mut(&chat);
            if draft.is_blank() {
                *draft = TextArea::with_text(message);
            }
        }
    }

    /// Keeps the open form in step with what the shown chat asks for.
    pub fn sync_form(&mut self, chat: &ChatId) {
        let request = chat
            .agent_id()
            .and_then(|id| self.agent(id))
            .and_then(|agent| Some((agent.id.clone(), agent.pending_permissions.first()?.clone())));
        let is_same = match (&self.form, &request) {
            (Some(form), Some((agent_id, permission))) => {
                form.agent_id == *agent_id && form.permission.id == permission.id
            }
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            self.is_request_picked = false;
            self.form = request.map(|(agent, permission)| PermissionForm::new(agent, permission));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn agent(id: &str, created_at: &str) -> Agent {
        serde_json::from_value(json!({
            "id": id, "provider": "claude", "cwd": "/", "workspaceId": "w", "createdAt": created_at,
        }))
        .unwrap()
    }

    fn new() -> ChatId {
        ChatId::New {
            workspace_id: "w".into(),
        }
    }

    #[test]
    fn a_workspace_shows_its_newest_chat_until_another_is_chosen() {
        let mut chats = Chats::default();
        assert_eq!(chats.shown_in("w"), new());
        chats.upsert(agent("b", "2"));
        chats.upsert(agent("a", "1"));
        assert_eq!(chats.shown_in("w"), ChatId::Agent("b".into()));
        chats.show("w", ChatId::Agent("a".into()));
        assert_eq!(chats.shown_in("w"), ChatId::Agent("a".into()));
        chats.remove("a");
        assert_eq!(chats.shown_in("w"), ChatId::Agent("b".into()));
    }

    #[test]
    fn tabs_go_around_and_include_a_new_chat_only_while_it_shows() {
        let mut chats = Chats::default();
        chats.upsert(agent("a", "1"));
        chats.upsert(agent("b", "2"));
        chats.show("w", new());
        assert_eq!(chats.tabs("w").len(), 3);
        let first = chats.neighbor("w", true).unwrap();
        assert_eq!(first, ChatId::Agent("a".into()));
        chats.show("w", first);
        assert_eq!(chats.tabs("w").len(), 2);
        assert_eq!(chats.neighbor("w", false), Some(ChatId::Agent("b".into())));
    }

    #[test]
    fn a_chat_that_cannot_start_gives_its_message_back() {
        let mut chats = Chats::default();
        assert!(chats.start(new(), "hello".into()));
        assert!(!chats.start(ChatId::NewWorkspace, "again".into()));
        assert!(chats.is_running(&new()));
        chats.cancel_start();
        assert_eq!(chats.draft(&new()).unwrap().text(), "hello");
    }

    #[test]
    fn a_new_chat_borrows_the_modes_of_another() {
        let mut chats = Chats::default();
        let mut running = agent("a", "1");
        running.available_modes = vec![SelectOption {
            id: "plan".into(),
            label: "Plan".into(),
            is_default: true,
        }];
        chats.upsert(running);
        assert_eq!(chats.mode(&new()).unwrap().label, "Plan");
    }

    #[test]
    fn the_form_follows_the_shown_chats_request() {
        let mut chats = Chats::default();
        let asking: Agent = serde_json::from_value(json!({
            "id": "a", "provider": "claude", "cwd": "/", "workspaceId": "w",
            "pendingPermissions": [{"id": "p", "name": "Bash"}],
        }))
        .unwrap();
        chats.upsert(asking);
        let chat = ChatId::Agent("a".into());
        chats.sync_form(&chat);
        chats.form.as_mut().unwrap().move_choice(true, 1);
        chats.sync_form(&chat);
        assert_eq!(chats.form.as_ref().unwrap().choice(), 1);
        chats.sync_form(&new());
        assert!(chats.form.is_none());
    }
}
