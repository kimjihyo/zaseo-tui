use std::path::Path;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use futures_util::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

use crate::protocol::{Agent, Model, Page, TimelinePage, WireItem, Workspace};
use crate::request::Request;

const PROTOCOL_VERSION: u64 = 1;
const PING_INTERVAL: Duration = Duration::from_secs(15);
/// A daemon this quiet through several pings is gone, even if the socket isn't.
const SILENCE_LIMIT: Duration = Duration::from_secs(50);
const FIRST_RETRY: Duration = Duration::from_millis(250);
const LAST_RETRY: Duration = Duration::from_secs(5);
const MAX_MESSAGE_BYTES: usize = 256 * 1024 * 1024;
const FIRST_PAGE_PREFIX: &str = "first-";

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, Clone)]
pub struct Config {
    /// `host:port` of the daemon.
    pub address: String,
    /// The directory the daemon keeps its local credential in.
    pub home: std::path::PathBuf,
    /// Tells the daemon this client's sessions apart from other clients'.
    pub client_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected,
    Disconnected {
        reason: String,
    },
    Workspaces(Page<Workspace>),
    WorkspaceChanged(Box<Workspace>),
    WorkspaceRemoved(String),
    /// Answers a request of this client, unlike the workspaces that others
    /// make.
    WorkspaceCreated(Box<Workspace>),
    /// Answers a request of this client, once the archive is complete.
    WorkspaceArchived(String),
    ArchiveUndone(String),
    Agents(Page<Agent>),
    AgentChanged(Box<Agent>),
    AgentRemoved(String),
    AgentCreated {
        agent_id: String,
    },
    Models {
        provider: String,
        models: Vec<Model>,
    },
    Timeline(TimelinePage),
    /// The daemon rewrote the chat's history, so what is loaded is stale.
    TimelineReplaced {
        agent_id: String,
    },
    Live(LiveItem),
    TurnEnded {
        agent_id: String,
    },
    RequestFailed {
        message: String,
    },
}

/// A timeline item as it happens; assistant text comes in chunks.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveItem {
    pub agent_id: String,
    pub(crate) item: WireItem,
    pub(crate) epoch: Option<String>,
    pub(crate) seq: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Client {
    requests: mpsc::UnboundedSender<Request>,
}

impl Client {
    /// Requests made while disconnected are dropped: the app asks again for
    /// everything it shows once `Event::Connected` arrives.
    pub fn send(&self, request: Request) {
        self.requests.send(request).ok();
    }
}

/// Keeps a connection to the daemon until the client and events are dropped.
pub fn connect(config: Config) -> (Client, mpsc::UnboundedReceiver<Event>) {
    let (requests, request_receiver) = mpsc::unbounded_channel();
    let (event_sender, events) = mpsc::unbounded_channel();
    tokio::spawn(run(config, request_receiver, event_sender));
    (Client { requests }, events)
}

pub async fn is_listening(address: &str) -> bool {
    let attempt = TcpStream::connect(address);
    matches!(
        tokio::time::timeout(Duration::from_secs(1), attempt).await,
        Ok(Ok(_))
    )
}

pub fn read_local_credential(home: &Path) -> Option<String> {
    let token = std::fs::read_to_string(home.join("local-credential")).ok()?;
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_string())
}

