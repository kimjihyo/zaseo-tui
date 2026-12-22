use std::cmp::Reverse;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use unicode_segmentation::UnicodeSegmentation as _;
use zaseo_editor::Position;
use zaseo_repo::{ReplaceTarget, StatusEntry};

use super::list::ListCursor;
use super::text_area::TextArea;

/// Something drawn over the panes that takes the keyboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    Confirm(Confirm),
    Prompt(Prompt),
    Picker(Picker),
    Help(ListCursor),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    pub question: String,
    pub confirmed: Confirmed,
}

/// What happens on yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    Quit,
    TrashEntry(String),
    Replace(ReplaceTarget),
    Restore(StatusEntry),
    ArchiveChat(String),
    ArchiveWorkspace(String),
    SubmitStack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub title: String,
    pub text: TextArea,
    pub takes_lines: bool,
    pub purpose: Purpose,
}

impl Prompt {
    /// Whether nothing typed is an answer too.
    pub fn takes_nothing(&self) -> bool {
        matches!(self.purpose, Purpose::NewBranch { .. })
    }
}

/// What the typed text is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    CreateEntry,
    RenameEntry {
        from: String,
    },
    NewBranch {
        project_id: String,
    },
    OpenDirectory,
    Comment {
        path: String,
        first_line: u32,
        last_line: u32,
    },
    Answer,
    SaveAs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerItem {
    pub label: String,
    /// Follows the label.
    pub description: String,
    /// Stands at the end of the row.
    pub note: String,
    pub is_current: bool,
    pub value: Picked,
}

pub const RECENT: &str = "recently opened";

impl PickerItem {
    pub fn new(label: impl Into<String>, value: Picked) -> Self {
        Self {
            label: label.into(),
            description: String::new(),
            note: String::new(),
            is_current: false,
            value,
        }
    }

    /// A file by its name, which says more than where it is.
    pub fn file(path: String) -> Self {
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let item = Self::new(name, Picked::File(String::new())).described(directory);
        Self {
            value: Picked::File(path),
            ..item
        }
    }

    pub fn described(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn noted(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn current(mut self, is_current: bool) -> Self {
        self.is_current = is_current;
        self
    }
}

/// An item that matches, with the graphemes that do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Match {
    index: usize,
    label: Vec<usize>,
    description: Vec<usize>,
}

/// An item as it shows.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    pub item: &'a PickerItem,
    pub label_matches: &'a [usize],
    pub description_matches: &'a [usize],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    File(String),
    Place(String, Position),
    Line(Position),
    /// An index into the shortcuts.
    Command(usize),
    Workspace(String),
    /// The project of a new workspace.
    Project(String),
    /// A new workspace on a branch of its own.
    NewBranch(String),
    /// A new workspace in the project's own directory.
    ProjectDirectory(String),
    OtherDirectory,
    Model(String),
    Thinking(String),
    Mode(String),
}

/// What a list offers. All but the first are asked for by how the text
/// starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKind {
    Choice,
    Files,
    Commands,
    Symbols,
    WorkspaceSymbols,
    Line,
    Problems,
    References,
}

impl PickerKind {
    const PREFIXED: [Self; 4] = [
        Self::Commands,
        Self::Symbols,
        Self::WorkspaceSymbols,
        Self::Line,
    ];

    pub fn prefix(self) -> &'static str {
        match self {
            Self::Commands => ">",
            Self::Symbols => "@",
            Self::WorkspaceSymbols => "#",
            Self::Line => ":",
            Self::Choice | Self::Files | Self::Problems | Self::References => "",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Choice => "",
            Self::Files => "Go to file · > command · @ symbol · # project symbol · : line",
            Self::Commands => "Run a command",
            Self::Symbols => "Go to symbol in this file",
            Self::WorkspaceSymbols => "Go to symbol in the project",
            Self::Line => "Go to line",
            Self::Problems => "Problems in open files",
            Self::References => "References",
        }
    }
}

