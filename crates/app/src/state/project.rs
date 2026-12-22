use std::collections::{BTreeSet, HashMap};

use zaseo_repo::Entry;

use super::list::ListCursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectRow<'a> {
    pub entry: &'a Entry,
    pub depth: usize,
    pub is_expanded: bool,
}

impl ProjectRow<'_> {
    pub fn name(&self) -> &str {
        file_name(&self.entry.path)
    }
}

/// The file tree. Directories load when they are first expanded.
#[derive(Debug, Clone, Default)]
pub struct ProjectTree {
    directories: HashMap<String, Vec<Entry>>,
    expanded: BTreeSet<String>,
    /// Selected as soon as the directories above it have loaded.
    revealing: Option<String>,
    pub cursor: ListCursor,
}

pub fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .filter_map(|(index, _)| path.get(..index))
}

impl ProjectTree {
    pub fn is_loaded(&self) -> bool {
        self.directories.contains_key("")
    }

    pub fn rows(&self) -> Vec<ProjectRow<'_>> {
        let mut rows = Vec::new();
        self.collect_rows("", 0, &mut rows);
        rows
    }

    fn collect_rows<'a>(&'a self, directory: &str, depth: usize, rows: &mut Vec<ProjectRow<'a>>) {
        for entry in self.directories.get(directory).into_iter().flatten() {
            let is_expanded = entry.is_directory && self.expanded.contains(&entry.path);
            rows.push(ProjectRow {
                entry,
                depth,
                is_expanded,
            });
            if is_expanded {
                self.collect_rows(&entry.path, depth + 1, rows);
            }
        }
    }

    pub fn selected(&self) -> Option<ProjectRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    /// The directory a new entry goes in: the selected one, or the one the
    /// selected file is in.
    pub fn selected_directory(&self) -> String {
        match self.selected() {
            Some(row) if row.entry.is_directory && row.is_expanded => row.entry.path.clone(),
            Some(row) => parent(&row.entry.path).to_string(),
            None => String::new(),
        }
    }

    /// Everything that shows, to load again when files changed.
    pub fn shown_directories(&self) -> Vec<String> {
        std::iter::once(String::new())
            .chain(self.expanded.iter().cloned())
            .collect()
    }

    pub fn set_directory(&mut self, directory: String, entries: Vec<Entry>) {
        let selected = self.selected().map(|row| row.entry.path.clone());
        self.directories.insert(directory, entries);
        if let Some(selected) = selected {
            self.select(&selected);
        }
        self.finish_reveal();
    }

    fn select(&mut self, path: &str) -> bool {
        let index = self.rows().iter().position(|row| row.entry.path == path);
        if let Some(index) = index {
            self.cursor.select(index);
        }
        index.is_some()
    }

    fn finish_reveal(&mut self) {
        if let Some(path) = self.revealing.take()
            && !self.select(&path)
        {
            self.revealing = Some(path);
        }
    }

    /// Expands down to a path and selects it. Returns the directories that
    /// have to be loaded for that.
    pub fn reveal(&mut self, path: &str) -> Vec<String> {
        let mut missing = Vec::new();
        for directory in ancestors(path) {
            self.expanded.insert(directory.to_string());
            if !self.directories.contains_key(directory) {
                missing.push(directory.to_string());
            }
        }
        self.revealing = Some(path.to_string());
        self.finish_reveal();
        missing
    }

    /// Returns the directory if it has to be loaded.
    pub fn expand_selected(&mut self) -> Option<String> {
        let row = self.selected().filter(|row| row.entry.is_directory)?;
        let (path, was_expanded) = (row.entry.path.clone(), row.is_expanded);
        if was_expanded {
            let next = self.cursor.selected() + 1;
            let has_children = self
                .directories
                .get(&path)
                .is_some_and(|entries| !entries.is_empty());
            if has_children {
                self.cursor.select(next);
            }
            return None;
        }
        self.expanded.insert(path.clone());
        (!self.directories.contains_key(&path)).then_some(path)
    }

    pub fn collapse_selected(&mut self) {
        let Some(row) = self.selected() else {
            return;
        };
        if row.is_expanded {
            let path = row.entry.path.clone();
            self.expanded.remove(&path);
        } else {
            let parent = parent(&row.entry.path).to_string();
            self.select(&parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, is_directory: bool) -> Entry {
        Entry {
            path: path.into(),
            is_directory,
            is_ignored: false,
        }
    }

    fn tree() -> ProjectTree {
        let mut tree = ProjectTree::default();
        tree.set_directory(
            String::new(),
            vec![entry("src", true), entry("a.rs", false)],
        );
        tree
    }

    fn shown(tree: &ProjectTree) -> Vec<String> {
        tree.rows()
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let mark = if index == tree.cursor.selected() {
                    ">"
                } else {
                    ""
                };
                format!("{mark}{}{}", "  ".repeat(row.depth), row.name())
            })
            .collect()
    }

    #[test]
    fn revealing_a_file_opens_the_directories_above_it() {
        let mut tree = tree();
        assert_eq!(tree.reveal("src/deep/x.rs"), ["src", "src/deep"]);
        tree.set_directory("src".into(), vec![entry("src/deep", true)]);
        tree.set_directory("src/deep".into(), vec![entry("src/deep/x.rs", false)]);
        assert_eq!(shown(&tree), ["src", "  deep", ">    x.rs", "a.rs"]);
    }

    #[test]
    fn expanding_goes_in_and_collapsing_goes_out() {
        let mut tree = tree();
        assert_eq!(tree.expand_selected(), Some("src".into()));
        tree.set_directory("src".into(), vec![entry("src/x.rs", false)]);
        assert_eq!(tree.expand_selected(), None);
        assert_eq!(shown(&tree), ["src", ">  x.rs", "a.rs"]);
        assert_eq!(tree.selected_directory(), "src");
        tree.collapse_selected();
        assert_eq!(shown(&tree), [">src", "  x.rs", "a.rs"]);
        tree.collapse_selected();
        assert_eq!(shown(&tree), [">src", "a.rs"]);
    }

    #[test]
    fn the_selection_stays_on_its_file_when_others_appear() {
        let mut tree = tree();
        tree.cursor.select(1);
        tree.set_directory(
            String::new(),
            vec![entry("lib", true), entry("src", true), entry("a.rs", false)],
        );
        assert_eq!(shown(&tree), ["lib", "src", ">a.rs"]);
    }
}