async fn run(
    config: Config,
    mut requests: mpsc::UnboundedReceiver<Request>,
    events: mpsc::UnboundedSender<Event>,
) {
    let mut retry = FIRST_RETRY;
    loop {
        let mut was_connected = false;
        let result = session(&config, &mut requests, &events, &mut was_connected).await;
        let Err(error) = result else {
            return;
        };
        if was_connected {
            retry = FIRST_RETRY;
        }
        let event = Event::Disconnected {
            reason: format!("{error:#}"),
        };
        if events.send(event).is_err() {
            return;
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(LAST_RETRY);
        while requests.try_recv().is_ok() {}
    }
}

/// Serves one connection. Returns `Ok` when the app is done with the client.
async fn session(
    config: &Config,
    requests: &mut mpsc::UnboundedReceiver<Request>,
    events: &mpsc::UnboundedSender<Event>,
    was_connected: &mut bool,
) -> Result<()> {
    let mut socket = open(config).await?;
    let mut next_id: u64 = 0;
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut last_heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            message = socket.next() => {
                last_heard = tokio::time::Instant::now();
                let message = message.context("the daemon closed the connection")??;
                if let Message::Close(frame) = &message {
                    let reason = frame.as_ref().map(|frame| frame.reason.to_string());
                    bail!("the daemon closed the connection {}", reason.unwrap_or_default());
                }
                let Message::Text(text) = message else { continue };
                for event in parse(&text)? {
                    *was_connected |= event == Event::Connected;
                    if events.send(event).is_err() {
                        return Ok(());
                    }
                }
            }
            request = requests.recv() => {
                let Some(request) = request else { return Ok(()) };
                next_id += 1;
                let id = request_id(&request, next_id);
                let envelope = json!({"type": "session", "message": request.to_message(&id)});
                socket.send(Message::text(envelope.to_string())).await?;
            }
            _ = ping.tick() => {
                if last_heard.elapsed() > SILENCE_LIMIT {
                    bail!("the daemon stopped answering");
                }
                socket.send(Message::text(json!({"type": "ping"}).to_string())).await?;
            }
        }
    }
}

async fn open(config: &Config) -> Result<Socket> {
    let limits = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let url = format!("ws://{}/ws", config.address);
    let (mut socket, _) = connect_async_with_config(&url, Some(limits), true)
        .await
        .with_context(|| format!("connecting to the Paseo daemon at {}", config.address))?;
    let auth = read_local_credential(&config.home)
        .map(|token| json!({"kind": "localCredential", "token": token}));
    let mut hello = Map::from_iter(auth.map(|auth| ("auth".to_string(), auth)));
    let Value::Object(identity) = json!({
        "type": "hello",
        "clientId": config.client_id,
        "clientType": "cli",
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {
            "hello_rejection": true,
            "selective_agent_timeline": true,
            "explicit_event_subscriptions": true,
            "all_providers": true,
            "reasoning_merge_enum": true,
            "custom_mode_icons": true,
            "timeline_notifications": true,
            "timeline_replacement_invalidation": true,
        },
    }) else {
        bail!("the greeting must be an object");
    };
    hello.extend(identity);
    socket
        .send(Message::text(Value::Object(hello).to_string()))
        .await?;
    Ok(socket)
}

fn request_id(request: &Request, number: u64) -> String {
    let is_first_page = matches!(
        request,
        Request::FetchWorkspaces { cursor: None } | Request::FetchAgents { cursor: None }
    );
    let prefix = if is_first_page { FIRST_PAGE_PREFIX } else { "" };
    format!("{prefix}{number}")
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    message: Option<SessionMessage>,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Deserialize)]
struct SessionMessage {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    payload: Value,
}

fn parse(text: &str) -> Result<Vec<Event>> {
    let envelope: Envelope = serde_json::from_str(text).context("reading a daemon message")?;
    if envelope.kind == "hello.rejected" {
        bail!(
            "the daemon refused the connection ({})",
            envelope.reason.unwrap_or_default()
        );
    }
    let Some(message) = envelope.message else {
        return Ok(Vec::new());
    };
    Ok(parse_session_message(&message.kind, message.payload)
        .into_iter()
        .collect())
}

