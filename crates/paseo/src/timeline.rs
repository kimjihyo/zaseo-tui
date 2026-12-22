use serde_json::Value;

use crate::client::LiveItem;
use crate::protocol::{TimelinePage, WireItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolStatus {
    Running,
    Completed,
    Failed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ToolDetail {
    Shell { command: String, output: String },
    Read { path: String },
    Edit { path: String, diff: String },
    Write { path: String, content: String },
    Search { query: String, output: String },
    Fetch { url: String, output: String },
    SubAgent { description: String },
    Plan { text: String },
    Text { label: String, text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    pub status: ToolStatus,
    pub detail: ToolDetail,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Todo {
    pub text: String,
    pub completed: bool,
    pub in_progress: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Item {
    User {
        text: String,
        id: Option<String>,
    },
    Assistant {
        text: String,
        id: Option<String>,
    },
    Reasoning {
        text: String,
    },
    Tool(ToolCall),
    Todos(Vec<Todo>),
    Error {
        message: String,
    },
    Notice {
        message: String,
    },
    /// The agent shortened its memory of the chat.
    Compacted,
}

/// A chat as the daemon tells it: pages of history plus live events, which
/// carry messages in chunks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timeline {
    pub items: Vec<Item>,
    pub has_older: bool,
    /// The number of the oldest item. It falls as older ones load, so every
    /// item keeps its own.
    pub first_number: i64,
    epoch: String,
    start_seq: u64,
    end_seq: u64,
    /// Counts changes, so a view can tell when what it laid out is stale.
    revision: u64,
}

impl Timeline {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Where the page before the oldest loaded item starts.
    pub fn older_cursor(&self) -> Option<(String, u64)> {
        self.has_older.then(|| (self.epoch.clone(), self.start_seq))
    }

    /// Takes a fetched page and says how many items it put before the ones
    /// already here.
    pub fn apply_page(&mut self, page: &TimelinePage) -> usize {
        self.revision += 1;
        let mut loaded = Self::default();
        for entry in &page.entries {
            loaded.push(&entry.item);
            loaded.end_seq = loaded.end_seq.max(entry.seq_end);
        }
        let start_seq = page.start_cursor.as_ref().map_or(0, |cursor| cursor.seq);
        if page.direction == "before" && page.epoch == self.epoch {
            let added = loaded.items.len();
            loaded.items.append(&mut self.items);
            self.items = loaded.items;
            self.first_number -= i64::try_from(added).unwrap_or_default();
            self.has_older = page.has_older;
            self.start_seq = start_seq;
            return added;
        }
        let unsent = self.unconfirmed_messages(&loaded.items);
        let known = self.items.len();
        self.items = loaded.items;
        self.items.extend(unsent);
        // The newest item is most likely the same one as before.
        self.first_number += i64::try_from(known).unwrap_or_default()
            - i64::try_from(self.items.len()).unwrap_or_default();
        self.epoch.clone_from(&page.epoch);
        self.has_older = page.has_older;
        self.start_seq = start_seq;
        self.end_seq = loaded.end_seq;
        0
    }

    /// Messages shown before the daemon confirmed them, which a page fetched
    /// meanwhile can lack.
    fn unconfirmed_messages(&self, loaded: &[Item]) -> Vec<Item> {
        self.items
            .iter()
            .rev()
            .take_while(|item| matches!(item, Item::User { .. }))
            .filter(|item| {
                let Item::User { id: Some(id), .. } = item else {
                    return false;
                };
                !loaded
                    .iter()
                    .any(|other| matches!(other, Item::User { id: Some(other), .. } if other == id))
            })
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }

    pub fn apply(&mut self, live: &LiveItem) {
        self.apply_live(&live.item, live.epoch.as_deref(), live.seq);
    }

    fn apply_live(&mut self, item: &WireItem, epoch: Option<&str>, seq: Option<u64>) {
        let is_known_epoch = epoch.is_none_or(|epoch| epoch == self.epoch);
        if let Some(seq) = seq.filter(|_| is_known_epoch) {
            if seq <= self.end_seq {
                return;
            }
            self.end_seq = seq;
        }
        self.revision += 1;
        self.push(item);
    }

    /// Shows a message before the daemon echoes it back.
    pub fn push_sent_message(&mut self, id: String, text: String) {
        self.revision += 1;
        self.items.push(Item::User { text, id: Some(id) });
    }

    fn push(&mut self, item: &WireItem) {
        match item {
            WireItem::UserMessage {
                text,
                message_id,
                client_message_id,
            } => self.push_user(text, client_message_id.as_ref().or(message_id.as_ref())),
            WireItem::AssistantMessage { text, message_id } => {
                self.push_assistant(text, message_id.as_ref());
            }
            WireItem::Reasoning { text } => {
                if let Some(Item::Reasoning { text: last }) = self.items.last_mut() {
                    last.push_str(text);
                } else if !text.trim().is_empty() {
                    self.items.push(Item::Reasoning { text: text.clone() });
                }
            }
            WireItem::ToolCall {
                call_id,
                name,
                detail,
                status,
                error,
            } => self.push_tool(ToolCall {
                call_id: call_id.clone(),
                name: name.clone(),
                status: tool_status(status),
                detail: tool_detail(name, detail),
                error: error_text(error),
            }),
            WireItem::Todo { items } => self.push_todos(
                items
                    .iter()
                    .map(|todo| Todo {
                        text: todo.text.clone(),
                        completed: todo.completed,
                        in_progress: todo.status.as_deref() == Some("in_progress"),
                    })
                    .collect(),
            ),
            WireItem::Error { message } => self.items.push(Item::Error {
                message: message.clone(),
            }),
            WireItem::Notification { message } => self.items.push(Item::Notice {
                message: message.clone(),
            }),
            WireItem::Compaction { status } if status == "completed" => {
                self.items.push(Item::Compacted);
            }
            WireItem::Compaction { .. } | WireItem::Other => {}
        }
    }

    fn push_user(&mut self, text: &str, id: Option<&String>) {
        let is_shown = id.is_some()
            && self
                .items
                .iter()
                .any(|item| matches!(item, Item::User { id: shown, .. } if shown.as_ref() == id));
        if !is_shown {
            self.items.push(Item::User {
                text: text.to_string(),
                id: id.cloned(),
            });
        }
    }

    /// A message sent while the assistant writes lands after the text so far;
    /// later chunks still belong to the text before it.
    fn push_assistant(&mut self, chunk: &str, id: Option<&String>) {
        let current = self
            .items
            .iter_mut()
            .rev()
            .find(|item| !matches!(item, Item::User { .. }));
        if let Some(Item::Assistant { text, id: current }) = current
            && (id.is_none() || current.as_ref() == id)
        {
            text.push_str(chunk);
        } else if !chunk.trim().is_empty() {
            self.items.push(Item::Assistant {
                text: chunk.to_string(),
                id: id.cloned(),
            });
        }
    }

    fn push_tool(&mut self, call: ToolCall) {
        let shown = self.items.iter_mut().rev().find_map(|item| match item {
            Item::Tool(shown) if shown.call_id == call.call_id => Some(shown),
            _ => None,
        });
        match shown {
            Some(shown) => *shown = call,
            None => self.items.push(Item::Tool(call)),
        }
    }

    fn push_todos(&mut self, todos: Vec<Todo>) {
        if let Some(Item::Todos(last)) = self.items.last_mut() {
            *last = todos;
        } else {
            self.items.push(Item::Todos(todos));
        }
    }
}

fn tool_status(status: &str) -> ToolStatus {
    match status {
        "completed" => ToolStatus::Completed,
        "failed" => ToolStatus::Failed,
        "canceled" => ToolStatus::Canceled,
        _ => ToolStatus::Running,
    }
}

fn error_text(error: &Value) -> Option<String> {
    match error {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(
            ["content", "message"]
                .iter()
                .find_map(|key| other.get(key).and_then(Value::as_str))
                .map_or_else(|| other.to_string(), str::to_string),
        ),
    }
}

fn tool_detail(name: &str, detail: &Value) -> ToolDetail {
    let text = |key: &str| {
        detail
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    match detail
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "shell" => ToolDetail::Shell {
            command: text("command"),
            output: text("output"),
        },
        "read" => ToolDetail::Read {
            path: text("filePath"),
        },
        "edit" => ToolDetail::Edit {
            path: text("filePath"),
            diff: edit_diff(&text("unifiedDiff"), &text("oldString"), &text("newString")),
        },
        "write" => ToolDetail::Write {
            path: text("filePath"),
            content: text("content"),
        },
        "search" => ToolDetail::Search {
            query: text("query"),
            output: text("content"),
        },
        "fetch" => ToolDetail::Fetch {
            url: text("url"),
            output: text("result"),
        },
        "sub_agent" => ToolDetail::SubAgent {
            description: text("description"),
        },
        "plain_text" => ToolDetail::Text {
            label: text("label"),
            text: text("text"),
        },
        "plan" => ToolDetail::Plan { text: text("text") },
        _ => ToolDetail::Text {
            label: name.to_string(),
            text: detail
                .get("input")
                .filter(|input| !input.is_null())
                .map(Value::to_string)
                .unwrap_or_default(),
        },
    }
}

fn edit_diff(unified: &str, old: &str, new: &str) -> String {
    if !unified.is_empty() {
        return unified.to_string();
    }
    let removed = old.lines().map(|line| format!("-{line}"));
    let added = new.lines().map(|line| format!("+{line}"));
    removed.chain(added).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(value: Value) -> WireItem {
        serde_json::from_value(value).unwrap()
    }

    fn page(direction: &str, start: u64, items: Vec<Value>) -> TimelinePage {
        let entries: Vec<Value> = items
            .into_iter()
            .zip(start..)
            .map(|(item, seq)| json!({"item": item, "seqEnd": seq}))
            .collect();
        serde_json::from_value(json!({
            "agentId": "a", "direction": direction, "epoch": "e", "hasOlder": start > 1,
            "startCursor": {"epoch": "e", "seq": start}, "entries": entries,
        }))
        .unwrap()
    }

    fn assistant(text: &str, id: &str) -> Value {
        json!({"type": "assistant_message", "text": text, "messageId": id})
    }

    fn user(text: &str, id: &str) -> Value {
        json!({"type": "user_message", "text": text, "clientMessageId": id})
    }

    fn texts(timeline: &Timeline) -> Vec<&str> {
        timeline
            .items
            .iter()
            .map(|item| match item {
                Item::User { text, .. }
                | Item::Assistant { text, .. }
                | Item::Reasoning { text } => text.as_str(),
                Item::Tool(call) => call.call_id.as_str(),
                Item::Todos(_) => "todos",
                Item::Error { message } | Item::Notice { message } => message,
                Item::Compacted => "compacted",
            })
            .collect()
    }

    #[test]
    fn live_chunks_grow_the_message_they_belong_to() {
        let mut timeline = Timeline::default();
        timeline.apply_page(&page("tail", 1, vec![user("hi", "u1")]));
        timeline.apply_live(&item(assistant("Hel", "m1")), Some("e"), Some(2));
        timeline.apply_live(&item(assistant("lo", "m1")), Some("e"), Some(3));
        timeline.apply_live(&item(assistant("Next", "m2")), Some("e"), Some(4));
        assert_eq!(texts(&timeline), ["hi", "Hello", "Next"]);
    }

    #[test]
    fn events_already_in_a_page_are_ignored() {
        let mut timeline = Timeline::default();
        timeline.apply_page(&page(
            "tail",
            1,
            vec![user("hi", "u1"), assistant("Hello", "m1")],
        ));
        let before = timeline.revision();
        timeline.apply_live(&item(assistant("Hello", "m1")), Some("e"), Some(2));
        assert_eq!(texts(&timeline), ["hi", "Hello"]);
        assert_eq!(timeline.revision(), before);
    }

    #[test]
    fn chunks_after_a_steering_message_stay_with_their_text() {
        let mut timeline = Timeline::default();
        timeline.apply_live(&item(assistant("Hel", "m1")), None, None);
        timeline.push_sent_message("u1".into(), "wait".into());
        timeline.apply_live(&item(assistant("lo", "m1")), None, None);
        assert_eq!(texts(&timeline), ["Hello", "wait"]);
    }

    #[test]
    fn a_sent_message_shows_once_and_survives_a_refetch() {
        let mut timeline = Timeline::default();
        timeline.push_sent_message("u1".into(), "hi".into());
        timeline.apply_page(&page("tail", 1, vec![assistant("Earlier", "m0")]));
        assert_eq!(texts(&timeline), ["Earlier", "hi"]);
        timeline.apply_live(&item(user("hi", "u1")), Some("e"), Some(2));
        assert_eq!(texts(&timeline), ["Earlier", "hi"]);
        timeline.apply_page(&page("tail", 1, vec![user("hi", "u1")]));
        assert_eq!(texts(&timeline), ["hi"]);
    }

    #[test]
    fn older_pages_go_before_what_is_shown() {
        let mut timeline = Timeline::default();
        timeline.apply_page(&page("tail", 10, vec![user("new", "u2")]));
        assert_eq!(timeline.older_cursor(), Some(("e".into(), 10)));
        let added = timeline.apply_page(&page("before", 1, vec![user("old", "u1")]));
        assert_eq!(added, 1);
        assert_eq!(texts(&timeline), ["old", "new"]);
        assert_eq!(timeline.older_cursor(), None);
    }

    #[test]
    fn a_tool_call_updates_in_place() {
        let call = |status: &str, output: &str| {
            item(json!({
                "type": "tool_call", "callId": "c1", "name": "Bash", "status": status, "error": null,
                "detail": {"type": "shell", "command": "ls", "output": output},
            }))
        };
        let mut timeline = Timeline::default();
        timeline.apply_live(&call("running", ""), None, None);
        timeline.apply_live(&item(assistant("text", "m1")), None, None);
        timeline.apply_live(&call("completed", "a.rs"), None, None);
        assert_eq!(texts(&timeline), ["c1", "text"]);
        let Item::Tool(call) = &timeline.items[0] else {
            panic!("expected a tool call");
        };
        assert_eq!(call.status, ToolStatus::Completed);
        assert_eq!(
            call.detail,
            ToolDetail::Shell {
                command: "ls".into(),
                output: "a.rs".into()
            }
        );
    }

    #[test]
    fn an_edit_without_a_diff_shows_what_it_replaced() {
        let detail = tool_detail(
            "Edit",
            &json!({"type": "edit", "filePath": "a.rs", "oldString": "one", "newString": "two\nthree"}),
        );
        assert_eq!(
            detail,
            ToolDetail::Edit {
                path: "a.rs".into(),
                diff: "-one\n+two\n+three".into()
            }
        );
    }

    #[test]
    fn unknown_items_are_skipped() {
        let mut timeline = Timeline::default();
        timeline.apply_live(
            &item(json!({"type": "from_the_future", "x": 1})),
            None,
            None,
        );
        assert!(timeline.items.is_empty());
    }
}
