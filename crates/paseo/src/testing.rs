//! A stand-in for the Paseo daemon, for tests here and in the app.
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;

use crate::client::Config;

const WAIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
enum Command {
    Send(String),
    Drop,
}

pub struct FakeDaemon {
    address: String,
    home: std::path::PathBuf,
    commands: broadcast::Sender<Command>,
    received: mpsc::UnboundedReceiver<Value>,
}

impl FakeDaemon {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
        let address = listener.local_addr().expect("an address").to_string();
        let home = std::env::temp_dir().join(format!("zaseo-fake-{}", address.replace(':', "-")));
        std::fs::create_dir_all(&home).expect("a home directory");
        std::fs::write(home.join("local-credential"), "test-credential\n").expect("a credential");
        let (commands, _) = broadcast::channel(256);
        let (sender, received) = mpsc::unbounded_channel();
        tokio::spawn({
            let commands = commands.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(serve(stream, commands.subscribe(), sender.clone()));
                }
            }
        });
        Self {
            address,
            home,
            commands,
            received,
        }
    }

    pub fn config(&self) -> Config {
        Config {
            address: self.address.clone(),
            home: self.home.clone(),
            client_id: "test".into(),
        }
    }

    pub async fn next_message(&mut self) -> Value {
        tokio::time::timeout(WAIT, self.received.recv())
            .await
            .expect("a message in time")
            .expect("a connected client")
    }

    /// The next request of this kind, skipping others.
    pub async fn next_request(&mut self, kind: &str) -> Value {
        loop {
            let message = self.next_message().await;
            let Some(request) = message.get("message") else {
                continue;
            };
            if request["type"] == kind {
                return request.clone();
            }
        }
    }

    pub fn respond(&self, request: &Value, kind: &str, mut payload: Value) {
        payload["requestId"] = request["requestId"].clone();
        self.send(kind, &payload);
    }

    pub fn send(&self, kind: &str, payload: &Value) {
        let message = json!({"type": "session", "message": {"type": kind, "payload": payload}});
        self.commands.send(Command::Send(message.to_string())).ok();
    }

    pub fn drop_connections(&self) {
        self.commands.send(Command::Drop).ok();
    }
}

impl Drop for FakeDaemon {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.home).ok();
    }
}

async fn serve(
    stream: TcpStream,
    mut commands: broadcast::Receiver<Command>,
    received: mpsc::UnboundedSender<Value>,
) {
    let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    loop {
        tokio::select! {
            message = socket.next() => {
                let Some(Ok(Message::Text(text))) = message else { return };
                let message: Value = serde_json::from_str(&text).expect("JSON from the client");
                let answer = match message["type"].as_str() {
                    Some("hello") => Some(json!({
                        "type": "session",
                        "message": {"type": "status", "payload": {"status": "server_info"}},
                    })),
                    Some("ping") => Some(json!({"type": "pong"})),
                    _ => None,
                };
                if message["type"] != "ping" {
                    received.send(message).ok();
                }
                if let Some(answer) = answer {
                    socket.send(Message::text(answer.to_string())).await.ok();
                }
            }
            command = commands.recv() => match command {
                Ok(Command::Send(text)) => {
                    socket.send(Message::text(text)).await.ok();
                }
                Ok(Command::Drop) | Err(_) => return,
            }
        }
    }
}

pub fn workspace(id: &str, directory: &str) -> Value {
    json!({
        "id": id, "projectId": "p1", "projectDisplayName": "demo", "projectRootPath": directory,
        "workspaceDirectory": directory, "name": id, "status": "done",
    })
}

pub fn agent(id: &str, workspace_id: &str) -> Value {
    json!({
        "id": id, "provider": "claude", "cwd": "/tmp", "workspaceId": workspace_id,
        "status": "idle", "title": id, "createdAt": "2026-01-01T00:00:00Z",
    })
}
