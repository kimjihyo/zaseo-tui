use std::time::Duration;

use zaseo_editor::Position;
use zaseo_repo::ReplaceTarget;

use super::super::action::Action;
use super::super::event::Timer;
use super::super::job::{Effect, Job};
use super::super::overlay::{Confirm, Confirmed, Overlay};
use super::super::panel::Panel;
use super::super::search::{Field, SearchRow};
use super::App;

/// Waits for typing to pause.
const DEBOUNCE: Duration = Duration::from_millis(250);

impl App {
    pub(super) fn run_search_action(&mut self, action: Action) -> bool {
        match action {
            Action::FocusQuery => self.focus_query(),
            Action::NextField => self.root.search.move_field(1),
            Action::PreviousField => self.root.search.move_field(Field::ALL.len() - 1),
            Action::ToggleSearch(toggle) => {
                self.root.search.toggle(toggle);
                self.schedule_search();
            }
            Action::ReplaceInProject => {
                self.show_panel(Panel::Search);
                if !self.root.search.query.text().is_empty() {
                    self.root.search.editing = Some(Field::Replacement);
                }
            }
            Action::ReplaceSelected => self.replace_selected(),
            Action::ReplaceAll => self.ask_to_replace(self.root.search.paths()),
            _ => return false,
        }
        true
    }

    fn replace_selected(&mut self) {
        let target = match self.root.search.selected() {
            Some(SearchRow::File { file, .. }) => {
                let path = file.path.clone();
                self.ask_to_replace(vec![path]);
                return;
            }
            Some(SearchRow::Match { file, line }) => ReplaceTarget::Line {
                path: file.path.clone(),
                line: line.clone(),
            },
            None => return,
        };
        self.replace(target);
    }

    fn ask_to_replace(&mut self, paths: Vec<String>) {
        if paths.is_empty() || !self.can_replace() {
            return;
        }
        let search = &self.root.search;
        let (query, replacement) = (search.query.text(), search.replacement.text());
        let files = match paths.as_slice() {
            [path] => path.clone(),
            paths => format!("{} files", paths.len()),
        };
        self.overlay = Some(Overlay::Confirm(Confirm {
            question: format!("Replace “{query}” with “{replacement}” in {files}?"),
            confirmed: Confirmed::Replace(ReplaceTarget::Files(paths)),
        }));
    }

    /// What is replaced has to be what the list shows and what is on the disk.
    fn can_replace(&mut self) -> bool {
        if self.root.editor.unsaved_count > 0 {
            self.complain("Save the open files first");
        } else if self.root.search.is_searching {
            self.complain("Still searching");
        } else {
            return true;
        }
        false
    }

    pub(super) fn replace(&mut self, target: ReplaceTarget) {
        if self.can_replace() {
            self.start_job(Job::Replace {
                options: self.root.search.options(),
                replacement: self.root.search.replacement.text().to_string(),
                target,
            });
        }
    }

    pub(super) fn finish_replacing(&mut self, count: usize) {
        let matches = if count == 1 { "match" } else { "matches" };
        self.say(format!("Replaced {count} {matches}"));
        self.refresh_shown_files();
        let generation = self.root.search.begin_again();
        self.run_search(generation);
    }

    pub(super) fn focus_query(&mut self) {
        self.root.search.editing = Some(Field::Query);
    }

    pub(super) fn schedule_search(&mut self) {
        let generation = self.root.search.begin();
        self.effects.push(Effect::After {
            delay: DEBOUNCE,
            timer: Timer::Search(generation),
        });
    }

    pub(super) fn run_search(&mut self, generation: u64) {
        if self.root.search.is_current(generation) {
            let options = self.root.search.options();
            self.start_job(Job::Search {
                generation,
                options,
            });
        }
    }

    pub(super) fn open_search_row(&mut self) {
        if let Some(SearchRow::File { .. }) = self.root.search.selected() {
            self.root.search.toggle_selected_file();
        } else {
            self.open_match(false);
        }
    }

    pub(super) fn open_match(&mut self, is_preview: bool) {
        let Some(SearchRow::Match { file, line }) = self.root.search.selected() else {
            return;
        };
        let column = line.highlights.first().map_or(0, |range| range.start);
        let position = Position {
            line: line.line,
            column: u32::try_from(column).unwrap_or_default() + 1,
        };
        let path = file.path.clone();
        self.open_file(path, Some(position), is_preview);
    }
}
