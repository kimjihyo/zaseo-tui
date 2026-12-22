use std::collections::{BTreeMap, HashMap};

use zaseo_repo::{Change, Staging, Status, StatusEntry};

use super::list::ListCursor;
use super::text_area::TextArea;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Conflicts,
    Tracked,
    Untracked,
}

impl Section {
    const ALL: [Self; 3] = [Self::Conflicts, Self::Tracked, Self::Untracked];

    pub fn title(self) -> &'static str {
        match self {
            Self::Conflicts => "Conflicts",
            Self::Tracked => "Tracked",
            Self::Untracked => "Untracked",
        }
    }

    fn of(change: Change) -> Self {
        match change {
            Change::Conflicted => Self::Conflicts,
            Change::Untracked => Self::Untracked,
            _ => Self::Tracked,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeRow<'a> {
    Section {
        section: Section,
        count: usize,
        staging: Staging,
    },
    File(&'a StatusEntry),
}

#[derive(Debug, Clone, Default)]
pub struct Changes {
    status: Option<Status>,
    /// The root isn't a git repository, so there is no status to wait for.
    pub is_outside_git: bool,
    colors: HashMap<String, Change>,
    /// Working tree diffs the editor has open, to update when files change.
    open_diffs: BTreeMap<String, StatusEntry>,
    pub message: TextArea,
    pub is_writing_message: bool,
    /// What git is doing right now, such as "Pushing".
    pub busy: Option<&'static str>,
    pub cursor: ListCursor,
}

impl Changes {
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    pub fn entries(&self) -> &[StatusEntry] {
        self.status
            .as_ref()
            .map(|status| status.entries.as_slice())
            .unwrap_or_default()
    }

    /// How a file changed, or the strongest change inside a directory.
    pub fn change_of(&self, path: &str) -> Option<Change> {
        self.colors.get(path).copied()
    }

    pub fn leave_git(&mut self) {
        self.status = None;
        self.colors.clear();
        self.is_outside_git = true;
    }

    pub fn set_status(&mut self, status: Status) {
        self.is_outside_git = false;
        let selected = match self.selected() {
            Some(ChangeRow::File(entry)) => Some(entry.path.clone()),
            _ => None,
        };
        self.colors = change_colors(&status.entries);
        self.status = Some(status);
        if let Some(selected) = selected {
            let index = self
                .rows()
                .iter()
                .position(|row| matches!(row, ChangeRow::File(entry) if entry.path == selected));
            if let Some(index) = index {
                self.cursor.select(index);
            }
        }
    }

    pub fn remember_open_diff(&mut self, entry: &StatusEntry) {
        self.open_diffs.insert(entry.path.clone(), entry.clone());
    }

    /// The open diffs with their files' current state.
    pub fn open_diffs(&self) -> Vec<StatusEntry> {
        self.open_diffs
            .iter()
            .map(|(path, entry)| {
                let current = self.entries().iter().find(|entry| entry.path == *path);
                current.unwrap_or(entry).clone()
            })
            .collect()
    }

    pub fn rows(&self) -> Vec<ChangeRow<'_>> {
        let mut rows = Vec::new();
        for section in Section::ALL {
            let entries: Vec<&StatusEntry> = self
                .entries()
                .iter()
                .filter(|entry| Section::of(entry.change) == section)
                .collect();
            if entries.is_empty() {
                continue;
            }
            rows.push(ChangeRow::Section {
                section,
                count: entries.len(),
                staging: combined_staging(&entries),
            });
            rows.extend(entries.into_iter().map(ChangeRow::File));
        }
        rows
    }

    pub fn selected(&self) -> Option<ChangeRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    /// The files a stage or unstage on the selected row covers, and whether
    /// it stages.
    pub fn staging_target(&self) -> Option<(Vec<String>, bool)> {
        match self.selected()? {
            ChangeRow::File(entry) => {
                Some((vec![entry.path.clone()], entry.staging != Staging::Staged))
            }
            ChangeRow::Section {
                section, staging, ..
            } => {
                let paths = self
                    .entries()
                    .iter()
                    .filter(|entry| Section::of(entry.change) == section)
                    .map(|entry| entry.path.clone())
                    .collect();
                Some((paths, staging != Staging::Staged))
            }
        }
    }
}

fn combined_staging(entries: &[&StatusEntry]) -> Staging {
    let mut stagings = entries.iter().map(|entry| entry.staging);
    let first = stagings.next().unwrap_or(Staging::Unstaged);
    if stagings.all(|staging| staging == first) {
        first
    } else {
        Staging::Partial
    }
}

fn weight(change: Change) -> u8 {
    match change {
        Change::Conflicted => 3,
        Change::Modified | Change::Deleted | Change::Renamed => 2,
        Change::Added | Change::Untracked => 1,
    }
}

fn change_colors(entries: &[StatusEntry]) -> HashMap<String, Change> {
    let mut colors: HashMap<String, Change> = HashMap::new();
    for entry in entries {
        colors.insert(entry.path.clone(), entry.change);
        // A deletion inside a directory leaves the directory modified.
        let above = if entry.change == Change::Deleted {
            Change::Modified
        } else {
            entry.change
        };
        for (index, _) in entry.path.match_indices('/') {
            let directory = entry.path.get(..index).unwrap_or_default();
            colors
                .entry(directory.to_string())
                .and_modify(|strongest| {
                    if weight(above) > weight(*strongest) {
                        *strongest = above;
                    }
                })
                .or_insert(above);
        }
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, change: Change, staging: Staging) -> StatusEntry {
        StatusEntry {
            path: path.into(),
            change,
            staging,
        }
    }

    fn changes(entries: Vec<StatusEntry>) -> Changes {
        let mut changes = Changes::default();
        changes.set_status(Status {
            entries,
            ..Status::default()
        });
        changes
    }

    #[test]
    fn files_are_grouped_and_sections_know_their_staging() {
        let changes = changes(vec![
            entry("a", Change::Modified, Staging::Staged),
            entry("b", Change::Untracked, Staging::Unstaged),
            entry("c", Change::Modified, Staging::Unstaged),
        ]);
        let rows = changes.rows();
        assert_eq!(rows.len(), 5);
        assert_eq!(
            rows[0],
            ChangeRow::Section {
                section: Section::Tracked,
                count: 2,
                staging: Staging::Partial
            }
        );
    }

    #[test]
    fn staging_a_section_covers_its_files() {
        let mut changes = changes(vec![
            entry("a", Change::Modified, Staging::Staged),
            entry("c", Change::Modified, Staging::Unstaged),
        ]);
        assert_eq!(
            changes.staging_target(),
            Some((vec!["a".into(), "c".into()], true))
        );
        changes.cursor.select(1);
        assert_eq!(changes.staging_target(), Some((vec!["a".into()], false)));
    }

    #[test]
    fn directories_take_the_strongest_change_inside() {
        let changes = changes(vec![
            entry("src/new.rs", Change::Untracked, Staging::Unstaged),
            entry("src/deep/gone.rs", Change::Deleted, Staging::Unstaged),
        ]);
        assert_eq!(changes.change_of("src"), Some(Change::Modified));
        assert_eq!(changes.change_of("src/deep/gone.rs"), Some(Change::Deleted));
        assert_eq!(changes.change_of("lib"), None);
    }
}
