//! Connects the app to the world: it feeds events to the state, carries out
//! the effects that come back, and draws.

mod config;
mod daemon;
mod desktop;
mod input;
mod jobs;
mod paths;
mod pictures;
mod processes;
mod terminal;
mod watcher;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::EventStream;
use futures_util::StreamExt as _;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use zaseo_paseo::Client;

use self::config::Config;
use self::jobs::Jobs;
use self::paths::Paths;
use self::processes::Processes;
use self::terminal::Terminal;
use self::watcher::FileWatch;
use crate::state::app::{App, Startup};
use crate::state::event::Event;
use crate::state::job::Effect;
use crate::state::saved::Saved;
use crate::view::View;

/// Shortest time between two draws.
const FRAME: Duration = Duration::from_millis(8);

/// Runs the app until the user quits. `directory` is the one asked for, if
/// any.
pub fn run(directory: Option<PathBuf>) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let result = runtime.block_on(run_app(directory));
    // Background jobs may still be reading; nobody needs their results.
    runtime.shutdown_background();
    result
}

async fn run_app(directory: Option<PathBuf>) -> Result<()> {
    let paths = Paths::from_environment()?;
    let config = Config::load(&paths.config_file())?;
    zaseo_editor::install_config(&paths.editor_config())?;
    let saved: Saved = paths.read_state();
    let is_root_chosen = directory.is_some();
    let root = match directory {
        Some(directory) => directory,
        None => match saved.root.clone().filter(|root| root.is_dir()) {
            Some(root) => root,
            None => std::env::current_dir()?,
        },
    };
    let (events, receiver) = unbounded_channel();
    let client = daemon::connect(&config, &paths, &events);
    let settings_path = paths.config_file();
    let mut world = World {
        jobs: Jobs::new(events.clone()),
        processes: Processes::new(&config, &paths, events.clone()),
        watch: None,
        client,
        paths,
        events,
    };
    let app = App::new(Startup {
        root,
        is_root_chosen,
        saved,
        session_id: session_id(),
        settings_path,
    });
    let mut terminal = Terminal::open(&config.keys.left_to_terminal)?;
    let result = world.run(app, &mut terminal, receiver).await;
    terminal.close();
    result
}

fn session_id() -> String {
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("zaseo-{}-{}", std::process::id(), started.as_millis())
}

struct World {
    events: UnboundedSender<Event>,
    jobs: Jobs,
    processes: Processes,
    watch: Option<FileWatch>,
    client: Client,
    paths: Paths,
}

impl World {
    async fn run(
        &mut self,
        mut app: App,
        terminal: &mut Terminal,
        mut events: UnboundedReceiver<Event>,
    ) -> Result<()> {
        let mut input = EventStream::new();
        let mut endings = [
            signal(SignalKind::terminate())?,
            signal(SignalKind::hangup())?,
        ];
        let (width, height) = terminal.size()?;
        let mut view = View::default();
        let mut next = Some(Event::Resize { width, height });
        self.events
            .send(Event::CellSize(terminal::cell_size()))
            .ok();
        let mut next_frame = Instant::now();
        let mut is_stale = false;
        loop {
            if let Some(event) = next.take() {
                self.processes.forget_ended(&event);
                for effect in app.handle(event) {
                    if effect == Effect::Quit {
                        self.paths.write_state(&app.saved());
                        return Ok(());
                    }
                    self.carry_out(effect, &app);
                }
                is_stale = true;
            }
            tokio::select! {
                // Drawing comes first, or a flood of events would starve it.
                biased;
                () = tokio::time::sleep_until(next_frame), if is_stale => {
                    terminal.draw(&mut app, &mut view)?;
                    for effect in app.after_draw() {
                        self.carry_out(effect, &app);
                    }
                    is_stale = false;
                    next_frame = Instant::now() + FRAME;
                }
                () = any_signal(&mut endings) => {
                    self.paths.write_state(&app.saved());
                    return Ok(());
                }
                event = input.next() => match event {
                    Some(event) => {
                        next = input::translate(event?);
                        // Zooming resizes too.
                        if matches!(next, Some(Event::Resize { .. })) {
                            self.events.send(Event::CellSize(terminal::cell_size())).ok();
                        }
                    }
                    None => return Ok(()),
                },
                event = events.recv() => next = event,
            }
        }
    }

    fn carry_out(&mut self, effect: Effect, app: &App) {
        match effect {
            Effect::Paseo(request) => self.client.send(request),
            Effect::Job { root, job } => self.jobs.start(root, job),
            Effect::After { delay, timer } => {
                let events = self.events.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    events.send(Event::Timer(timer)).ok();
                });
            }
            Effect::Watch { root } => {
                self.watch = Some(FileWatch::start(root, self.events.clone()));
            }
            Effect::StartEditor {
                root,
                width,
                height,
            } => self.processes.start_editor(root, width, height),
            Effect::Editor { root, call } => self.processes.call_editor(&root, call),
            Effect::StopEditor { root } => self.processes.stop_editor(&root),
            Effect::StartShell {
                root,
                width,
                height,
            } => self.processes.start_shell(root, width, height),
            Effect::StopShell { root } => self.processes.stop_shell(&root),
            Effect::ShellInput { root, bytes } => self.processes.write_to_shell(&root, bytes),
            Effect::ResizeShell {
                root,
                width,
                height,
            } => self.processes.resize_shell(&root, width, height),
            Effect::OpenUrl(url) => desktop::open_url(&url),
            Effect::OpenPicture(path) => desktop::open_picture(path),
            Effect::LoadPicture(path) => {
                let events = self.events.clone();
                tokio::task::spawn_blocking(move || {
                    let picture = pictures::load(&path).ok();
                    events.send(Event::PictureLoaded { path, picture }).ok();
                });
            }
            Effect::KeepPicture { id, picture } => pictures::keep(id, &picture),
            Effect::DropPicture { id } => pictures::forget(id),
            Effect::Copy(text) => desktop::copy(text),
            Effect::SaveState => self.paths.write_state(&app.saved()),
            Effect::Quit => {}
        }
    }
}

async fn any_signal(signals: &mut [Signal; 2]) {
    let [terminate, hangup] = signals;
    tokio::select! {
        _ = terminate.recv() => {}
        _ = hangup.recv() => {}
    }
}