fn parse_session_message(kind: &str, payload: Value) -> Option<Event> {
    match kind {
        "status" => parse_status(&payload),
        "fetch_workspaces_response" => Some(Event::Workspaces(directory_page(&payload, |entry| {
            decode(entry.clone())
        }))),
        "fetch_agents_response" => Some(Event::Agents(directory_page(&payload, |entry| {
            decode(entry.get("agent")?.clone())
        }))),
        "workspace_update" => match text(&payload, "kind")? {
            "remove" => Some(Event::WorkspaceRemoved(text(&payload, "id")?.to_string())),
            _ => Some(Event::WorkspaceChanged(decode(
                payload.get("workspace")?.clone(),
            )?)),
        },
        "workspace.create.response" => {
            let workspace = payload.get("workspace").cloned().and_then(decode);
            workspace
                .map(Event::WorkspaceCreated)
                .or_else(|| failure_in(&payload))
        }
        "archive_workspace_response" => {
            // An undone archive reports an error too, but nothing went wrong.
            let is_undone = payload.get("canceled").and_then(Value::as_bool);
            if is_undone.unwrap_or_default() {
                return None;
            }
            failure_in(&payload).or(Some(Event::WorkspaceArchived(
                text(&payload, "workspaceId")?.to_string(),
            )))
        }
        "workspace.archive.undo.response" => failure_in(&payload).or(Some(Event::ArchiveUndone(
            text(&payload, "workspaceId")?.to_string(),
        ))),
        "agent_update" => match text(&payload, "kind")? {
            "remove" => Some(Event::AgentRemoved(text(&payload, "agentId")?.to_string())),
            _ => Some(Event::AgentChanged(decode(payload.get("agent")?.clone())?)),
        },
        "list_provider_models_response" => Some(Event::Models {
            provider: text(&payload, "provider")?.to_string(),
            models: list(&payload, "models", |model| decode(model.clone())),
        }),
        "fetch_agent_timeline_response" => decode(payload).map(Event::Timeline),
        "agent.timeline.replacement" => Some(Event::TimelineReplaced {
            agent_id: text(&payload, "agentId")?.to_string(),
        }),
        "agent_stream" => parse_stream(&payload),
        "rpc_error" => Some(Event::RequestFailed {
            message: text(&payload, "error")?.to_string(),
        }),
        _ => failure_in(&payload),
    }
}

fn parse_status(payload: &Value) -> Option<Event> {
    match text(payload, "status")? {
        "server_info" => Some(Event::Connected),
        "agent_created" => Some(Event::AgentCreated {
            agent_id: text(payload.get("agent")?, "id")?.to_string(),
        }),
        "agent_create_failed" => Some(Event::RequestFailed {
            message: text(payload, "error")?.to_string(),
        }),
        _ => None,
    }
}

fn parse_stream(payload: &Value) -> Option<Event> {
    let agent_id = text(payload, "agentId")?.to_string();
    let event = payload.get("event")?;
    match text(event, "type")? {
        "timeline" => Some(Event::Live(LiveItem {
            agent_id,
            item: decode(event.get("item")?.clone())?,
            epoch: text(payload, "epoch").map(str::to_string),
            seq: payload.get("seq").and_then(Value::as_u64),
        })),
        "turn_completed" | "turn_failed" | "turn_canceled" => Some(Event::TurnEnded { agent_id }),
        _ => None,
    }
}

/// Responses report a refused request in an `error` string.
fn failure_in(payload: &Value) -> Option<Event> {
    let message = text(payload, "error").filter(|error| !error.is_empty())?;
    Some(Event::RequestFailed {
        message: message.to_string(),
    })
}

fn directory_page<T>(payload: &Value, read: impl Fn(&Value) -> Option<T>) -> Page<T> {
    let page_info = payload.get("pageInfo");
    Page {
        entries: list(payload, "entries", read),
        is_first: text(payload, "requestId").is_some_and(|id| id.starts_with(FIRST_PAGE_PREFIX)),
        next_cursor: page_info
            .and_then(|info| text(info, "nextCursor"))
            .map(str::to_string),
    }
}

fn list<T>(payload: &Value, key: &str, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    payload
        .get(key)
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(read).collect())
        .unwrap_or_default()
}

fn text<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(Value::as_str)
}

