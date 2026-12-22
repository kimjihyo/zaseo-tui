//! What a chat shows of its entries. Tool calls and thoughts in a row fold
//! into one line, and so does all that a finished turn did before its last
//! reply.

use std::collections::HashSet;

use zaseo_paseo::{Item, ToolCall, ToolDetail, ToolStatus};

/// How much of the agents' work shows unless a line is opened or closed by
/// itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Detail {
    #[default]
    Folded,
    Steps,
    Output,
}

impl Detail {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Folded => Self::Steps,
            Self::Steps => Self::Output,
            Self::Output => Self::Folded,
        }
    }
}

/// What a folded stretch of work did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    pub edited_files: usize,
    pub commands: usize,
    pub read_files: usize,
    pub searches: usize,
    pub other_tools: usize,
    pub paseo_calls: usize,
}

impl Work {
    fn of<'a>(items: impl Iterator<Item = &'a Item>) -> Self {
        let mut work = Self::default();
        let (mut edited, mut read) = (HashSet::new(), HashSet::new());
        for item in items {
            let Some(call) = work_of(item) else { continue };
            match &call.detail {
                _ if is_paseo_tool(&call.name) => work.paseo_calls += 1,
                ToolDetail::Edit { path, .. } | ToolDetail::Write { path, .. } => {
                    edited.insert(path);
                }
                ToolDetail::Read { path } => {
                    read.insert(path);
                }
                ToolDetail::Shell { .. } => work.commands += 1,
                ToolDetail::Search { .. } => work.searches += 1,
                _ if is_search_tool(&call.name) => work.searches += 1,
                _ => work.other_tools += 1,
            }
        }
        work.edited_files = edited.len();
        work.read_files = read.len();
        work
    }
}

