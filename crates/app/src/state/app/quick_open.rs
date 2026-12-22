//! The list that opens files, runs commands and goes to symbols and lines.
//! What its text starts with says which.

use zaseo_editor::{Command, Place, PlaceList, Position};

use super::super::action::Action;
use super::super::job::Job;
use super::super::overlay::{Overlay, Picked, Picker, PickerItem, PickerKind, Prompt, Purpose};
use super::super::panel::Panel;
use super::super::panes::{Focus, Pane};
use super::super::root::GitTab;
use super::super::text_area::TextArea;
use super::App;
use crate::input::keymap::{BINDINGS, Binding, Context};

/// Whose shortcuts the command list offers wherever the keyboard is.
const COMMAND_CONTEXTS: [Context; 7] = [
    Context::Global,
    Context::Editor,
    Context::History,
    Context::Changes,
    Context::Commits,
    Context::PullRequest,
    Context::Workspaces,
];

impl App {
    pub(super) fn run_quick_open_action(&mut self, action: Action) -> bool {
        match action {
            Action::FindFile => self.quick_open(PickerKind::Files),
            Action::FindCommand => self.quick_open(PickerKind::Commands),
            Action::FindSymbol => self.quick_open(PickerKind::Symbols),
            Action::FindWorkspaceSymbol => self.quick_open(PickerKind::WorkspaceSymbols),
            Action::GoToLine => self.quick_open(PickerKind::Line),
            Action::ShowProblems => self.quick_open(PickerKind::Problems),
            Action::PickWorkspace => self.pick_workspace(),
            Action::FocusPane(pane) => self.focus_pane(pane),
            Action::NewFile => {
                self.show_editor(false);
                self.command_editor(Command::Run("new_file"));
            }
            Action::SaveAs => self.ask_for_file_name(),
            Action::OpenSettings => {
                let path = self.settings_path.to_string_lossy().into_owned();
                self.open_file(path, None, false);
            }
            Action::Edit(name) => {
                if self.is_editor_running() {
                    self.command_editor(Command::Run(name));
                } else {
                    self.complain("Open a file first");
                }
            }
            _ => return false,
        }
        true
    }

    /// Whether a shortcut turned the open list into another one.
    pub(super) fn switch_quick_open(&mut self, open: &Picker, action: Action) -> bool {
        let kind = match action {
            Action::FindFile => PickerKind::Files,
            Action::FindCommand => PickerKind::Commands,
            Action::FindSymbol => PickerKind::Symbols,
            Action::FindWorkspaceSymbol => PickerKind::WorkspaceSymbols,
            Action::ShowProblems => PickerKind::Problems,
            _ => return false,
        };
        if kind == open.kind {
            return false;
        }
        self.quick_open(kind);
        true
    }

    fn focus_pane(&mut self, pane: Pane) {
        match pane {
            Pane::Panel => {
                self.panes.focus_on(Focus::Panel);
                self.load_panel();
            }
            Pane::Chat => self.panes.focus_on(Focus::Composer),
            Pane::Workspaces => self.panes.focus_on(Focus::Workspaces),
            Pane::Editor => self.panes.focus_on(Focus::Editor),
            Pane::Terminal => self.panes.focus_on(Focus::Terminal),
        }
    }

