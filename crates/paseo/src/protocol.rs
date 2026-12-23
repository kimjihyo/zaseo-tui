use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Lists on the wire keep their readable entries when one is malformed, so a
/// newer daemon can't blank a whole panel.
fn lenient_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let values = Option::<Vec<Value>>::deserialize(deserializer)?.unwrap_or_default();
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceStatus {
    NeedsInput,
    Failed,
    Running,
    Attention,
    #[default]
    #[serde(other)]
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    #[default]
    Git,
    #[serde(other)]
    Directory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKind {
    /// A directory that Paseo made for the workspace, and deletes with it.
    Worktree,
    #[default]
    #[serde(other)]
    Directory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRuntime {
    #[serde(default)]
    pub is_dirty: Option<bool>,
}

/// The pull request of the branch that a workspace is on.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPullRequest {
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub is_draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeRuntime {
    #[serde(default)]
    pub pull_request: Option<BranchPullRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct DiffStat {
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub project_display_name: String,
    #[serde(default)]
    pub project_custom_name: Option<String>,
    #[serde(default)]
    pub project_kind: ProjectKind,
    #[serde(default)]
    pub project_root_path: String,
    pub workspace_directory: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub status: WorkspaceStatus,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub diff_stat: Option<DiffStat>,
    #[serde(default)]
    pub workspace_kind: WorkspaceKind,
    #[serde(default)]
    pub git_runtime: Option<GitRuntime>,
    /// Named after GitHub, but other forges come in it too.
    #[serde(default)]
    pub github_runtime: Option<ForgeRuntime>,
    /// Set while the daemon is busy archiving it.
    #[serde(default)]
    pub archiving_at: Option<String>,
}

impl Workspace {
    pub fn label(&self) -> &str {
        self.title
            .as_deref()
            .filter(|title| !title.is_empty())
            .unwrap_or(&self.name)
    }

    pub fn project_label(&self) -> &str {
        self.project_custom_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.project_display_name)
    }

    pub fn pull_request(&self) -> Option<&BranchPullRequest> {
        self.github_runtime.as_ref()?.pull_request.as_ref()
    }

    pub fn has_uncommitted_changes(&self) -> bool {
        let is_dirty = self.git_runtime.and_then(|git| git.is_dirty);
        is_dirty.unwrap_or_else(|| {
            self.diff_stat
                .is_some_and(|stat| stat.additions + stat.deletions > 0)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Initializing,
    Running,
    Error,
    Closed,
    #[default]
    #[serde(other)]
    Idle,
}

/// A choice the daemon offers by id: a mode or a thinking level.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub legacy: bool,
    #[serde(default, deserialize_with = "lenient_list")]
    pub thinking_options: Vec<SelectOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(default)]
    pub context_window_max_tokens: Option<u64>,
    #[serde(default)]
    pub context_window_used_tokens: Option<u64>,
}

impl Usage {
    pub fn context_percent(&self) -> Option<u64> {
        let max = self.context_window_max_tokens.filter(|max| *max > 0)?;
        Some((self.context_window_used_tokens? * 100 / max).min(100))
    }
}

/// Tasks an agent started that go on after its turn, like a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWork {
    count: usize,
    #[serde(default)]
    running_count: Option<usize>,
}

impl BackgroundWork {
    pub fn running(self) -> usize {
        self.running_count.unwrap_or(self.count)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionBehavior {
    Allow,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PermissionAction {
    pub id: String,
    pub label: String,
    pub behavior: PermissionBehavior,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    #[serde(default)]
    pub header: String,
    #[serde(default)]
    pub multi_select: bool,
    #[serde(default, deserialize_with = "lenient_list")]
    pub options: Vec<QuestionOption>,
}

/// What a permission request asks for, read from its loosely typed input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDetail {
    Questions(Vec<Question>),
    Plan(String),
    Tool(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Permission {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub input: Value,
    #[serde(default, deserialize_with = "lenient_list")]
    pub actions: Vec<PermissionAction>,
}

impl Permission {
    pub fn detail(&self) -> PermissionDetail {
        if let Some(questions) = self.input.get("questions") {
            let questions: Vec<Question> =
                serde_json::from_value(questions.clone()).unwrap_or_default();
            if !questions.is_empty() {
                return PermissionDetail::Questions(questions);
            }
        }
        if let Some(plan) = self.input.get("plan").and_then(Value::as_str) {
            return PermissionDetail::Plan(plan.to_string());
        }
        let target = ["command", "file_path", "url", "pattern"]
            .iter()
            .find_map(|key| self.input.get(key).and_then(Value::as_str))
            .or(self.description.as_deref())
            .unwrap_or_default();
        PermissionDetail::Tool(target.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub provider: String,
    pub cwd: String,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effective_thinking_option_id: Option<String>,
    #[serde(default)]
    pub current_mode_id: Option<String>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub available_modes: Vec<SelectOption>,
    #[serde(default)]
    pub status: AgentStatus,
    #[serde(default)]
    pub background_work: BackgroundWork,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub archived_at: Option<String>,
    #[serde(default)]
    pub last_usage: Option<Usage>,
    #[serde(default)]
    pub requires_attention: bool,
    #[serde(default, deserialize_with = "lenient_list")]
    pub pending_permissions: Vec<Permission>,
}

impl Agent {
    pub fn label(&self) -> &str {
        self.title
            .as_deref()
            .filter(|title| !title.is_empty())
            .unwrap_or("New chat")
    }

    pub fn is_running(&self) -> bool {
        self.status == AgentStatus::Running
    }
}

/// One page of a listing, with the cursor of the page after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub entries: Vec<T>,
    pub is_first: bool,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelinePage {
    pub agent_id: String,
    pub direction: String,
    #[serde(default)]
    pub epoch: String,
    #[serde(default)]
    pub has_older: bool,
    #[serde(default)]
    pub start_cursor: Option<TimelineCursor>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub(crate) entries: Vec<TimelineEntry>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TimelineCursor {
    pub epoch: String,
    pub seq: u64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TimelineEntry {
    pub(crate) item: WireItem,
    #[serde(default)]
    pub(crate) seq_end: u64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum WireItem {
    #[serde(rename_all = "camelCase")]
    UserMessage {
        text: String,
        #[serde(default)]
        message_id: Option<String>,
        #[serde(default)]
        client_message_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    AssistantMessage {
        text: String,
        #[serde(default)]
        message_id: Option<String>,
    },
    Reasoning {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    ToolCall {
        call_id: String,
        name: String,
        detail: Value,
        status: String,
        #[serde(default)]
        error: Value,
    },
    Todo {
        items: Vec<WireTodo>,
    },
    Error {
        message: String,
    },
    Notification {
        message: String,
    },
    Compaction {
        status: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct WireTodo {
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) completed: bool,
    #[serde(default)]
    pub(crate) status: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn permission(input: Value) -> Permission {
        serde_json::from_value(json!({"id": "p", "name": "Tool", "input": input})).unwrap()
    }

    #[test]
    fn unknown_statuses_fall_back_instead_of_failing() {
        let status: WorkspaceStatus = serde_json::from_value(json!("brand_new")).unwrap();
        assert_eq!(status, WorkspaceStatus::Done);
        let status: AgentStatus = serde_json::from_value(json!("brand_new")).unwrap();
        assert_eq!(status, AgentStatus::Idle);
    }

    #[test]
    fn a_malformed_entry_does_not_drop_its_list() {
        let agent: Agent = serde_json::from_value(json!({
            "id": "a", "provider": "claude", "cwd": "/tmp",
            "availableModes": [{"id": "plan", "label": "Plan"}, {"broken": true}],
        }))
        .unwrap();
        assert_eq!(agent.available_modes.len(), 1);
    }

    #[test]
    fn labels_prefer_what_the_user_named() {
        let workspace: Workspace = serde_json::from_value(json!({
            "id": "w", "projectId": "p", "projectDisplayName": "repo", "projectCustomName": "Mine",
            "workspaceDirectory": "/tmp", "name": "branch", "title": "",
        }))
        .unwrap();
        assert_eq!(workspace.label(), "branch");
        assert_eq!(workspace.project_label(), "Mine");
    }

    #[test]
    fn permission_input_decides_what_is_asked() {
        assert_eq!(
            permission(json!({"command": "ls"})).detail(),
            PermissionDetail::Tool("ls".into())
        );
        assert_eq!(
            permission(json!({"plan": "# Plan"})).detail(),
            PermissionDetail::Plan("# Plan".into())
        );
        let PermissionDetail::Questions(questions) = permission(json!({"questions": [
            {"question": "Which?", "header": "Pick", "multiSelect": true, "options": [{"label": "A"}]}
        ]}))
        .detail() else {
            panic!("expected questions");
        };
        assert!(questions[0].multi_select);
        assert_eq!(questions[0].options[0].label, "A");
    }

    #[test]
    fn context_percent_needs_a_window() {
        let usage = Usage {
            context_window_max_tokens: Some(1000),
            context_window_used_tokens: Some(225),
        };
        assert_eq!(usage.context_percent(), Some(22));
        assert_eq!(Usage::default().context_percent(), None);
    }
}
