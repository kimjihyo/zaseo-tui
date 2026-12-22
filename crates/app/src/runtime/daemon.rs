use std::path::PathBuf;
use std::process::Stdio;

use anyhow::{Context as _, Result, bail};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use zaseo_paseo::Client;

use super::config::{Config, PaseoConfig};
use super::paths::Paths;
use crate::state::event::Event;

/// The program inside the desktop app, for when it isn't on `PATH`.
const APP_PROGRAM: &str = "/Applications/Paseo.app/Contents/Resources/bin/paseo";
const START_TIMEOUT_SECONDS: &str = "30";

/// Keeps a connection to the daemon, starting it first if nobody has. The
/// daemon stays running afterwards: other apps and running agents need it.
pub(super) fn connect(config: &Config, paths: &Paths, events: &UnboundedSender<Event>) -> Client {
    let (client, mut heard) = zaseo_paseo::connect(zaseo_paseo::Config {
        address: config.paseo.address.clone(),
        home: paths.paseo_home.clone(),
        client_id: super::session_id(),
    });
    tokio::spawn({
        let events = events.clone();
        async move {
            while let Some(event) = heard.recv().await {
                if events.send(Event::Paseo(event)).is_err() {
                    return;
                }
            }
        }
    });
    if config.paseo.starts_daemon {
        let paseo = config.paseo.clone();
        let events = events.clone();
        tokio::spawn(async move {
            if let Err(error) = start_unless_listening(&paseo).await {
                let reason = format!("{error:#}");
                events.send(Event::PaseoUnavailable(reason)).ok();
            }
        });
    }
    client
}

async fn start_unless_listening(config: &PaseoConfig) -> Result<()> {
    if zaseo_paseo::is_listening(&config.address).await {
        return Ok(());
    }
    let program = find_program(config.command.as_deref());
    let output = Command::new(&program)
        .args([
            "daemon",
            "start",
            "--json",
            "--timeout",
            START_TIMEOUT_SECONDS,
        ])
        .stdin(Stdio::null())
        .output()
        .await
        .with_context(|| format!("running {}", program.display()))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        bail!("starting the Paseo daemon: {}", message.trim());
    }
    Ok(())
}

fn find_program(configured: Option<&str>) -> PathBuf {
    if let Some(configured) = configured {
        return configured.into();
    }
    if let Some(variable) = std::env::var_os("PASEO_CLI") {
        return variable.into();
    }
    let in_app = PathBuf::from(APP_PROGRAM);
    if in_app.exists() {
        in_app
    } else {
        "paseo".into()
    }
}
