use std::path::Path;

use zaseo_editor::{
    Command, CommentMark, Direction as EditorDirection, Event as EditorEvent, Position,
};
use zaseo_shell::{Event as ShellEvent, Screen};

use super::super::action::Action;
use super::super::comments::{self, LineComment};
use super::super::job::{EditorCall, Effect};
use super::super::overlay::{Overlay, Prompt, Purpose};
use super::super::panel::Panel;
use super::super::panes::{Direction, Focus, Pane};
use super::super::root::{EditorPane, ShellPane};
use super::super::text_area::TextArea;
use super::App;

const TERMINAL_PAGE: isize = 10;
/// ctrl-l, which shells answer with an empty screen.
const CLEAR_SCREEN: u8 = 0x0c;

impl App {
    pub(super) fn run_editor_action(&mut self, action: Action) -> bool {
        match action {
            Action::AddComment => {
                if self.is_editor_running() {
                    self.command_editor(Command::AskSelection);
                }
            }
            Action::SendComments => self.send_comments(),
            Action::DiscardComments => {
                self.root.comments.clear();
                self.show_comments();
            }
            Action::ScrollTerminalUp => self.scroll_shell(TERMINAL_PAGE),
            Action::ScrollTerminalDown => self.scroll_shell(-TERMINAL_PAGE),
            Action::ClearTerminal => {
                if let Some(shell) = &mut self.root.shell {
                    shell.screen.clear_history();
                }
                self.type_in_shell(vec![CLEAR_SCREEN]);
            }
            _ => return false,
        }
        true
    }

    /// Opens the editor pane if it has to. A preview leaves the keyboard where
    /// it is.
    pub(super) fn show_editor(&mut self, is_preview: bool) {
        let focus = self.panes.focus();
        self.panes.focus_on(Focus::Editor);
        if is_preview {
            self.panes.focus_on(focus);
        }
    }

    pub(super) fn open_file(&mut self, path: String, position: Option<Position>, is_preview: bool) {
        self.show_editor(is_preview);
        self.command_editor(Command::Open {
            path,
            position,
            is_preview,
        });
    }

    pub(super) fn move_in_editor(&mut self, direction: Direction) {
        let direction = match direction {
            Direction::Left => EditorDirection::Left,
            Direction::Down => EditorDirection::Down,
            Direction::Up => EditorDirection::Up,
            Direction::Right => EditorDirection::Right,
        };
        self.command_editor(Command::Move(direction));
    }

    pub(super) fn hear_editor(&mut self, path: &Path, event: EditorEvent) {
        let is_shown = path == self.root_path;
        let Some(root) = self.root_at(path) else {
            return;
        };
        match event {
            EditorEvent::Redraw(changes) => {
                for change in changes {
                    root.editor.grid.apply(change);
                }
            }
            EditorEvent::ActiveFile { path, open_count } => {
                root.editor.active_file.clone_from(&path);
                root.editor.open_count = open_count;
                if let Some(path) = &path {
                    root.editor.remember(path);
                }
                if let Some(path) = path.filter(|_| is_shown) {
                    self.reveal(&path);
                }
            }
            EditorEvent::UnsavedCount(count) => root.editor.unsaved_count = count,
            EditorEvent::Activity(activity) => root.editor.activity = activity,
            EditorEvent::Exited => {
                let is_broken = root.editor.grid.width() == 0;
                root.editor = EditorPane {
                    is_broken,
                    ..EditorPane::default()
                };
            }
            EditorEvent::Failed(message) => self.complain(message),
            EditorEvent::Saved => self.refresh_files(path),
            EditorEvent::Moved {
                direction,
                did_move,
            } => {
                if is_shown && !did_move && self.panes.focus() == Focus::Editor {
                    self.panes.focus_toward(match direction {
                        EditorDirection::Left => Direction::Left,
                        EditorDirection::Down => Direction::Down,
                        EditorDirection::Up => Direction::Up,
                        EditorDirection::Right => Direction::Right,
                    });
                }
            }
            EditorEvent::Selection {
                path,
                first_line,
                last_line,
            } if is_shown => self.ask_for_comment(path, first_line, last_line),
            EditorEvent::Places { list, places } if is_shown => self.offer_places(&list, places),
            EditorEvent::NameNeeded if is_shown => self.ask_for_file_name(),
            EditorEvent::NoSelection => self.complain("Open a file to comment on it"),
            EditorEvent::Selection { .. }
            | EditorEvent::Places { .. }
            | EditorEvent::NameNeeded => {}
        }
    }

