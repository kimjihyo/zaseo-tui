use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;
use zaseo_editor::{Event as EditorEvent, Options, Session};
use zaseo_shell::{Event as ShellEvent, Terminal as Shell};

use super::config::Config;
use super::paths::Paths;
use crate::state::event::Event;
use crate::state::job::EditorCall;

/// A child process and the task that passes on what it says. Dropping it ends
/// both, so nothing arrives from it afterwards.
struct Running<P> {
    process: P,
    listener: JoinHandle<()>,
}

impl<P> Drop for Running<P> {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

/// The editor and the shell of each root.
pub(super) struct Processes {
    events: UnboundedSender<Event>,
    editor: Options,
    shell_program: String,
    is_editor_checked: bool,
    editors: HashMap<PathBuf, Running<Session>>,
    shells: HashMap<PathBuf, Running<Shell>>,
}

impl Processes {
    pub(super) fn new(config: &Config, paths: &Paths, events: UnboundedSender<Event>) -> Self {
        let shell_program = config
            .terminal
            .shell
            .clone()
            .or_else(|| std::env::var("SHELL").ok())
            .unwrap_or_else(|| "/bin/sh".to_string());
        Self {
            events,
            editor: Options {
                program: config.editor.command.clone(),
                config: paths.editor_config(),
                root: PathBuf::new(),
                tools: paths.tools(),
                has_language_servers: config.editor.has_language_servers,
                width: 0,
                height: 0,
                environment: Vec::new(),
            },
            shell_program,
            is_editor_checked: false,
            editors: HashMap::new(),
            shells: HashMap::new(),
        }
    }

    /// Lets go of a process that said it ended, before the app starts another
    /// in its place.
    pub(super) fn forget_ended(&mut self, event: &Event) {
        match event {
            Event::Editor {
                root,
                event: EditorEvent::Exited,
            } => drop(self.editors.remove(root)),
            Event::Shell {
                root,
                event: ShellEvent::Exited,
            } => drop(self.shells.remove(root)),
            _ => {}
        }
    }

    fn listen<E: Send + 'static>(
        &self,
        root: PathBuf,
        mut heard: UnboundedReceiver<E>,
        wrap: impl Fn(PathBuf, E) -> Event + Send + 'static,
    ) -> JoinHandle<()> {
        let events = self.events.clone();
        tokio::spawn(async move {
            while let Some(event) = heard.recv().await {
                if events.send(wrap(root.clone(), event)).is_err() {
                    return;
                }
            }
        })
    }

    pub(super) fn start_editor(&mut self, root: PathBuf, width: u16, height: u16) {
        let options = Options {
            root: root.clone(),
            width,
            height,
            ..self.editor.clone()
        };
        let checked = if self.is_editor_checked {
            Ok(())
        } else {
            zaseo_editor::check_program(&options.program)
        };
        match checked.and_then(|()| Session::start(&options)) {
            Ok((process, heard)) => {
                self.is_editor_checked = true;
                let listener = self.listen(root.clone(), heard, |root, event| Event::Editor {
                    root,
                    event,
                });
                self.editors.insert(root, Running { process, listener });
            }
            Err(error) => {
                for event in [
                    EditorEvent::Failed(format!("{error:#}")),
                    EditorEvent::Exited,
                ] {
                    let root = root.clone();
                    self.events.send(Event::Editor { root, event }).ok();
                }
            }
        }
    }

    pub(super) fn call_editor(&mut self, root: &Path, call: EditorCall) {
        let Some(editor) = self.editors.get_mut(root) else {
            return;
        };
        let session = &mut editor.process;
        match call {
            EditorCall::Command(command) => session.run(command),
            EditorCall::Input(keys) => session.input(&keys),
            EditorCall::Paste(text) => session.paste(&text),
            EditorCall::Resize { width, height } => session.resize(width, height),
            EditorCall::Mouse {
                button,
                action,
                row,
                column,
            } => session.mouse(button, action, row, column),
        }
    }

    pub(super) fn stop_editor(&mut self, root: &Path) {
        self.editors.remove(root);
    }

    pub(super) fn start_shell(&mut self, root: PathBuf, width: u16, height: u16) {
        match Shell::start(&self.shell_program, &root, width, height) {
            Ok((process, heard)) => {
                let listener = self.listen(root.clone(), heard, |root, event| Event::Shell {
                    root,
                    event,
                });
                self.shells.insert(root, Running { process, listener });
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.events.send(Event::JobFailed { root, message }).ok();
            }
        }
    }

    pub(super) fn stop_shell(&mut self, root: &Path) {
        self.shells.remove(root);
    }

    pub(super) fn write_to_shell(&self, root: &Path, bytes: Vec<u8>) {
        if let Some(shell) = self.shells.get(root) {
            shell.process.write(bytes);
        }
    }

    pub(super) fn resize_shell(&self, root: &Path, width: u16, height: u16) {
        if let Some(shell) = self.shells.get(root) {
            shell.process.resize(width, height);
        }
    }
}
