use std::collections::HashSet;
use std::ops::Range;

use zaseo_repo::{FileMatches, LineMatch, SearchOptions, SearchResults};

use super::list::ListCursor;
use super::text_area::TextArea;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    CaseSensitive,
    WholeWord,
    Regex,
    Ignored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Query,
    Replacement,
    Include,
    Exclude,
}

impl Field {
    pub const ALL: [Self; 4] = [Self::Query, Self::Replacement, Self::Include, Self::Exclude];

    pub fn label(self) -> &'static str {
        match self {
            Self::Query => "Search",
            Self::Replacement => "Replace",
            Self::Include => "Include",
            Self::Exclude => "Exclude",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchRow<'a> {
    File {
        file: &'a FileMatches,
        is_collapsed: bool,
    },
    Match {
        file: &'a FileMatches,
        line: &'a LineMatch,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SearchPanel {
    pub query: TextArea,
    pub replacement: TextArea,
    pub include: TextArea,
    pub exclude: TextArea,
    /// The field being edited; the results have the keyboard otherwise.
    pub editing: Option<Field>,
    is_case_sensitive: bool,
    is_whole_word: bool,
    is_regex: bool,
    includes_ignored: bool,
    /// Tells the answer to the latest search from late ones.
    generation: u64,
    pub is_searching: bool,
    /// The search runs again after a replacement, so the cursor stays.
    keeps_place: bool,
    results: SearchResults,
    pub error: Option<String>,
    collapsed: HashSet<String>,
    pub cursor: ListCursor,
}

impl SearchPanel {
    pub fn field(&self, field: Field) -> &TextArea {
        match field {
            Field::Query => &self.query,
            Field::Replacement => &self.replacement,
            Field::Include => &self.include,
            Field::Exclude => &self.exclude,
        }
    }

    pub fn field_mut(&mut self, field: Field) -> &mut TextArea {
        match field {
            Field::Query => &mut self.query,
            Field::Replacement => &mut self.replacement,
            Field::Include => &mut self.include,
            Field::Exclude => &mut self.exclude,
        }
    }

    pub fn is_on(&self, toggle: Toggle) -> bool {
        match toggle {
            Toggle::CaseSensitive => self.is_case_sensitive,
            Toggle::WholeWord => self.is_whole_word,
            Toggle::Regex => self.is_regex,
            Toggle::Ignored => self.includes_ignored,
        }
    }

    pub fn toggle(&mut self, toggle: Toggle) {
        let flag = match toggle {
            Toggle::CaseSensitive => &mut self.is_case_sensitive,
            Toggle::WholeWord => &mut self.is_whole_word,
            Toggle::Regex => &mut self.is_regex,
            Toggle::Ignored => &mut self.includes_ignored,
        };
        *flag = !*flag;
    }

    pub fn move_field(&mut self, steps: usize) {
        let current = self.editing.unwrap_or(Field::Query);
        let index = Field::ALL
            .iter()
            .position(|field| *field == current)
            .unwrap_or_default();
        self.editing = Field::ALL.iter().cycle().nth(index + steps).copied();
    }

    /// Starts over with what is typed now. Returns the search's generation.
    pub fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.keeps_place = false;
        self.is_searching = !self.query.text().is_empty();
        if !self.is_searching {
            self.results = SearchResults::default();
            self.error = None;
        }
        self.generation
    }

    /// Looks again for the same after some of it was replaced.
    pub fn begin_again(&mut self) -> u64 {
        let generation = self.begin();
        self.keeps_place = true;
        generation
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.is_searching && self.generation == generation
    }

    pub fn options(&self) -> SearchOptions {
        SearchOptions {
            query: self.query.text().to_string(),
            is_case_sensitive: self.is_case_sensitive,
            is_whole_word: self.is_whole_word,
            is_regex: self.is_regex,
            includes_ignored: self.includes_ignored,
            include: self.include.text().to_string(),
            exclude: self.exclude.text().to_string(),
        }
    }

    pub fn finish(&mut self, generation: u64, result: Result<SearchResults, String>) {
        if !self.is_current(generation) {
            return;
        }
        self.is_searching = false;
        if !std::mem::take(&mut self.keeps_place) {
            self.collapsed.clear();
            self.cursor.select(0);
        }
        match result {
            Ok(results) => {
                self.results = results;
                self.error = None;
                let last = self.rows().len().saturating_sub(1);
                self.cursor.select(self.cursor.selected().min(last));
            }
            Err(error) => {
                self.results = SearchResults::default();
                self.error = Some(error);
            }
        }
    }

    pub fn match_count(&self) -> usize {
        self.results.files.iter().map(|file| file.lines.len()).sum()
    }

    pub fn file_count(&self) -> usize {
        self.results.files.len()
    }

    pub fn paths(&self) -> Vec<String> {
        self.results
            .files
            .iter()
            .map(|file| file.path.clone())
            .collect()
    }

    pub fn is_limited(&self) -> bool {
        self.results.is_limited
    }

    pub fn rows(&self) -> Vec<SearchRow<'_>> {
        let mut rows = Vec::new();
        for file in &self.results.files {
            let is_collapsed = self.collapsed.contains(&file.path);
            rows.push(SearchRow::File { file, is_collapsed });
            if !is_collapsed {
                rows.extend(
                    file.lines
                        .iter()
                        .map(|line| SearchRow::Match { file, line }),
                );
            }
        }
        rows
    }

