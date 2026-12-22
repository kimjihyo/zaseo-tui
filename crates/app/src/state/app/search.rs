use std::time::Duration;

use zaseo_editor::Position;

use super::super::action::Action;
use super::super::event::Timer;
use super::super::job::{Effect, Job};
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
            _ => return false,
        }
        true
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
