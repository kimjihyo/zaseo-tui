use std::collections::{HashMap, HashSet};

use zaseo_repo::{ChangedFile, Commit, History};

use super::list::ListCursor;

pub const PAGE: usize = 200;
/// How close to the end the selection gets before more commits load.
const LOOKAHEAD: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommitRow<'a> {
    Commit {
        commit: &'a Commit,
        is_expanded: bool,
    },
    File {
        commit: &'a Commit,
        file: &'a ChangedFile,
    },
    /// The commit's files haven't arrived yet.
    Loading(&'a Commit),
}

#[derive(Debug, Clone, Default)]
pub struct Commits {
    history: Option<History>,
    limit: usize,
    expanded: HashSet<String>,
    files: HashMap<String, Vec<ChangedFile>>,
    pub cursor: ListCursor,
}

impl Commits {
    pub fn is_loaded(&self) -> bool {
        self.history.is_some()
    }

    pub fn limit(&self) -> usize {
        self.limit.max(PAGE)
    }

    pub fn set_history(&mut self, history: History) {
        let selected = self.selected().map(|row| match row {
            CommitRow::Commit { commit, .. }
            | CommitRow::File { commit, .. }
            | CommitRow::Loading(commit) => commit.sha.clone(),
        });
        let was_at_top = self.cursor.selected() == 0;
        self.history = Some(history);
        if let Some(selected) = selected.filter(|_| !was_at_top) {
            self.select_commit(&selected);
        }
    }

    pub fn set_files(&mut self, sha: String, files: Vec<ChangedFile>) {
        self.files.insert(sha, files);
    }

    fn select_commit(&mut self, sha: &str) {
        let is_wanted =
            |row: &CommitRow| matches!(row, CommitRow::Commit { commit, .. } if commit.sha == sha);
        let index = self.rows().iter().position(is_wanted);
        if let Some(index) = index {
            self.cursor.select(index);
        }
    }

    pub fn rows(&self) -> Vec<CommitRow<'_>> {
        let commits = self.history.iter().flat_map(|history| &history.commits);
        let mut rows = Vec::new();
        for commit in commits {
            let is_expanded = self.expanded.contains(&commit.sha);
            rows.push(CommitRow::Commit {
                commit,
                is_expanded,
            });
            if is_expanded {
                match self.files.get(&commit.sha) {
                    Some(files) => {
                        rows.extend(files.iter().map(|file| CommitRow::File { commit, file }));
                    }
                    None => rows.push(CommitRow::Loading(commit)),
                }
            }
        }
        rows
    }

    pub fn selected(&self) -> Option<CommitRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    /// Opens the selected commit. Returns its parent and id if its files have
    /// to be loaded.
    pub fn expand_selected(&mut self) -> Option<(Option<String>, String)> {
        let CommitRow::Commit { commit, .. } = self.selected()? else {
            return None;
        };
        let (parent, sha) = (commit.parents.first().cloned(), commit.sha.clone());
        self.expanded.insert(sha.clone());
        (!self.files.contains_key(&sha)).then_some((parent, sha))
    }

    pub fn collapse_selected(&mut self) {
        let sha = match self.selected() {
            Some(
                CommitRow::Commit { commit, .. }
                | CommitRow::File { commit, .. }
                | CommitRow::Loading(commit),
            ) => commit.sha.clone(),
            None => return,
        };
        self.expanded.remove(&sha);
        self.select_commit(&sha);
    }

    /// The larger limit to load with once the selection nears the end.
    pub fn next_limit(&mut self) -> Option<usize> {
        let history = self.history.as_ref().filter(|history| history.has_more)?;
        let loaded = history.commits.len();
        let is_near_end = self.cursor.selected() + LOOKAHEAD >= self.rows().len();
        let limit = loaded + PAGE;
        if !is_near_end || self.limit == limit {
            return None;
        }
        self.limit = limit;
        Some(limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zaseo_repo::{Change, GraphRow};

    fn commit(sha: &str) -> Commit {
        Commit {
            sha: sha.into(),
            parents: vec![format!("{sha}-parent")],
            author: String::new(),
            time: 0,
            subject: String::new(),
            badges: Vec::new(),
            tags: Vec::new(),
            graph: GraphRow::default(),
        }
    }

    fn commits(count: usize, has_more: bool) -> Commits {
        let mut commits = Commits::default();
        commits.set_history(History {
            commits: (0..count).map(|index| commit(&index.to_string())).collect(),
            has_more,
        });
        commits
    }

    #[test]
    fn a_commit_opens_into_its_files() {
        let mut commits = commits(2, false);
        assert_eq!(
            commits.expand_selected(),
            Some((Some("0-parent".into()), "0".into()))
        );
        assert!(matches!(commits.rows()[1], CommitRow::Loading(_)));
        let file = ChangedFile {
            path: "a.rs".into(),
            change: Change::Modified,
        };
        commits.set_files("0".into(), vec![file]);
        assert!(matches!(commits.rows()[1], CommitRow::File { .. }));
        assert_eq!(commits.expand_selected(), None);
        commits.cursor.select(1);
        commits.collapse_selected();
        assert_eq!((commits.rows().len(), commits.cursor.selected()), (2, 0));
    }

    #[test]
    fn more_commits_load_once_near_the_end() {
        let mut commits = commits(100, true);
        assert_eq!(commits.next_limit(), None);
        commits.cursor.select(70);
        assert_eq!(commits.next_limit(), Some(300));
        assert_eq!(commits.next_limit(), None);
    }

    #[test]
    fn new_commits_keep_the_selected_one() {
        let mut commits = commits(3, false);
        commits.cursor.select(1);
        commits.set_history(History {
            commits: ["new", "0", "1", "2"].map(commit).to_vec(),
            has_more: false,
        });
        assert_eq!(commits.cursor.selected(), 2);
    }
}