    pub(super) fn ask_for_file_name(&mut self) {
        let current = self.root.editor.active_file.clone();
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: "Save as".to_string(),
            text: TextArea::with_text(current.unwrap_or_default()),
            takes_lines: false,
            purpose: Purpose::SaveAs,
        }));
    }

    fn quick_open(&mut self, kind: PickerKind) {
        let picker = Picker::quick_open(kind, TextArea::with_text(kind.prefix()));
        self.fill_quick_open(picker);
    }

    /// Follows the text of the list, which may now ask for something else.
    pub(super) fn picker_query_changed(&mut self, mut picker: Picker) {
        let kind = picker.kind_for_query();
        if kind != picker.kind {
            let picker = Picker::quick_open(kind, picker.query);
            self.fill_quick_open(picker);
            return;
        }
        match kind {
            PickerKind::Line => picker.set_items(line_items(picker.pattern())),
            PickerKind::WorkspaceSymbols => {
                picker.filter();
                self.list_places(kind, &picker);
            }
            _ => picker.filter(),
        }
        self.overlay = Some(Overlay::Picker(picker));
    }

    fn fill_quick_open(&mut self, mut picker: Picker) {
        match picker.kind {
            PickerKind::Files => self.start_job(Job::ListFiles),
            PickerKind::Commands => picker.set_items(self.command_items()),
            PickerKind::Line => picker.set_items(line_items(picker.pattern())),
            PickerKind::Symbols | PickerKind::WorkspaceSymbols | PickerKind::Problems => {
                if self.is_editor_running() {
                    self.list_places(picker.kind, &picker);
                } else {
                    picker.set_items(Vec::new());
                }
            }
            PickerKind::Choice | PickerKind::References => {}
        }
        self.overlay = Some(Overlay::Picker(picker));
    }

    fn list_places(&mut self, kind: PickerKind, picker: &Picker) {
        let list = match kind {
            PickerKind::Symbols => PlaceList::Symbols,
            PickerKind::Problems => PlaceList::Problems,
            _ => PlaceList::WorkspaceSymbols {
                query: picker.pattern().to_string(),
            },
        };
        self.command_editor(Command::List(list));
    }

    fn shown_picker(&mut self, kind: PickerKind) -> Option<&mut Picker> {
        match &mut self.overlay {
            Some(Overlay::Picker(picker)) if picker.kind == kind => Some(picker),
            _ => None,
        }
    }

    /// Files opened lately come first, but the one that shows comes last of
    /// them.
    pub(super) fn offer_files(&mut self, files: Vec<String>) {
        let recent = self.root.editor.recent_files.clone();
        let Some(picker) = self.shown_picker(PickerKind::Files) else {
            return;
        };
        let known: std::collections::HashSet<&String> = files.iter().collect();
        let mut lately: Vec<&String> = recent.iter().filter(|path| known.contains(path)).collect();
        if !lately.is_empty() {
            lately.rotate_left(1);
        }
        let others = files.iter().filter(|path| !recent.contains(path));
        let recent_count = lately.len();
        let items = lately
            .into_iter()
            .chain(others)
            .enumerate()
            .map(|(index, path)| PickerItem {
                label: path.clone(),
                detail: if index < recent_count { "recent" } else { "" }.to_string(),
                is_current: false,
                value: Picked::File(path.clone()),
            })
            .collect();
        picker.set_items(items);
    }

    pub(super) fn offer_places(&mut self, list: &PlaceList, places: Vec<Place>) {
        let kind = match list {
            PlaceList::Symbols => PickerKind::Symbols,
            PlaceList::WorkspaceSymbols { .. } => PickerKind::WorkspaceSymbols,
            PlaceList::Problems => PickerKind::Problems,
            PlaceList::References => PickerKind::References,
        };
        if kind == PickerKind::References && self.overlay.is_none() {
            let picker = Picker::quick_open(kind, TextArea::default());
            self.overlay = Some(Overlay::Picker(picker));
        }
        let Some(picker) = self.shown_picker(kind) else {
            return;
        };
        if matches!(list, PlaceList::WorkspaceSymbols { query } if query != picker.pattern()) {
            return;
        }
        let items = places.into_iter().map(|place| PickerItem {
            label: place.name,
            detail: place.detail,
            is_current: false,
            value: Picked::Place(place.path, place.position),
        });
        picker.set_items(items.collect());
    }

    fn pick_workspace(&mut self) {
        let active = self.workspaces.active().map(|active| active.id.clone());
        let items = self
            .workspaces
            .all()
            .map(|workspace| PickerItem {
                label: format!("{} · {}", workspace.project_label(), workspace.label()),
                detail: workspace.workspace_directory.clone(),
                is_current: active.as_ref() == Some(&workspace.id),
                value: Picked::Workspace(workspace.id.clone()),
            })
            .collect();
        self.overlay = Some(Overlay::Picker(Picker::new("Workspace", items)));
    }

    /// Every shortcut that means something from here, once for each action.
    fn command_items(&self) -> Vec<PickerItem> {
        let here = self.contexts();
        let mut contexts = here.clone();
        contexts.extend(COMMAND_CONTEXTS.into_iter().filter(|it| !here.contains(it)));
        let mut offered: Vec<Action> = Vec::new();
        let mut items = Vec::new();
        for context in contexts {
            for (index, binding) in BINDINGS.iter().enumerate() {
                let is_offered = binding.context == context
                    && !binding.action.is_only_a_key()
                    && !offered.contains(&binding.action);
                if is_offered {
                    offered.push(binding.action);
                    items.push(command_item(index, binding));
                }
            }
        }
        items
    }

    /// Runs a shortcut from the list, in the place it belongs to.
    pub(super) fn run_command(&mut self, index: usize) {
        let Some(binding) = BINDINGS.get(index) else {
            return;
        };
        if !self.contexts().contains(&binding.context) {
            match binding.context {
                Context::Editor => self.show_editor(false),
                Context::History => self.panes.focus_on(Focus::History),
                Context::Workspaces => self.panes.focus_on(Focus::Workspaces),
                Context::Changes => {
                    self.show_panel(Panel::Git);
                    self.show_git_tab(GitTab::Changes);
                }
                Context::Commits => {
                    self.show_panel(Panel::Git);
                    self.show_git_tab(GitTab::Commits);
                }
                Context::PullRequest => self.show_panel(Panel::PullRequest),
                _ => {}
            }
        }
        self.run(binding.action);
    }

    pub(super) fn go_to_line(&mut self, position: Position) {
        self.show_editor(false);
        self.command_editor(Command::GoTo(position));
    }
}

fn command_item(index: usize, binding: &Binding) -> PickerItem {
    let label = match binding.context {
        Context::Global | Context::Editor => binding.help.to_string(),
        context => format!("{}: {}", context.title(), binding.help),
    };
    PickerItem {
        label,
        detail: binding.keys.to_string(),
        is_current: false,
        value: Picked::Command(index),
    }
}

fn line_items(typed: &str) -> Vec<PickerItem> {
    let Some(position) = parse_position(typed) else {
        return Vec::new();
    };
    let label = match position.column {
        1 => format!("Go to line {}", position.line),
        column => format!("Go to line {}, column {column}", position.line),
    };
    vec![PickerItem {
        label,
        detail: String::new(),
        is_current: false,
        value: Picked::Line(position),
    }]
}

/// Reads `12` or `12:5`.
pub(super) fn parse_position(typed: &str) -> Option<Position> {
    let (line, column) = typed.trim().split_once(':').unwrap_or((typed.trim(), ""));
    Some(Position {
        line: line.parse().ok().filter(|line| *line > 0)?,
        column: column.parse().unwrap_or(1).max(1),
    })
}