    fn reveal(&mut self, path: &str) {
        // Following the editor would move the selection out from under the
        // keyboard.
        let is_browsing = self.panes.focus() == Focus::Panel && self.panel == Panel::Project;
        if is_browsing || !self.root.project.is_loaded() {
            return;
        }
        for directory in self.root.project.reveal(path) {
            self.load_directory(directory);
        }
    }

    fn ask_for_comment(&mut self, path: String, first_line: u32, last_line: u32) {
        let comment = LineComment {
            path,
            first_line,
            last_line,
            text: String::new(),
        };
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: format!("Comment on {}", comment.location()),
            text: TextArea::default(),
            takes_lines: true,
            purpose: Purpose::Comment {
                path: comment.path,
                first_line,
                last_line,
            },
        }));
    }

    pub(super) fn add_comment(&mut self, comment: LineComment) {
        self.root.comments.push(comment);
        self.show_comments();
    }

    fn show_comments(&mut self) {
        if !self.is_editor_running() {
            return;
        }
        let marks = self
            .root
            .comments
            .iter()
            .map(|comment| CommentMark {
                path: comment.path.clone(),
                line: comment.last_line,
                text: comment.text.trim().to_string(),
            })
            .collect();
        self.command_editor(Command::ShowComments(marks));
    }

    fn send_comments(&mut self) {
        if self.root.comments.is_empty() {
            self.complain("There are no comments to send");
            return;
        }
        let addition = comments::format(&std::mem::take(&mut self.root.comments));
        self.show_comments();
        let chat = self.shown_chat();
        let draft = self.chats.draft_mut(&chat);
        *draft = TextArea::with_text(comments::append_to_draft(draft.text(), &addition));
        self.panes.focus_on(Focus::Composer);
    }

    pub(super) fn fit_shell(&mut self, root: std::path::PathBuf, width: u16, height: u16) {
        match &mut self.root.shell {
            None => {
                self.root.shell = Some(ShellPane {
                    screen: Screen::new(width, height),
                    size: (width, height),
                });
                self.effects.push(Effect::StartShell {
                    root,
                    width,
                    height,
                });
            }
            Some(shell) if shell.size != (width, height) => {
                shell.size = (width, height);
                shell.screen.resize(width, height);
                self.effects.push(Effect::ResizeShell {
                    root,
                    width,
                    height,
                });
            }
            Some(_) => {}
        }
    }

    pub(super) fn hear_shell(&mut self, path: &Path, event: ShellEvent) {
        let is_shown = path == self.root_path;
        let Some(root) = self.root_at(path) else {
            return;
        };
        match event {
            ShellEvent::Output(bytes) => {
                if let Some(shell) = &mut root.shell {
                    shell.screen.write(&bytes);
                }
            }
            ShellEvent::Exited => {
                root.shell = None;
                if is_shown && self.panes.is_open(Pane::Terminal) {
                    self.panes.toggle(Pane::Terminal);
                    // The last pane can't close, so it gets a new shell.
                    if self.panes.is_open(Pane::Terminal) {
                        self.panes.focus_on(Focus::Terminal);
                    }
                }
            }
        }
    }

    pub(super) fn type_in_shell(&mut self, bytes: Vec<u8>) {
        if let Some(shell) = &mut self.root.shell {
            shell.screen.scroll_to_end();
            self.effects.push(Effect::ShellInput {
                root: self.root_path.clone(),
                bytes,
            });
        }
    }

    pub(super) fn paste_in_shell(&mut self, text: &str) {
        let is_bracketed = self
            .root
            .shell
            .as_ref()
            .is_some_and(|shell| shell.screen.contents().bracketed_paste());
        let bytes = if is_bracketed {
            // Pasted text must not be able to end the paste itself.
            let text = text.replace("\x1b[201~", "");
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text.replace('\n', "\r")
        };
        self.type_in_shell(bytes.into_bytes());
    }

    pub(super) fn scroll_shell(&mut self, lines: isize) {
        if let Some(shell) = &mut self.root.shell {
            shell.screen.scroll(lines);
        }
    }

    pub(super) fn send_mouse_to_editor(
        &mut self,
        button: &'static str,
        action: &'static str,
        row: u16,
        column: u16,
    ) {
        if self.is_editor_running() {
            self.call_editor(EditorCall::Mouse {
                button,
                action,
                row,
                column,
            });
        }
    }
}