fn decode<T: DeserializeOwned>(value: Value) -> Option<T> {
    serde_json::from_value(value).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeDaemon, agent, workspace};

    async fn next(events: &mut mpsc::UnboundedReceiver<Event>) -> Event {
        tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("an event in time")
            .expect("an open client")
    }

    fn session_event(kind: &str, payload: Value) -> Vec<Event> {
        let message = json!({"type": "session", "message": {"type": kind, "payload": payload}});
        parse(&message.to_string()).unwrap()
    }

    #[tokio::test]
    async fn it_authenticates_with_the_local_credential_and_lists_workspaces() {
        let mut daemon = FakeDaemon::start().await;
        let (client, mut events) = connect(daemon.config());
        let hello = daemon.next_message().await;
        assert_eq!(hello["auth"]["token"], "test-credential");
        assert_eq!(next(&mut events).await, Event::Connected);

        client.send(Request::FetchWorkspaces { cursor: None });
        let request = daemon.next_request("fetch_workspaces_request").await;
        daemon.respond(
            &request,
            "fetch_workspaces_response",
            json!({"entries": [workspace("w1", "/tmp/a"), {"broken": 1}], "pageInfo": {"nextCursor": "c"}}),
        );
        let Event::Workspaces(page) = next(&mut events).await else {
            panic!("expected workspaces");
        };
        assert!(page.is_first);
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.next_cursor.as_deref(), Some("c"));
    }

    #[tokio::test]
    async fn it_reconnects_after_the_daemon_goes_away() {
        let mut daemon = FakeDaemon::start().await;
        let (_client, mut events) = connect(daemon.config());
        assert_eq!(next(&mut events).await, Event::Connected);
        daemon.drop_connections();
        assert!(matches!(
            next(&mut events).await,
            Event::Disconnected { .. }
        ));
        assert_eq!(next(&mut events).await, Event::Connected);
        let hello = daemon.next_message().await;
        assert_eq!(hello["type"], "hello");
    }

    #[tokio::test]
    async fn a_missing_daemon_is_reported() {
        let config = Config {
            address: "127.0.0.1:1".into(),
            home: "/nonexistent".into(),
            client_id: "test".into(),
        };
        assert!(!is_listening(&config.address).await);
        let (_client, mut events) = connect(config);
        let Event::Disconnected { reason } = next(&mut events).await else {
            panic!("expected a failure");
        };
        assert!(reason.contains("127.0.0.1:1"), "{reason}");
    }

    #[test]
    fn a_rejected_hello_is_an_error() {
        let error = parse(r#"{"type":"hello.rejected","reason":"password_required"}"#).unwrap_err();
        assert!(error.to_string().contains("password_required"));
    }

    #[test]
    fn directory_updates_name_what_changed() {
        assert!(matches!(
            session_event("agent_update", json!({"kind": "upsert", "agent": agent("a1", "w1")}))
                .as_slice(),
            [Event::AgentChanged(agent)] if agent.id == "a1"
        ));
        assert_eq!(
            session_event("workspace_update", json!({"kind": "remove", "id": "w1"})),
            [Event::WorkspaceRemoved("w1".into())]
        );
    }

    #[test]
    fn a_created_workspace_is_told_from_a_refused_one() {
        let kind = "workspace.create.response";
        assert!(matches!(
            session_event(kind, json!({"workspace": workspace("w1", "/a"), "error": null}))
                .as_slice(),
            [Event::WorkspaceCreated(workspace)] if workspace.id == "w1"
        ));
        let refused = [Event::RequestFailed {
            message: "nope".into(),
        }];
        assert_eq!(
            session_event(kind, json!({"workspace": null, "error": "nope"})),
            refused
        );
    }

    #[test]
    fn an_archive_ends_done_undone_or_refused() {
        let kind = "archive_workspace_response";
        assert_eq!(
            session_event(kind, json!({"workspaceId": "w1", "error": null})),
            [Event::WorkspaceArchived("w1".into())]
        );
        let undone = json!({"workspaceId": "w1", "error": "undone", "canceled": true});
        assert_eq!(session_event(kind, undone), []);
        assert_eq!(
            session_event(kind, json!({"workspaceId": "w1", "error": "nope"})),
            [Event::RequestFailed {
                message: "nope".into()
            }]
        );
        let kind = "workspace.archive.undo.response";
        assert_eq!(
            session_event(
                kind,
                json!({"workspaceId": "w1", "accepted": true, "error": null})
            ),
            [Event::ArchiveUndone("w1".into())]
        );
    }

    #[test]
    fn a_refused_request_is_reported() {
        let refused = [Event::RequestFailed {
            message: "nope".into(),
        }];
        assert_eq!(
            session_event("rpc_error", json!({"error": "nope"})),
            refused
        );
        let response = json!({"accepted": false, "error": "nope"});
        assert_eq!(
            session_event("send_agent_message_response", response),
            refused
        );
        assert_eq!(
            session_event("send_agent_message_response", json!({"error": null})),
            []
        );
    }

    #[test]
    fn the_end_of_a_turn_is_reported_however_it_ends() {
        for kind in ["turn_completed", "turn_failed", "turn_canceled"] {
            let payload = json!({"agentId": "a", "event": {"type": kind}});
            assert_eq!(
                session_event("agent_stream", payload),
                [Event::TurnEnded {
                    agent_id: "a".into()
                }]
            );
        }
    }
}