fn is_paseo_tool(name: &str) -> bool {
    ["mcp__paseo__", "paseo__", "paseo."]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn is_search_tool(name: &str) -> bool {
    let name = name.to_lowercase();
    let last = name.rsplit(['_', '.', ':', '/']).next();
    name.ends_with("web_search") || last == Some("websearch")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fold<'a> {
    pub id: String,
    pub work: Work,
    pub is_open: bool,
    /// The call that runs right now.
    pub running: Option<&'a ToolCall>,
    /// The only call of steps that are otherwise thoughts.
    pub only: Option<&'a ToolCall>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row<'a> {
    Item(&'a Item),
    Turn(Fold<'a>),
    Steps(Fold<'a>),
}

/// Where a row is in the chat. It stays the same when older entries load, and
/// a fold sorts right before what it hides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    item: i64,
    rank: u8,
}

impl Place {
    /// After every entry.
    pub const END: Self = Self {
        item: i64::MAX,
        rank: 0,
    };

    fn turn(item: i64) -> Self {
        Self { item, rank: 0 }
    }

    fn steps(item: i64) -> Self {
        Self { item, rank: 1 }
    }

    fn item(item: i64) -> Self {
        Self { item, rank: 2 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry<'a> {
    pub place: Place,
    /// How many open folds it is inside of.
    pub depth: usize,
    pub row: Row<'a>,
}

impl Entry<'_> {
    /// What opens or closes this one step, if it is one.
    pub fn step_id(&self) -> Option<String> {
        match self.row {
            Row::Item(Item::Tool(call)) => Some(call.call_id.clone()),
            Row::Item(Item::Reasoning { .. }) => Some(format!("thought:{}", self.place.item)),
            _ => None,
        }
    }
}

type Numbered<'a> = (i64, &'a Item);

/// Arranges a chat whose first loaded entry has the number `first`.
/// `is_open` tells which folds are open by their ids.
pub fn arrange<'a>(
    items: &'a [Item],
    first: i64,
    is_running: bool,
    is_open: impl Fn(&str) -> bool,
) -> Vec<Entry<'a>> {
    let numbered: Vec<Numbered> = (first..).zip(items).collect();
    let mut arranger = Arranger {
        entries: Vec::new(),
        is_open: &is_open,
    };
    let mut turns = numbered
        .chunk_by(|_, (_, next)| !matches!(next, Item::User { .. }))
        .peekable();
    while let Some(turn) = turns.next() {
        let is_latest = turns.peek().is_none();
        arranger.add_turn(turn, is_latest && is_running);
    }
    arranger.entries
}

struct Arranger<'a, 'b> {
    entries: Vec<Entry<'a>>,
    is_open: &'b dyn Fn(&str) -> bool,
}

impl<'a> Arranger<'a, '_> {
    fn add_turn(&mut self, turn: &[Numbered<'a>], is_running: bool) {
        let (host, body) = match turn.split_first() {
            Some((host @ (_, Item::User { .. }), body)) => (Some(host), body),
            _ => (None, turn),
        };
        if let Some((number, item)) = host {
            self.push(Place::item(*number), 0, Row::Item(item));
        }
        let body = visible(body);
        let reply = body.iter().rposition(|(_, item)| is_reply(item));
        let (work, answer) = body.split_at(reply.unwrap_or_default());
        if let Some((_, Item::User { text, id })) = host
            && !is_running
            && let Some((start, _)) = work.first()
            && work.iter().any(|(_, item)| is_worth_folding(item))
        {
            let id = format!("turn:{}", id.as_ref().unwrap_or(text));
            let is_open = (self.is_open)(&id);
            let fold = Fold {
                id,
                work: Work::of(work.iter().map(|(_, item)| *item)),
                is_open,
                running: None,
                only: None,
            };
            self.push(Place::turn(*start), 0, Row::Turn(fold));
            if is_open {
                self.add_items(work, 1, false);
            } else {
                for (number, item) in work.iter().filter(|(_, item)| **item == Item::Compacted) {
                    self.push(Place::item(*number), 0, Row::Item(item));
                }
            }
            self.add_items(answer, 0, false);
        } else {
            self.add_items(&body, 0, is_running);
        }
    }

    fn add_items(&mut self, items: &[Numbered<'a>], depth: usize, is_running: bool) {
        for run in items.chunk_by(|(_, item), (_, next)| is_step(item) && is_step(next)) {
            let calls: Vec<&ToolCall> = run.iter().filter_map(|(_, item)| work_of(item)).collect();
            let ([(number, _), _, ..], Some(first)) = (run, calls.first()) else {
                for (number, item) in run {
                    self.push(Place::item(*number), depth, Row::Item(item));
                }
                continue;
            };
            let id = format!("steps:{}", first.call_id);
            let is_open = (self.is_open)(&id);
            let is_running_now = |call: &&&ToolCall| call.status == ToolStatus::Running;
            let running = calls.iter().rfind(is_running_now).copied();
            let fold = Fold {
                id,
                work: Work::of(run.iter().map(|(_, item)| *item)),
                is_open,
                running: running.filter(|_| is_running),
                only: (calls.len() == 1).then_some(*first),
            };
            self.push(Place::steps(*number), depth, Row::Steps(fold));
            if is_open {
                for (number, item) in run {
                    self.push(Place::item(*number), depth + 1, Row::Item(item));
                }
            }
        }
    }

    fn push(&mut self, place: Place, depth: usize, row: Row<'a>) {
        self.entries.push(Entry { place, depth, row });
    }
}

/// Leaves out what says nothing new: to-do lists that a later one replaced,
/// and the call that asks to approve a plan, which has its own place.
fn visible<'a>(body: &[Numbered<'a>]) -> Vec<Numbered<'a>> {
    let is_todos = |(_, item): &Numbered| matches!(item, Item::Todos(_));
    let latest_todos = body.iter().rfind(|it| is_todos(it)).map(|it| it.0);
    body.iter()
        .filter(|it| !is_todos(it) || Some(it.0) == latest_todos)
        .filter(|(_, item)| match item {
            Item::Tool(call) => {
                let is_asking = call.name == "plan_approval" && call.status == ToolStatus::Running;
                call.name != "ExitPlanMode" && !is_asking
            }
            _ => true,
        })
        .copied()
        .collect()
}

