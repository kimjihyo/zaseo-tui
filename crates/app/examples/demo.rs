//! Runs zaseo in this terminal against a stand-in daemon with a sample chat,
//! to try how chats look without touching real ones:
//!
//! ```sh
//! cargo build && cargo run --example demo -- [PICTURE]
//! ```

use std::process::Command;

use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use zaseo_paseo::testing::{FakeDaemon, agent, workspace};

fn chat(picture: &str) -> Vec<Value> {
    let shell = |id: &str, command: &str| {
        json!({
            "type": "tool_call", "callId": id, "name": "Bash", "status": "completed",
            "detail": {"type": "shell", "command": command, "output": "ok"},
        })
    };
    let says =
        |id: &str, text: &str| json!({"type": "assistant_message", "messageId": id, "text": text});
    vec![
        json!({"type": "user_message", "text": "Show me the page", "messageId": "u1"}),
        says("a1", "I'll build it first."),
        shell("t1", "make"),
        shell("t2", "make screenshot"),
        says(
            "a2",
            &format!("Here it is:\n\n![Image]({picture})\n\nAnything else?"),
        ),
        json!({"type": "user_message", "text": "Run the tests too", "messageId": "u2"}),
        shell("t3", "make test"),
        shell("t4", "make lint"),
        says("a3", "All of them pass."),
    ]
}

#[tokio::main]
async fn main() -> Result<()> {
    let picture = std::env::args().nth(1).unwrap_or_default();
    let mut daemon = FakeDaemon::start().await;
    let home = std::env::temp_dir().join(format!("zaseo-demo-{}", std::process::id()));
    let config = home.join("zaseo");
    std::fs::create_dir_all(&config)?;
    let address = daemon.config().address;
    let settings = format!("[paseo]\naddress = \"{address}\"\nstarts_daemon = false\n");
    std::fs::write(config.join("config.toml"), settings)?;
    let program = std::env::current_exe()?
        .ancestors()
        .nth(2)
        .context("finding the build directory")?
        .join("zaseo");
    let mut child = Command::new(program)
        .arg(&home)
        .env("PASEO_HOME", daemon.config().home)
        .env("XDG_CONFIG_HOME", &home)
        .env("XDG_STATE_HOME", &home)
        .spawn()?;

    let request = daemon.next_request("fetch_workspaces_request").await;
    let directory = home.canonicalize()?.display().to_string();
    let page = json!({"entries": [workspace("demo", &directory)], "pageInfo": {}});
    daemon.respond(&request, "fetch_workspaces_response", page);
    let request = daemon.next_request("fetch_agents_request").await;
    let page = json!({"entries": [{"agent": agent("chat", "demo")}], "pageInfo": {}});
    daemon.respond(&request, "fetch_agents_response", page);
    let request = daemon.next_request("fetch_agent_timeline_request").await;
    let entries: Vec<Value> = (1..)
        .zip(chat(&picture))
        .map(|(seq, item)| json!({"item": item, "seqEnd": seq}))
        .collect();
    let page = json!({
        "agentId": "chat", "direction": "tail", "epoch": "e", "entries": entries,
    });
    daemon.respond(&request, "fetch_agent_timeline_response", page);

    tokio::task::spawn_blocking(move || child.wait()).await??;
    std::fs::remove_dir_all(home)?;
    Ok(())
}