/// A list narrowed by typing.
#[derive(Debug, Clone, PartialEq)]
pub struct Picker {
    pub title: &'static str,
    pub kind: PickerKind,
    pub query: TextArea,
    pub is_loading: bool,
    items: Vec<PickerItem>,
    /// The best one first.
    matches: Vec<Match>,
    pub cursor: ListCursor,
}

const MAX_MATCHES: usize = 500;

impl Picker {
    pub fn new(title: &'static str, items: Vec<PickerItem>) -> Self {
        let mut picker = Self {
            title,
            kind: PickerKind::Choice,
            query: TextArea::default(),
            is_loading: false,
            items: Vec::new(),
            matches: Vec::new(),
            cursor: ListCursor::default(),
        };
        picker.set_items(items);
        picker
    }

    /// An empty list that still loads, with this text typed.
    pub fn quick_open(kind: PickerKind, query: TextArea) -> Self {
        Self {
            kind,
            query,
            is_loading: true,
            ..Self::new(kind.title(), Vec::new())
        }
    }

    /// What the text now asks for.
    pub fn kind_for_query(&self) -> PickerKind {
        if matches!(
            self.kind,
            PickerKind::Choice | PickerKind::Problems | PickerKind::References
        ) {
            return self.kind;
        }
        let text = self.query.text();
        PickerKind::PREFIXED
            .into_iter()
            .find(|kind| text.starts_with(kind.prefix()))
            .unwrap_or(PickerKind::Files)
    }

    /// The text to look for: without the prefix, and for a file without the
    /// line after its name.
    pub fn pattern(&self) -> &str {
        let text = self.query.text();
        let text = text.strip_prefix(self.kind.prefix()).unwrap_or(text);
        let name = match (self.kind, text.split_once(':')) {
            (PickerKind::Files, Some((name, _))) => name,
            _ => text,
        };
        name.trim()
    }

    /// The line typed after a file's name, as in `main.rs:12`.
    pub fn typed_line(&self) -> Option<&str> {
        let (_, line) = self.query.text().split_once(':')?;
        (self.kind == PickerKind::Files).then_some(line)
    }

    pub fn set_items(&mut self, items: Vec<PickerItem>) {
        self.is_loading = false;
        self.items = items;
        self.filter();
        let current = self.shown().position(|shown| shown.item.is_current);
        self.cursor.select(current.unwrap_or_default());
    }

    pub fn filter(&mut self) {
        self.cursor.select(0);
        let query = self.pattern();
        if query.is_empty() || self.kind == PickerKind::Line {
            let all = 0..self.items.len().min(MAX_MATCHES);
            let whole = |index| Match {
                index,
                ..Match::default()
            };
            self.matches = all.map(whole).collect();
            return;
        }
        let mut search = Search::new(query);
        let mut ranked: Vec<(Rank, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| Some((search.rank(item)?, index)))
            .collect();
        ranked.sort_unstable();
        ranked.truncate(MAX_MATCHES);
        let find = |(_, index): (Rank, usize)| Some(search.find(index, self.items.get(index)?));
        self.matches = ranked.into_iter().filter_map(find).collect();
    }

    pub fn shown(&self) -> impl Iterator<Item = Shown<'_>> {
        self.matches.iter().filter_map(|found| {
            Some(Shown {
                item: self.items.get(found.index)?,
                label_matches: &found.label,
                description_matches: &found.description,
            })
        })
    }

    pub fn shown_count(&self) -> usize {
        self.matches.len()
    }

    pub fn selected(&self) -> Option<&PickerItem> {
        let shown = self.shown().nth(self.cursor.selected());
        shown.map(|shown| shown.item)
    }
}

/// Sorts the best match first: by name before by path, then the closest, then
/// files opened lately, then the shortest name.
type Rank = (bool, Reverse<u32>, bool, usize);

struct Search {
    pattern: Pattern,
    matcher: Matcher,
    buffer: Vec<char>,
}

impl Search {
    fn new(query: &str) -> Self {
        Self {
            pattern: Pattern::parse(query, CaseMatching::Smart, Normalization::Smart),
            matcher: Matcher::new(Config::DEFAULT.match_paths()),
            buffer: Vec::new(),
        }
    }