/// The call an entry is, unless it only tells that something else ended.
fn work_of(item: &Item) -> Option<&ToolCall> {
    match item {
        Item::Tool(call) if call.name != "task_notification" => Some(call),
        _ => None,
    }
}

fn is_reply(item: &Item) -> bool {
    matches!(item, Item::Assistant { .. })
}

fn is_worth_folding(item: &Item) -> bool {
    matches!(item, Item::Assistant { .. } | Item::Tool(_))
}

/// Steps in a row fold together; a plan is something to read.
fn is_step(item: &Item) -> bool {
    match item {
        Item::Tool(call) => !matches!(call.detail, ToolDetail::Plan { .. }),
        Item::Reasoning { .. } => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: &str) -> Item {
        Item::User {
            text: id.into(),
            id: Some(id.into()),
        }
    }

    fn says(text: &str) -> Item {
        Item::Assistant {
            text: text.into(),
            id: Some(text.into()),
        }
    }

    fn thinks() -> Item {
        Item::Reasoning { text: "hm".into() }
    }

    fn tool(id: &str, name: &str, status: ToolStatus, detail: ToolDetail) -> Item {
        Item::Tool(ToolCall {
            call_id: id.into(),
            name: name.into(),
            status,
            detail,
            error: None,
        })
    }

    fn runs(id: &str) -> Item {
        let detail = ToolDetail::Shell {
            command: id.into(),
            output: String::new(),
        };
        tool(id, "Bash", ToolStatus::Completed, detail)
    }

    fn edits(id: &str, path: &str) -> Item {
        let detail = ToolDetail::Edit {
            path: path.into(),
            diff: String::new(),
        };
        tool(id, "Edit", ToolStatus::Completed, detail)
    }

    fn outline(items: &[Item], is_running: bool, open: &[&str]) -> Vec<String> {
        arrange(items, 0, is_running, |id| open.contains(&id))
            .into_iter()
            .map(|entry| {
                let text = match entry.row {
                    Row::Item(Item::User { text, .. }) => format!("> {text}"),
                    Row::Item(Item::Assistant { text, .. }) => text.clone(),
                    Row::Item(Item::Reasoning { .. }) => "thought".into(),
                    Row::Item(Item::Tool(call)) => call.call_id.clone(),
                    Row::Item(Item::Todos(todos)) => format!("{} todos", todos.len()),
                    Row::Item(item) => format!("{item:?}"),
                    Row::Turn(fold) | Row::Steps(fold) => fold.id,
                };
                format!("{}{text}", "  ".repeat(entry.depth))
            })
            .collect()
    }

    #[test]
    fn a_finished_turn_leaves_its_question_and_its_reply() {
        let items = [
            user("q"),
            says("let me look"),
            thinks(),
            runs("a"),
            runs("b"),
            says("done"),
        ];
        assert_eq!(outline(&items, false, &[]), ["> q", "turn:q", "done"]);
        assert_eq!(
            outline(&items, false, &["turn:q"]),
            ["> q", "turn:q", "  let me look", "  steps:a", "done"]
        );
        assert_eq!(
            outline(&items, false, &["turn:q", "steps:a"]),
            [
                "> q",
                "turn:q",
                "  let me look",
                "  steps:a",
                "    thought",
                "    a",
                "    b",
                "done"
            ]
        );
    }

    #[test]
    fn a_running_turn_folds_only_its_steps() {
        let items = [
            user("q"),
            says("old"),
            user("r"),
            says("first"),
            runs("a"),
            runs("b"),
            says("then"),
            runs("c"),
        ];
        assert_eq!(
            outline(&items, true, &[]),
            ["> q", "old", "> r", "first", "steps:a", "then", "c"]
        );
    }

    #[test]
    fn a_turn_without_work_or_without_a_reply_stays_as_it_is() {
        let items = [user("q"), thinks(), says("hi"), user("r"), runs("a")];
        assert_eq!(
            outline(&items, false, &[]),
            ["> q", "thought", "hi", "> r", "a"]
        );
    }

    #[test]
    fn a_turn_whose_question_is_not_loaded_folds_only_its_steps() {
        let items = [says("before"), runs("a"), runs("b"), says("done")];
        assert_eq!(outline(&items, false, &[]), ["before", "steps:a", "done"]);
    }

    #[test]
    fn a_notification_is_not_work_but_shows_among_the_steps() {
        let detail = ToolDetail::Text {
            label: String::new(),
            text: String::new(),
        };
        let told = tool("n", "task_notification", ToolStatus::Completed, detail);
        let items = [user("q"), told.clone(), runs("a")];
        assert_eq!(
            outline(&items, true, &["steps:a"]),
            ["> q", "steps:a", "  n", "  a"]
        );
        let entries = arrange(&items, 0, true, |_| false);
        let Some(Row::Steps(fold)) = entries.last().map(|entry| &entry.row) else {
            panic!("{entries:?}");
        };
        assert_eq!((fold.work.other_tools, fold.only.is_some()), (0, true));
        let items = [user("q"), thinks(), told, thinks()];
        assert_eq!(
            outline(&items, true, &[]),
            ["> q", "thought", "n", "thought"]
        );
    }

    #[test]
    fn work_counts_files_once() {
        let items = [
            edits("1", "a.rs"),
            edits("2", "a.rs"),
            edits("3", "b.rs"),
            runs("4"),
            thinks(),
            tool(
                "5",
                "mcp__paseo__list_agents",
                ToolStatus::Completed,
                ToolDetail::Text {
                    label: String::new(),
                    text: String::new(),
                },
            ),
        ];
        let expected = Work {
            edited_files: 2,
            commands: 1,
            paseo_calls: 1,
            ..Work::default()
        };
        assert_eq!(Work::of(items.iter()), expected);
    }

    #[test]
    fn steps_tell_what_runs_right_now_only_while_the_agent_works() {
        let detail = ToolDetail::Read { path: "x".into() };
        let running = tool("b", "Read", ToolStatus::Running, detail);
        let items = [user("q"), runs("a"), running];
        for is_running in [true, false] {
            let entries = arrange(&items, 0, is_running, |_| false);
            let Some(Row::Steps(fold)) = entries.last().map(|entry| &entry.row) else {
                panic!("{entries:?}");
            };
            assert_eq!(fold.running.is_some(), is_running);
        }
    }

    #[test]
    fn only_the_latest_todos_show_and_do_not_split_the_steps() {
        let todos = |count: usize| {
            let todo = zaseo_paseo::Todo {
                text: "x".into(),
                completed: false,
                in_progress: false,
            };
            Item::Todos(vec![todo; count])
        };
        let items = [user("q"), runs("a"), todos(1), runs("b"), todos(2)];
        assert_eq!(outline(&items, true, &[]), ["> q", "steps:a", "2 todos"]);
    }

    #[test]
    fn a_plan_shows_and_the_call_that_asks_for_it_does_not() {
        let plan = |name: &str, status| {
            let detail = ToolDetail::Plan { text: "p".into() };
            tool(name, name, status, detail)
        };
        let items = [
            user("q"),
            runs("a"),
            plan("ExitPlanMode", ToolStatus::Completed),
            plan("plan_approval", ToolStatus::Completed),
            runs("b"),
        ];
        assert_eq!(
            outline(&items, true, &[]),
            ["> q", "a", "plan_approval", "b"]
        );
    }

    #[test]
    fn a_compaction_shows_even_in_a_folded_turn() {
        let items = [user("q"), runs("a"), Item::Compacted, says("done")];
        assert_eq!(
            outline(&items, false, &[]),
            ["> q", "turn:q", "Compacted", "done"]
        );
    }

    #[test]
    fn places_keep_their_order() {
        let items = [user("q"), runs("a"), runs("b"), says("done")];
        let entries = arrange(&items, -7, false, |_| true);
        assert!(entries.is_sorted_by(|above, below| above.place < below.place));
        assert!(entries.iter().all(|entry| entry.place < Place::END));
    }
}
