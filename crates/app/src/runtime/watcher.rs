use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use crate::state::event::Event;

/// Waits for the rest of a burst of changes, like a branch switch.
const SETTLE: Duration = Duration::from_millis(200);
/// Then rests, so a build that keeps writing doesn't keep the app busy.
const REST: Duration = Duration::from_millis(800);

/// Watches one root until it is dropped.
#[derive(Debug)]
pub(super) struct FileWatch(JoinHandle<()>);

impl FileWatch {
    pub(super) fn start(root: PathBuf, events: UnboundedSender<Event>) -> Self {
        Self(tokio::spawn(report_changes(root, events)))
    }
}

impl Drop for FileWatch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn report_changes(root: PathBuf, events: UnboundedSender<Event>) {
    let changed = std::sync::Arc::new(Notify::new());
    let watched = root.clone();
    let on_change = {
        let changed = changed.clone();
        move || changed.notify_one()
    };
    let watcher = tokio::task::spawn_blocking(move || zaseo_repo::watch(&watched, on_change)).await;
    let _watcher = match watcher {
        Ok(Ok(watcher)) => watcher,
        Ok(Err(error)) => {
            let message = format!("Changes to files won't show by themselves: {error:#}");
            events.send(Event::JobFailed { root, message }).ok();
            return;
        }
        Err(_) => return,
    };
    loop {
        changed.notified().await;
        tokio::time::sleep(SETTLE).await;
        if events
            .send(Event::FilesChanged { root: root.clone() })
            .is_err()
        {
            return;
        }
        tokio::time::sleep(REST).await;
    }
}