    pub fn selected(&self) -> Option<SearchRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    pub fn toggle_selected_file(&mut self) {
        if let Some(SearchRow::File { file, .. }) = self.selected() {
            let path = file.path.clone();
            if !self.collapsed.remove(&path) {
                self.collapsed.insert(path);
            }
        }
    }

    pub fn expand_selected(&mut self) {
        if let Some(SearchRow::File { file, .. }) = self.selected() {
            let path = file.path.clone();
            self.collapsed.remove(&path);
        }
    }

    pub fn collapse_selected(&mut self) {
        match self.selected() {
            Some(SearchRow::File { file, .. }) => {
                let path = file.path.clone();
                self.collapsed.insert(path);
            }
            Some(SearchRow::Match { file, .. }) => {
                let path = file.path.clone();
                let index = self.rows().iter().position(
                    |row| matches!(row, SearchRow::File { file, .. } if file.path == path),
                );
                self.cursor.select(index.unwrap_or_default());
            }
            None => {}
        }
    }
}

/// How much of a line shows before its match.
const LEADING_CHARACTERS: usize = 24;

/// A matched line without its indentation, starting near its first match, and
/// where the matches are in it.
pub fn preview(line: &LineMatch) -> (String, Vec<Range<usize>>) {
    let indentation = line.text.len() - line.text.trim_start().len();
    let first = line.highlights.first().map_or(0, |range| range.start);
    let before = line.text.get(..first).unwrap_or_default();
    let near = before
        .char_indices()
        .rev()
        .nth(LEADING_CHARACTERS)
        .map_or(0, |(index, _)| index);
    let start = near.max(indentation).min(first);
    let ellipsis = if start > indentation { "…" } else { "" };
    let shown = line.text.get(start..).unwrap_or_default().trim_end();
    let shift = |offset: usize| {
        (offset.saturating_sub(start) + ellipsis.len()).min(shown.len() + ellipsis.len())
    };
    let highlights = line
        .highlights
        .iter()
        .map(|range| shift(range.start)..shift(range.end))
        .collect();
    (format!("{ellipsis}{shown}"), highlights)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, needle: &str) -> LineMatch {
        let start = text.find(needle).unwrap();
        LineMatch {
            line: 1,
            text: text.into(),
            highlights: vec![start..start + needle.len()],
        }
    }

    fn results(paths: &[&str]) -> SearchResults {
        SearchResults {
            files: paths
                .iter()
                .map(|path| FileMatches {
                    path: path.to_string(),
                    lines: vec![line("x", "x"), line("yx", "x")],
                })
                .collect(),
            is_limited: false,
        }
    }

    #[test]
    fn a_late_answer_to_an_older_search_is_dropped() {
        let mut search = SearchPanel::default();
        search.query.insert("x");
        let older = search.begin();
        let newer = search.begin();
        search.finish(older, Ok(results(&["old"])));
        assert_eq!(search.file_count(), 0);
        search.finish(newer, Ok(results(&["new"])));
        assert_eq!(search.match_count(), 2);
    }

    #[test]
    fn clearing_the_query_clears_the_results() {
        let mut search = SearchPanel::default();
        search.query.insert("x");
        let generation = search.begin();
        search.finish(generation, Ok(results(&["a"])));
        search.query.take();
        search.begin();
        assert!(search.rows().is_empty() && !search.is_searching);
    }

    #[test]
    fn a_match_collapses_to_its_file_and_then_folds_it() {
        let mut search = SearchPanel::default();
        search.query.insert("x");
        let generation = search.begin();
        search.finish(generation, Ok(results(&["a", "b"])));
        search.cursor.select(5);
        search.collapse_selected();
        assert_eq!(search.cursor.selected(), 3);
        search.collapse_selected();
        assert_eq!(search.rows().len(), 4);
    }

    #[test]
    fn previews_drop_indentation_and_start_near_the_match() {
        let (text, highlights) = preview(&line("    let needle = 1;  ", "needle"));
        assert_eq!(text, "let needle = 1;");
        assert_eq!(text.get(highlights[0].clone()), Some("needle"));
        let long = format!("{}한글 needle end", "word ".repeat(20));
        let (text, highlights) = preview(&line(&long, "needle"));
        assert!(text.starts_with('…'));
        assert_eq!(text.get(highlights[0].clone()), Some("needle"));
    }

    #[test]
    fn fields_go_around() {
        let mut search = SearchPanel::default();
        search.move_field(1);
        assert_eq!(search.editing, Some(Field::Replacement));
        search.move_field(3);
        assert_eq!(search.editing, Some(Field::Query));
    }
}
