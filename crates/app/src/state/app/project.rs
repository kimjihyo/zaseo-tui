use super::super::action::Action;
use super::super::job::{Effect, Job};
use super::super::overlay::{
    Confirm, Confirmed, Overlay, Picked, Picker, PickerItem, Prompt, Purpose,
};
use super::super::text_area::TextArea;
use super::App;

impl App {
    pub(super) fn run_project_action(&mut self, action: Action) -> bool {
        match action {
            Action::PreviewRow => self.open_project_file(true),
            Action::CreateEntry => self.ask_for_new_entry(),
            Action::RenameEntry => self.ask_for_new_name(),
            Action::TrashEntry => self.ask_to_trash(),
            Action::CopyPath => {
                if let Some(path) = self.selected_entry_path() {
                    self.say(format!("Copied {path}"));
                    self.effects.push(Effect::Copy(path));
                }
            }
            _ => return false,
        }
        true
    }

    fn selected_entry_path(&self) -> Option<String> {
        Some(self.root.project.selected()?.entry.path.clone())
    }

    pub(super) fn load_directory(&mut self, directory: String) {
        self.start_job(Job::ListDirectory { directory });
    }

    pub(super) fn reload_directories(&mut self) {
        for directory in self.root.project.shown_directories() {
            self.load_directory(directory);
        }
    }

    pub(super) fn open_project_row(&mut self) {
        let Some(row) = self.root.project.selected() else {
            return;
        };
        if !row.entry.is_directory {
            self.open_project_file(false);
        } else if row.is_expanded {
            self.root.project.collapse_selected();
        } else {
            self.expand_directory();
        }
    }

    pub(super) fn expand_directory(&mut self) {
        if let Some(directory) = self.root.project.expand_selected() {
            self.load_directory(directory);
        }
    }

    pub(super) fn open_project_file(&mut self, is_preview: bool) {
        let file = self
            .root
            .project
            .selected()
            .filter(|row| !row.entry.is_directory)
            .map(|row| row.entry.path.clone());
        if let Some(path) = file {
            self.open_file(path, None, is_preview);
        }
    }

    fn ask_for_new_entry(&mut self) {
        let directory = self.root.project.selected_directory();
        let start = if directory.is_empty() {
            directory
        } else {
            format!("{directory}/")
        };
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: "New file (end with / for a directory)".to_string(),
            text: TextArea::with_text(start),
            takes_lines: false,
            purpose: Purpose::CreateEntry,
        }));
    }

    fn ask_for_new_name(&mut self) {
        if let Some(from) = self.selected_entry_path() {
            self.overlay = Some(Overlay::Prompt(Prompt {
                title: format!("Rename {from}"),
                text: TextArea::with_text(from.clone()),
                takes_lines: false,
                purpose: Purpose::RenameEntry { from },
            }));
        }
    }

    fn ask_to_trash(&mut self) {
        if let Some(path) = self.selected_entry_path() {
            self.overlay = Some(Overlay::Confirm(Confirm {
                question: format!("Move {path} to the trash?"),
                confirmed: Confirmed::TrashEntry(path),
            }));
        }
    }

    pub(super) fn find_file(&mut self) {
        self.overlay = Some(Overlay::Picker(Picker::loading("Find file")));
        self.start_job(Job::ListFiles);
    }

    pub(super) fn offer_files(&mut self, files: Vec<String>) {
        if let Some(Overlay::Picker(picker)) = &mut self.overlay
            && picker.is_loading
        {
            let items = files
                .into_iter()
                .map(|path| PickerItem {
                    label: path.clone(),
                    detail: String::new(),
                    is_current: false,
                    value: Picked::File(path),
                })
                .collect();
            picker.set_items(items);
        }
    }
}
