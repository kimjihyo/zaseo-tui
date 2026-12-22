use std::collections::{BTreeMap, HashMap, HashSet};

use zaseo_repo::{FileDiff, PullRequest, PullRequestOverview, Stack, StackBranch};

use super::list::ListCursor;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PullRequestRow<'a> {
    PullRequest(&'a PullRequest),
    Branch(&'a StackBranch),
    Trunk(&'a str),
}

#[derive(Debug, Clone, Default)]
pub struct PullRequestPanel {
    overview: Option<Result<PullRequestOverview, String>>,
    viewed: HashMap<u64, HashSet<String>>,
    pub is_loading: bool,
    pub busy: Option<&'static str>,
    pub cursor: ListCursor,
    pub review: Option<Review>,
}

impl PullRequestPanel {
    pub fn overview(&self) -> Option<&PullRequestOverview> {
        self.overview.as_ref()?.as_ref().ok()
    }

    pub fn error(&self) -> Option<&str> {
        self.overview.as_ref()?.as_ref().err().map(String::as_str)
    }

    pub fn is_loaded(&self) -> bool {
        self.overview.is_some()
    }

    pub fn set_overview(&mut self, overview: Result<PullRequestOverview, String>) {
        self.is_loading = false;
        // A failed refresh says less than what already shows.
        if overview.is_ok() || self.overview().is_none() {
            self.overview = Some(overview);
        }
    }

    pub fn stack(&self) -> Option<&Stack> {
        self.overview()?.stack.as_ref()
    }

    /// The pull request, then its stack with the top first.
    pub fn rows(&self) -> Vec<PullRequestRow<'_>> {
        let Some(overview) = self.overview() else {
            return Vec::new();
        };
        let mut rows: Vec<_> = overview
            .pull_request
            .iter()
            .map(PullRequestRow::PullRequest)
            .collect();
        if let Some(stack) = &overview.stack {
            rows.extend(stack.branches.iter().rev().map(PullRequestRow::Branch));
            rows.push(PullRequestRow::Trunk(&stack.trunk));
        }
        rows
    }

    pub fn selected(&self) -> Option<PullRequestRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    /// The number of the selected row's pull request.
    pub fn selected_number(&self) -> Option<u64> {
        match self.selected()? {
            PullRequestRow::PullRequest(pull_request) => Some(pull_request.number),
            PullRequestRow::Branch(branch) => branch.number,
            PullRequestRow::Trunk(_) => None,
        }
    }

    /// The selected row's page on GitHub. Every pull request of a stack is in
    /// the same repository.
    pub fn selected_url(&self) -> Option<String> {
        let number = match &self.review {
            Some(review) => review.number,
            None => self.selected_number()?,
        };
        let url = &self.overview()?.pull_request.as_ref()?.url;
        let (repository, _) = url.rsplit_once('/')?;
        Some(format!("{repository}/{number}"))
    }

    pub fn open_review(&mut self, number: u64) {
        self.review = Some(Review::new(number));
    }

    pub fn is_viewed(&self, path: &str) -> bool {
        self.review.as_ref().is_some_and(|review| {
            self.viewed
                .get(&review.number)
                .is_some_and(|viewed| viewed.contains(path))
        })
    }

    pub fn viewed_count(&self) -> usize {
        let review = self.review.as_ref();
        review
            .and_then(|review| self.viewed.get(&review.number))
            .map_or(0, HashSet::len)
    }

    /// Marks the selected file, or takes the mark away.
    pub fn toggle_viewed(&mut self) {
        let Some(review) = &mut self.review else {
            return;
        };
        let Some(path) = review.selected_file().map(|file| file.path.clone()) else {
            return;
        };
        let viewed = self.viewed.entry(review.number).or_default();
        if !viewed.remove(&path) {
            viewed.insert(path);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewRow<'a> {
    Directory {
        path: &'a str,
        /// A run of directories with nothing else in them shows as one.
        label: &'a str,
        depth: usize,
        is_collapsed: bool,
    },
    File {
        file: &'a FileDiff,
        depth: usize,
    },
}

/// The changed files of a pull request, as GitHub's "Files changed" lists them.
#[derive(Debug, Clone, Default)]
pub struct Review {
    pub number: u64,
    files: Option<Vec<FileDiff>>,
    collapsed: HashSet<String>,
    pub cursor: ListCursor,
}

#[derive(Default)]
struct Directory<'a> {
    directories: BTreeMap<&'a str, Directory<'a>>,
    files: Vec<&'a FileDiff>,
}

impl Review {
    fn new(number: u64) -> Self {
        Self {
            number,
            ..Self::default()
        }
    }

    pub fn files(&self) -> Option<&[FileDiff]> {
        self.files.as_deref()
    }

    pub fn set_files(&mut self, files: Vec<FileDiff>) {
        self.files = Some(files);
        let first_file = self
            .rows()
            .iter()
            .position(|row| matches!(row, ReviewRow::File { .. }));
        self.cursor.select(first_file.unwrap_or_default());
    }

    pub fn rows(&self) -> Vec<ReviewRow<'_>> {
        let mut root = Directory::default();
        for file in self.files.iter().flatten() {
            let mut directory = &mut root;
            for (index, _) in file.path.match_indices('/') {
                let path = file.path.get(..index).unwrap_or_default();
                directory = directory.directories.entry(path).or_default();
            }
            directory.files.push(file);
        }
        let mut rows = Vec::new();
        self.collect_rows(&root, 0, 0, &mut rows);
        rows
    }

    fn collect_rows<'a>(
        &self,
        directory: &Directory<'a>,
        prefix: usize,
        depth: usize,
        rows: &mut Vec<ReviewRow<'a>>,
    ) {
        for (path, child) in &directory.directories {
            let (mut path, mut child) = (*path, child);
            while child.files.is_empty()
                && child.directories.len() == 1
                && let Some((only_path, only)) = child.directories.iter().next()
            {
                (path, child) = (*only_path, only);
            }
            let is_collapsed = self.collapsed.contains(path);
            rows.push(ReviewRow::Directory {
                path,
                label: path.get(prefix..).unwrap_or(path),
                depth,
                is_collapsed,
            });
            if !is_collapsed {
                self.collect_rows(child, path.len() + 1, depth + 1, rows);
            }
        }
        rows.extend(
            directory
                .files
                .iter()
                .map(|file| ReviewRow::File { file, depth }),
        );
    }

    pub fn selected(&self) -> Option<ReviewRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    pub fn selected_file(&self) -> Option<&FileDiff> {
        match self.selected()? {
            ReviewRow::File { file, .. } => Some(file),
            ReviewRow::Directory { .. } => None,
        }
    }

    pub fn toggle_selected_directory(&mut self) {
        if let Some(ReviewRow::Directory { path, .. }) = self.selected() {
            let path = path.to_string();
            if !self.collapsed.remove(&path) {
                self.collapsed.insert(path);
            }
        }
    }

    pub fn expand_selected(&mut self) {
        if let Some(ReviewRow::Directory { path, .. }) = self.selected() {
            let path = path.to_string();
            self.collapsed.remove(&path);
        }
    }

    pub fn collapse_selected(&mut self) {
        let path = match self.selected() {
            Some(ReviewRow::Directory {
                path,
                is_collapsed: false,
                ..
            }) => {
                let path = path.to_string();
                self.collapsed.insert(path);
                return;
            }
            Some(ReviewRow::Directory { path, .. }) => path.to_string(),
            Some(ReviewRow::File { file, .. }) => file.path.clone(),
            None => return,
        };
        let above = |row: &ReviewRow| {
            matches!(row, ReviewRow::Directory { path: directory, .. }
                if path.strip_prefix(directory).is_some_and(|rest| rest.starts_with('/')))
        };
        let index = self.rows().iter().rposition(above);
        if let Some(index) = index {
            self.cursor.select(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zaseo_repo::Change;

    fn file(path: &str) -> FileDiff {
        FileDiff {
            path: path.into(),
            change: Change::Modified,
            is_binary: false,
            additions: 0,
            deletions: 0,
            lines: Vec::new(),
        }
    }

    fn panel(paths: &[&str]) -> PullRequestPanel {
        let mut panel = PullRequestPanel::default();
        panel.open_review(7);
        let files = paths.iter().map(|path| file(path)).collect();
        panel.review.as_mut().unwrap().set_files(files);
        panel
    }

    fn shown(review: &Review) -> Vec<String> {
        review
            .rows()
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let mark = if index == review.cursor.selected() {
                    ">"
                } else {
                    ""
                };
                match row {
                    ReviewRow::Directory { label, depth, .. } => {
                        format!("{mark}{}{label}/", "  ".repeat(*depth))
                    }
                    ReviewRow::File { file, depth } => {
                        let name = super::super::project::file_name(&file.path);
                        format!("{mark}{}{name}", "  ".repeat(*depth))
                    }
                }
            })
            .collect()
    }

    #[test]
    fn files_form_a_tree_with_lone_directories_joined() {
        let panel = panel(&["README.md", "src/a/b/x.rs", "src/a/b/y.rs", "src/c.rs"]);
        let review = panel.review.as_ref().unwrap();
        assert_eq!(
            shown(review),
            [
                "src/",
                "  a/b/",
                ">    x.rs",
                "    y.rs",
                "  c.rs",
                "README.md"
            ]
        );
    }

    #[test]
    fn collapsing_goes_to_the_directory_and_then_folds_it() {
        let mut panel = panel(&["src/x.rs", "z.rs"]);
        let review = panel.review.as_mut().unwrap();
        review.collapse_selected();
        review.collapse_selected();
        assert_eq!(shown(review), [">src/", "z.rs"]);
        review.expand_selected();
        assert_eq!(shown(review), [">src/", "  x.rs", "z.rs"]);
    }

    #[test]
    fn viewed_files_are_remembered_per_pull_request() {
        let mut panel = panel(&["a.rs", "b.rs"]);
        panel.toggle_viewed();
        assert!(panel.is_viewed("a.rs"));
        assert_eq!(panel.viewed_count(), 1);
        panel.open_review(8);
        assert!(!panel.is_viewed("a.rs"));
        panel.open_review(7);
        assert!(panel.is_viewed("a.rs"));
    }

    #[test]
    fn a_failed_refresh_keeps_what_shows() {
        let mut panel = PullRequestPanel::default();
        panel.set_overview(Ok(PullRequestOverview::default()));
        panel.set_overview(Err("offline".into()));
        assert_eq!(panel.error(), None);
        assert!(panel.overview().is_some());
    }
}
