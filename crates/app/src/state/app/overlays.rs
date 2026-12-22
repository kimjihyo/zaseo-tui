use zaseo_editor::{Command as EditorCommand, Position};
use zaseo_paseo::Request;
use zaseo_repo::StackCommand;

use super::super::comments::LineComment;
use super::super::job::{Effect, Job};
use super::super::list::ListCursor;
use super::super::overlay::{Confirm, Confirmed, Overlay, Picked, Picker, Prompt, Purpose};
use super::App;
use super::quick_open::parse_position;
use crate::input::key::{Code, Key};
use crate::input::keymap::BINDINGS;
use crate::input::keymap::{Context, Resolved, resolve};
use crate::input::motion::{Motion, Parsed};

/// Rows of the help screen: a title and a blank line per context, and one row
/// per shortcut.
const HELP_ROWS: usize = BINDINGS.len() + crate::input::keymap::Context::ALL.len() * 2;

impl App {
    /// The overlay is taken out while it handles the key, and put back unless
    /// the key closed it.
    pub(super) fn press_in_overlay(&mut self, key: Key) {
        let is_canceled =
            key.code == Code::Escape || (key.ctrl && key.latin().code == Code::Char('c'));
        let Some(overlay) = self.overlay.take().filter(|_| !is_canceled) else {
            return;
        };
        match overlay {
            Overlay::Confirm(confirm) => self.press_in_confirm(confirm, key),
            Overlay::Prompt(prompt) => self.press_in_prompt(prompt, key),
            Overlay::Picker(picker) => self.press_in_picker(picker, key),
            Overlay::Help(cursor) => self.press_in_help(cursor, key),
        }
    }

    fn press_in_confirm(&mut self, confirm: Confirm, key: Key) {
        match key.latin().code {
            Code::Char('y' | 'Y') | Code::Enter => self.confirm(confirm.confirmed),
            Code::Char('n' | 'N' | 'q') => {}
            _ => self.overlay = Some(Overlay::Confirm(confirm)),
        }
    }

    fn press_in_prompt(&mut self, mut prompt: Prompt, key: Key) {
        let is_newline = key.code == Code::Enter && (key.alt || key.shift)
            || (key.ctrl && key.code == Code::Char('j'));
        if is_newline && prompt.takes_lines {
            prompt.text.insert("\n");
        } else if key.code == Code::Enter {
            if !prompt.text.is_blank() || prompt.takes_nothing() {
                self.submit(prompt.purpose, prompt.text.text().trim().to_string());
            }
            return;
        } else {
            let copied = prompt.text.clip(key);
            self.effects.extend(copied.map(Effect::Copy));
            prompt.text.handle(key);
        }
        self.overlay = Some(Overlay::Prompt(prompt));
    }

    fn press_in_picker(&mut self, mut picker: Picker, key: Key) {
        if let Resolved::Action(action) = resolve(&[Context::Global], &[key.latin()])
            && self.switch_quick_open(&picker, action)
        {
            return;
        }
        let motion = match (key.latin().code, key.ctrl) {
            (Code::Enter, _) => {
                if let Some(item) = picker.selected() {
                    let value = item.value.clone();
                    let line = picker.typed_line().and_then(parse_position);
                    self.pick(value, line);
                }
                return;
            }
            (Code::Down, _) | (Code::Char('n' | 'j'), true) => Some(Motion::Down),
            (Code::Char('p'), false) if key.command => Some(Motion::Down),
            (Code::Up, _) | (Code::Char('p' | 'k'), true) => Some(Motion::Up),
            (Code::PageDown, _) => Some(Motion::PageDown),
            (Code::PageUp, _) => Some(Motion::PageUp),
            _ => None,
        };
        match motion {
            Some(motion) => {
                let count = picker.shown_count();
                picker.cursor.apply(motion, None, count);
            }
            None => {
                let copied = picker.query.clip(key);
                self.effects.extend(copied.map(Effect::Copy));
                if picker.query.handle(key) {
                    self.picker_query_changed(picker);
                    return;
                }
            }
        }
        self.overlay = Some(Overlay::Picker(picker));
    }