    fn score(&mut self, text: &str) -> Option<u32> {
        let text = Utf32Str::new(text, &mut self.buffer);
        self.pattern.score(text, &mut self.matcher)
    }

    fn rank(&mut self, item: &PickerItem) -> Option<Rank> {
        let by_name = self.score(&item.label);
        let score = by_name.or_else(|| match &item.value {
            Picked::File(path) => self.score(path),
            _ => None,
        })?;
        // Other lists come in an order that means something.
        let length = match item.value {
            Picked::File(_) => item.label.len(),
            _ => 0,
        };
        Some((
            by_name.is_none(),
            Reverse(score),
            item.note != RECENT,
            length,
        ))
    }

    /// The graphemes of a text that match, none if the text as a whole
    /// doesn't.
    fn positions(&mut self, text: &str) -> Vec<usize> {
        let mut positions = Vec::new();
        let text = Utf32Str::new(text, &mut self.buffer);
        let score = self
            .pattern
            .indices(text, &mut self.matcher, &mut positions);
        if score.is_none() {
            // Some of the words can have matched.
            return Vec::new();
        }
        positions.sort_unstable();
        positions.dedup();
        let positions = positions.into_iter().map(usize::try_from);
        positions.filter_map(Result::ok).collect()
    }

    fn find(&mut self, index: usize, item: &PickerItem) -> Match {
        let label = self.positions(&item.label);
        let path = match &item.value {
            Picked::File(path) if label.is_empty() => path,
            _ => {
                return Match {
                    index,
                    label,
                    description: Vec::new(),
                };
            }
        };
        let name_start = path.graphemes(true).count() - item.label.graphemes(true).count();
        let positions = self.positions(path).into_iter();
        let (description, label): (Vec<_>, Vec<_>) =
            positions.partition(|position| *position < name_start);
        Match {
            index,
            label: label.into_iter().map(|it| it - name_start).collect(),
            description,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> PickerItem {
        PickerItem::file(path.into())
    }

    /// The files found, with what matches in brackets.
    fn found(paths: &[&str], query: &str) -> Vec<String> {
        let mut picker = Picker::new("Files", paths.iter().copied().map(file).collect());
        picker.query.insert(query);
        picker.filter();
        let mark = |text: &str, matches: &[usize]| -> String {
            let characters = text.chars().enumerate();
            let marked = characters.map(|(index, character)| {
                if matches.contains(&index) {
                    format!("[{character}]")
                } else {
                    character.to_string()
                }
            });
            marked.collect::<String>().replace("][", "")
        };
        let row = |shown: Shown| {
            let name = mark(&shown.item.label, shown.label_matches);
            let directory = mark(&shown.item.description, shown.description_matches);
            format!("{name} {directory}")
        };
        picker.shown().map(row).collect()
    }

    #[test]
    fn a_name_that_matches_goes_before_a_path_that_does() {
        let paths = ["main/readme.md", "src/main_window.rs", "src/main.rs"];
        assert_eq!(
            found(&paths, "main"),
            ["[main].rs src", "[main]_window.rs src", "readme.md [main]"]
        );
        assert_eq!(found(&paths, "zzz"), [""; 0]);
    }

    #[test]
    fn a_query_can_span_the_directory_and_the_name() {
        let paths = ["한글/dialog/view.rs", "dialog.rs"];
        assert_eq!(found(&paths, "log/vi"), ["[vi]ew.rs 한글/dia[log]"]);
        assert_eq!(found(&paths, "view dialog"), ["[view].rs 한글/[dialog]"]);
    }

    #[test]
    fn files_opened_lately_win_a_tie() {
        let lately = file("b/dialog.rs").noted(RECENT);
        let items = vec![file("a/dialog.rs"), lately.clone()];
        let mut picker = Picker::new("Files", items);
        picker.query.insert("dialog");
        picker.filter();
        assert_eq!(picker.selected(), Some(&lately));
    }

    #[test]
    fn the_current_choice_starts_selected() {
        let mut items = ["a", "b"].map(file).to_vec();
        items[1].is_current = true;
        assert_eq!(Picker::new("", items).cursor.selected(), 1);
    }
}
