use serde_json::{Map, Value, json};

const DIRECTORY_PAGE_SIZE: u64 = 200;
const TIMELINE_PAGE_SIZE: u64 = 120;

#[derive(Debug, Clone, PartialEq)]
pub enum PermissionResponse {
    Allow {
        action_id: Option<String>,
        updated_input: Option<Value>,
    },
    Deny {
        action_id: Option<String>,
        message: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAgent {
    pub provider: String,
    pub cwd: String,
    /// Empty to let the daemon find or make the directory's workspace.
    pub workspace_id: String,
    pub model: Option<String>,
    pub mode_id: Option<String>,
    pub thinking_option_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSource {
    Worktree {
        project_id: String,
        /// `None` to let the daemon name it after the first message.
        branch: Option<String>,
    },
    /// A directory as it is, next to other workspaces that are there.
    Directory {
        path: String,
        /// `None` to find or make the directory's project.
        project_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    FetchWorkspaces {
        cursor: Option<String>,
    },
    FetchAgents {
        cursor: Option<String>,
    },
    FetchModels {
        provider: String,
    },
    FetchTimelineTail {
        agent_id: String,
    },
    FetchTimelineBefore {
        agent_id: String,
        epoch: String,
        seq: u64,
    },
    /// Replaces the set of chats whose live events the daemon sends.
    WatchTimelines {
        agent_ids: Vec<String>,
    },
    SendMessage {
        agent_id: String,
        text: String,
        message_id: String,
    },
    Interrupt {
        agent_id: String,
    },
    Respond {
        agent_id: String,
        permission_id: String,
        response: PermissionResponse,
    },
    SetModel {
        agent_id: String,
        model_id: String,
    },
    SetThinking {
        agent_id: String,
        option_id: String,
    },
    SetMode {
        agent_id: String,
        mode_id: String,
    },
    CreateAgent(NewAgent),
    ArchiveAgent {
        agent_id: String,
    },
    CreateWorkspace {
        source: WorkspaceSource,
        /// Only names the workspace. Its chat has to be made and told too.
        first_message: String,
    },
    ArchiveWorkspace {
        workspace_id: String,
    },
    /// Also stops an archive that is still going on.
    UndoArchive {
        workspace_id: String,
    },
    ClearAttention {
        agent_id: String,
    },
}

impl Request {
    /// The session message for this request, without the envelope around it.
    pub(crate) fn to_message(&self, request_id: &str) -> Value {
        let mut message = self.body();
        if let Value::Object(fields) = &mut message
            && !fields.contains_key("requestId")
            && !fields.contains_key("permissionRequestId")
        {
            fields.insert("requestId".into(), request_id.into());
        }
        if let Value::Object(fields) = &mut message
            && let Some(permission) = fields.remove("permissionRequestId")
        {
            fields.insert("requestId".into(), permission);
        }
        message
    }

    fn body(&self) -> Value {
        match self {
            Self::FetchWorkspaces { cursor } => directory("fetch_workspaces_request", cursor, None),
            Self::FetchAgents { cursor } => {
                directory("fetch_agents_request", cursor, Some("active"))
            }
            Self::FetchModels { provider } => {
                json!({"type": "list_provider_models_request", "provider": provider})
            }
            Self::FetchTimelineTail { agent_id } => json!({
                "type": "fetch_agent_timeline_request", "agentId": agent_id, "direction": "tail",
                "limit": TIMELINE_PAGE_SIZE, "projection": "projected",
            }),
            Self::FetchTimelineBefore {
                agent_id,
                epoch,
                seq,
            } => json!({
                "type": "fetch_agent_timeline_request", "agentId": agent_id, "direction": "before",
                "cursor": {"epoch": epoch, "seq": seq},
                "limit": TIMELINE_PAGE_SIZE, "projection": "projected",
            }),
            Self::WatchTimelines { agent_ids } => json!({
                "type": "agent.timeline.set_subscription.request", "agentIds": agent_ids,
            }),
            Self::SendMessage {
                agent_id,
                text,
                message_id,
            } => json!({
                "type": "send_agent_message_request", "agentId": agent_id, "text": text,
                "messageId": message_id,
            }),
            Self::Interrupt { agent_id } => to_agent("cancel_agent_request", agent_id),
            Self::Respond {
                agent_id,
                permission_id,
                response,
            } => json!({
                "type": "agent_permission_response", "agentId": agent_id,
                "permissionRequestId": permission_id, "response": permission_response(response),
            }),
            Self::SetModel { agent_id, model_id } => json!({
                "type": "set_agent_model_request", "agentId": agent_id, "modelId": model_id,
            }),
            Self::SetThinking {
                agent_id,
                option_id,
            } => json!({
                "type": "set_agent_thinking_request", "agentId": agent_id,
                "thinkingOptionId": option_id,
            }),
            Self::SetMode { agent_id, mode_id } => json!({
                "type": "set_agent_mode_request", "agentId": agent_id, "modeId": mode_id,
            }),
            Self::CreateAgent(agent) => create_agent(agent),
            Self::ArchiveAgent { agent_id } => to_agent("archive_agent_request", agent_id),
            Self::CreateWorkspace {
                source,
                first_message,
            } => json!({
                "type": "workspace.create.request", "source": workspace_source(source),
                "firstAgentContext": {"prompt": first_message},
            }),
            Self::ArchiveWorkspace { workspace_id } => {
                json!({"type": "archive_workspace_request", "workspaceId": workspace_id})
            }
            Self::UndoArchive { workspace_id } => {
                json!({"type": "workspace.archive.undo.request", "workspaceId": workspace_id})
            }
            Self::ClearAttention { agent_id } => to_agent("clear_agent_attention", agent_id),
        }
    }
}

fn to_agent(kind: &str, agent_id: &str) -> Value {
    json!({"type": kind, "agentId": agent_id})
}

fn workspace_source(source: &WorkspaceSource) -> Value {
    let (mut fields, key, value) = match source {
        WorkspaceSource::Worktree { project_id, branch } => (
            json!({"kind": "worktree", "projectId": project_id, "action": "branch-off"}),
            "branchName",
            branch,
        ),
        WorkspaceSource::Directory { path, project_id } => (
            json!({"kind": "directory", "path": path}),
            "projectId",
            project_id,
        ),
    };
    if let (Some(fields), Some(value)) = (fields.as_object_mut(), value) {
        fields.insert(key.into(), value.as_str().into());
    }
    fields
}

fn directory(kind: &str, cursor: &Option<String>, scope: Option<&str>) -> Value {
    let mut page = Map::from_iter([("limit".to_string(), DIRECTORY_PAGE_SIZE.into())]);
    let mut message = Map::from_iter([("type".to_string(), kind.into())]);
    match cursor {
        Some(cursor) => page.insert("cursor".into(), cursor.as_str().into()),
        None => message.insert("subscribe".into(), json!({})),
    };
    if let Some(scope) = scope {
        message.insert("scope".into(), scope.into());
    }
    message.insert("page".into(), page.into());
    message.into()
}

fn permission_response(response: &PermissionResponse) -> Value {
    let (behavior, action_id, extra) = match response {
        PermissionResponse::Allow {
            action_id,
            updated_input,
        } => (
            "allow",
            action_id,
            updated_input.clone().map(|input| ("updatedInput", input)),
        ),
        PermissionResponse::Deny { action_id, message } => (
            "deny",
            action_id,
            message.clone().map(|message| ("message", message.into())),
        ),
    };
    let mut fields = Map::from_iter([("behavior".to_string(), behavior.into())]);
    if let Some(action_id) = action_id {
        fields.insert("selectedActionId".into(), action_id.as_str().into());
    }
    if let Some((key, value)) = extra {
        fields.insert(key.into(), value);
    }
    fields.into()
}

fn create_agent(agent: &NewAgent) -> Value {
    let mut config = Map::from_iter([
        ("provider".to_string(), agent.provider.as_str().into()),
        ("cwd".to_string(), agent.cwd.as_str().into()),
    ]);
    let optional = [
        ("model", &agent.model),
        ("modeId", &agent.mode_id),
        ("thinkingOptionId", &agent.thinking_option_id),
    ];
    for (key, value) in optional {
        if let Some(value) = value {
            config.insert(key.into(), value.as_str().into());
        }
    }
    let mut request = json!({"type": "create_agent_request", "config": config, "labels": {}});
    if !agent.workspace_id.is_empty()
        && let Some(request) = request.as_object_mut()
    {
        request.insert("workspaceId".into(), agent.workspace_id.as_str().into());
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_page_subscribes() {
        let first = Request::FetchAgents { cursor: None }.to_message("r1");
        assert_eq!(first["requestId"], "r1");
        assert_eq!(first["scope"], "active");
        assert!(first.get("subscribe").is_some());
        let next = Request::FetchAgents {
            cursor: Some("c".into()),
        }
        .to_message("r2");
        assert_eq!(next["page"]["cursor"], "c");
        assert!(next.get("subscribe").is_none());
    }

    #[test]
    fn a_permission_response_carries_the_permission_id_as_its_request_id() {
        let message = Request::Respond {
            agent_id: "a".into(),
            permission_id: "perm".into(),
            response: PermissionResponse::Allow {
                action_id: None,
                updated_input: Some(json!({"answers": {"Pick": "A"}})),
            },
        }
        .to_message("r1");
        assert_eq!(message["requestId"], "perm");
        assert!(message.get("permissionRequestId").is_none());
        assert_eq!(message["response"]["updatedInput"]["answers"]["Pick"], "A");
        assert!(message["response"].get("selectedActionId").is_none());
    }

    #[test]
    fn a_new_workspace_leaves_unset_choices_to_the_daemon() {
        let message = |source: WorkspaceSource| {
            let first_message = "fix the login".into();
            let request = Request::CreateWorkspace {
                source,
                first_message,
            };
            request.to_message("r1")
        };
        let worktree = message(WorkspaceSource::Worktree {
            project_id: "p".into(),
            branch: None,
        });
        assert_eq!(
            worktree["source"],
            json!({"kind": "worktree", "projectId": "p", "action": "branch-off"})
        );
        assert_eq!(worktree["firstAgentContext"]["prompt"], "fix the login");
        let directory = message(WorkspaceSource::Directory {
            path: "~/code".into(),
            project_id: Some("p".into()),
        });
        assert_eq!(
            directory["source"],
            json!({"kind": "directory", "path": "~/code", "projectId": "p"})
        );
    }

    #[test]
    fn a_new_agent_leaves_unset_choices_to_the_daemon() {
        let message = Request::CreateAgent(NewAgent {
            provider: "claude".into(),
            cwd: "/tmp".into(),
            workspace_id: "w".into(),
            model: Some("claude-opus-5-6".into()),
            mode_id: None,
            thinking_option_id: None,
        })
        .to_message("r1");
        assert_eq!(message["config"]["model"], "claude-opus-5-6");
        assert!(message["config"].get("modeId").is_none());
    }
}