    fn press_in_help(&mut self, mut cursor: ListCursor, key: Key) {
        match self.motion.push(key.latin()) {
            Parsed::Motion { motion, count } => cursor.apply(motion, count, HELP_ROWS),
            Parsed::Pending => {}
            Parsed::Other => return,
        }
        self.overlay = Some(Overlay::Help(cursor));
    }

    fn confirm(&mut self, confirmed: Confirmed) {
        match confirmed {
            Confirmed::Quit => self.effects.push(Effect::Quit),
            Confirmed::TrashEntry(path) => self.start_job(Job::TrashEntry { path }),
            Confirmed::Replace(target) => self.replace(target),
            Confirmed::Restore(entry) => self.start_job(Job::Restore(entry)),
            Confirmed::ArchiveChat(agent_id) => {
                self.ask_daemon(Request::ArchiveAgent { agent_id });
            }
            Confirmed::ArchiveWorkspace(workspace_id) => {
                self.ask_daemon(Request::ArchiveWorkspace { workspace_id });
            }
            Confirmed::SubmitStack => self.run_stack("Submitting", StackCommand::Submit),
        }
    }

    fn submit(&mut self, purpose: Purpose, text: String) {
        match purpose {
            Purpose::CreateEntry => self.start_job(Job::CreateEntry { path: text }),
            Purpose::RenameEntry { from } => {
                if from != text {
                    self.start_job(Job::RenameEntry { from, to: text });
                }
            }
            Purpose::NewBranch { project_id } => self.create_worktree(project_id, text),
            Purpose::OpenDirectory => self.create_workspace(&text, None),
            Purpose::Comment {
                path,
                first_line,
                last_line,
            } => self.add_comment(LineComment {
                path,
                first_line,
                last_line,
                text,
            }),
            Purpose::Answer => self.type_answer(text),
            Purpose::SaveAs => self.command_editor(EditorCommand::SaveAs(text)),
        }
    }

    fn pick(&mut self, value: Picked, line: Option<Position>) {
        match value {
            Picked::File(path) => self.open_file(path, line, false),
            Picked::Place(path, position) => self.open_file(path, Some(position), false),
            Picked::Line(position) => self.go_to_line(position),
            Picked::Command(index) => self.run_command(index),
            Picked::Workspace(id) => {
                if let Some(workspace) = self.workspaces.find(&id).cloned() {
                    self.activate_workspace(&workspace);
                }
            }
            Picked::Project(id) => self.pick_workspace_kind(&id),
            Picked::NewBranch(project_id) => self.ask_for_branch(project_id),
            Picked::ProjectDirectory(id) => self.create_in_project(&id),
            Picked::OtherDirectory => self.ask_for_directory(),
            Picked::Model(id) => self.set_model(id),
            Picked::Thinking(id) => self.set_thinking(id),
            Picked::Mode(id) => self.set_mode(id),
        }
    }

    pub(super) fn quit(&mut self) {
        let unsaved = self.unsaved_count();
        if unsaved == 0 {
            self.effects.push(Effect::Quit);
            return;
        }
        let files = if unsaved == 1 { "file" } else { "files" };
        self.overlay = Some(Overlay::Confirm(Confirm {
            question: format!("Quit and lose the changes in {unsaved} unsaved {files}?"),
            confirmed: Confirmed::Quit,
        }));
    }

    /// Chooses a row of the open overlay with the mouse.
    pub(super) fn click_overlay_row(&mut self, index: usize) {
        if let Some(Overlay::Picker(picker)) = &mut self.overlay {
            picker.cursor.select(index);
            self.press_in_overlay(Key::plain(Code::Enter));
        }
    }
}
