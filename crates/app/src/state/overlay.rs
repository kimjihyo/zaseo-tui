use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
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
    pub detail: String,
    pub is_current: bool,
    pub value: Picked,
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
    /// Indexes into `items`, best match first.
    matches: Vec<usize>,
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
        let current = self.shown().position(|item| item.is_current);
        self.cursor.select(current.unwrap_or_default());
    }

    pub fn filter(&mut self) {
        self.cursor.select(0);
        let query = self.pattern();
        if query.is_empty() || self.kind == PickerKind::Line {
            self.matches = (0..self.items.len().min(MAX_MATCHES)).collect();
            return;
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
        let mut buffer = Vec::new();
        let mut scored: Vec<(u32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let label = Utf32Str::new(&item.label, &mut buffer);
                Some((pattern.score(label, &mut matcher)?, index))
            })
            .collect();
        scored.sort_by_key(|(score, index)| (std::cmp::Reverse(*score), *index));
        scored.truncate(MAX_MATCHES);
        self.matches = scored.into_iter().map(|(_, index)| index).collect();
    }

    pub fn shown(&self) -> impl Iterator<Item = &PickerItem> {
        self.matches
            .iter()
            .filter_map(|index| self.items.get(*index))
    }

    pub fn shown_count(&self) -> usize {
        self.matches.len()
    }

    pub fn selected(&self) -> Option<&PickerItem> {
        self.shown().nth(self.cursor.selected())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> PickerItem {
        PickerItem {
            label: path.into(),
            detail: String::new(),
            is_current: false,
            value: Picked::File(path.into()),
        }
    }

    #[test]
    fn typing_ranks_the_closest_names_first() {
        let paths = ["src/other/manual.rs", "src/main.rs", "docs/readme.md"];
        let mut picker = Picker::new("Files", paths.map(file).to_vec());
        assert_eq!(picker.shown_count(), 3);
        picker.query.insert("main");
        picker.filter();
        assert_eq!(picker.selected().unwrap().label, "src/main.rs");
        picker.query.insert("zzz");
        picker.filter();
        assert_eq!(picker.selected(), None);
    }

    #[test]
    fn the_current_choice_starts_selected() {
        let mut items = ["a", "b"].map(file).to_vec();
        items[1].is_current = true;
        assert_eq!(Picker::new("", items).cursor.selected(), 1);
    }
}
