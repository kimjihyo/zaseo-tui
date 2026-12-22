use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use zaseo_paseo::{Item, Todo, ToolCall, ToolDetail, ToolStatus};

use super::markdown::{self, Rendered};
use super::text::{TextLine, cut, printable, span, truncate, wrap_text};
use super::theme;
use crate::state::transcript::{Entry, Fold, Row, Work};

/// Lines of a tool's output that show when it is open.
const MAX_DETAIL_LINES: usize = 40;

/// Renders one entry of a chat, without the space around it.
pub(super) fn render(item: &Item, width: usize, is_open: bool) -> Rendered {
    let lines = match item {
        Item::User { text, .. } => render_user(text, width),
        Item::Assistant { text, .. } => return markdown::render(text, width),
        Item::Reasoning { text } => render_reasoning(text, width, is_open),
        Item::Tool(call) => render_tool(call, width, is_open),
        Item::Todos(todos) => todos.iter().map(|todo| render_todo(todo).into()).collect(),
        Item::Error { message } => wrap_text(&[span(printable(message), theme::ERROR)], width),
        Item::Notice { message } => wrap_text(&[span(printable(message), theme::MUTED)], width),
        Item::Compacted => vec![Line::from(span("Conversation compacted", theme::MUTED)).into()],
    };
    lines.into()
}

/// Renders the line that stands for what a fold hides.
pub(super) fn render_fold(fold: &Fold, width: usize) -> Line<'static> {
    let (mark, color) = match (fold.running, fold.is_open) {
        (_, true) => ("▾ ", theme::DISABLED),
        (Some(_), false) => ("◌ ", theme::WARNING),
        (None, false) => ("▸ ", theme::DISABLED),
    };
    let name = |call: &ToolCall| {
        let (label, subject) = describe(&call.detail, &call.name);
        format!("{label} {subject}")
    };
    let text = fold.only.map_or_else(|| describe_work(&fold.work), name);
    let mut spans = vec![span(mark, color), span(text, theme::MUTED)];
    if let Some(call) = fold.running.filter(|_| fold.only.is_none()) {
        spans.push(span(format!(" · {}", name(call)), theme::DISABLED));
    }
    Line::from(cut(spans, width))
}

/// One sentence, like "Edited 2 files and ran 3 commands".
fn describe_work(work: &Work) -> String {
    let counted = |count: usize, verb: &str, one: &str, other: &str| {
        let noun = if count == 1 { one } else { other };
        (count > 0).then(|| format!("{verb} {count} {noun}"))
    };
    let parts: Vec<String> = [
        counted(work.edited_files, "edited", "file", "files"),
        counted(work.commands, "ran", "command", "commands"),
        counted(work.read_files, "read", "file", "files"),
        counted(work.searches, "searched", "time", "times"),
        counted(work.other_tools, "used", "other tool", "other tools"),
        counted(work.paseo_calls, "called Paseo", "time", "times"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let sentence = match parts.as_slice() {
        [] => "wrote more before this".to_string(),
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    };
    let mut characters = sentence.chars();
    let first = characters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(characters).collect()
}

/// Whether two neighbors belong together, like the steps of one turn.
pub(super) fn is_joined(above: &Entry, below: &Entry) -> bool {
    let is_step = |entry: &Entry| match &entry.row {
        Row::Item(Item::Tool(call)) => !matches!(call.detail, ToolDetail::Plan { .. }),
        Row::Steps(_) | Row::Item(Item::Reasoning { .. }) => true,
        Row::Item(_) | Row::Turn(_) => false,
    };
    let starts_turn = matches!(above.row, Row::Turn(_)) && below.depth > above.depth;
    starts_turn || (is_step(above) && is_step(below))
}

fn render_user(text: &str, width: usize) -> Vec<TextLine> {
    let style = Style::new().fg(theme::TEXT).bg(theme::RAISED);
    let inner = width.saturating_sub(3).max(1);
    text.trim()
        .split('\n')
        .flat_map(|line| wrap_text(&[Span::styled(printable(line), style)], inner))
        .map(|text| {
            let padding = inner.saturating_sub(text.line.width()) + 1;
            let mut spans = vec![Span::styled("▌ ", style.fg(theme::ACCENT))];
            spans.extend(text.line.spans);
            spans.push(Span::styled(" ".repeat(padding), style));
            TextLine {
                line: Line::from(spans),
                margin: 2,
                padding,
                joint: text.joint,
            }
        })
        .collect()
}

fn render_reasoning(text: &str, width: usize, is_open: bool) -> Vec<TextLine> {
    let style = Style::new().fg(theme::MUTED).add_modifier(Modifier::ITALIC);
    if is_open {
        let lines = text.trim().split('\n');
        return lines
            .flat_map(|line| wrap_text(&[Span::styled(printable(line), style)], width))
            .collect();
    }
    let first = text.trim().lines().next().unwrap_or_default();
    let summary = first.trim_matches(['*', '#', ' ']);
    let text = truncate(&printable(summary), width.saturating_sub(2));
    let summary = vec![span("✻ ", theme::DISABLED), Span::styled(text, style)];
    vec![Line::from(summary).into()]
}

fn render_todo(todo: &Todo) -> Line<'static> {
    let (mark, color) = if todo.completed {
        ("☑ ", theme::DISABLED)
    } else if todo.in_progress {
        ("▸ ", theme::ACCENT)
    } else {
        ("☐ ", theme::TEXT)
    };
    Line::from(span(format!("{mark}{}", printable(&todo.text)), color))
}

fn describe(detail: &ToolDetail, name: &str) -> (String, String) {
    let (label, subject) = match detail {
        ToolDetail::Shell { command, .. } => ("Shell", command.as_str()),
        ToolDetail::Read { path } => ("Read", path.as_str()),
        ToolDetail::Edit { path, .. } => ("Edit", path.as_str()),
        ToolDetail::Write { path, .. } => ("Write", path.as_str()),
        ToolDetail::Search { query, .. } => ("Search", query.as_str()),
        ToolDetail::Fetch { url, .. } => ("Fetch", url.as_str()),
        ToolDetail::SubAgent { description } => ("Agent", description.as_str()),
        ToolDetail::Plan { .. } => ("Plan", ""),
        ToolDetail::Text { label, .. } => (name, label.as_str()),
    };
    let subject = subject.lines().next().unwrap_or_default();
    (label.to_string(), printable(subject))
}

fn render_tool(call: &ToolCall, width: usize, is_open: bool) -> Vec<TextLine> {
    if let ToolDetail::Plan { text } = &call.detail {
        return markdown::render(text, width).lines;
    }
    let (mark, color) = match call.status {
        ToolStatus::Running => ("◌", theme::WARNING),
        ToolStatus::Completed => ("●", theme::SUCCESS),
        ToolStatus::Failed => ("✗", theme::ERROR),
        ToolStatus::Canceled => ("○", theme::DISABLED),
    };
    let (label, subject) = describe(&call.detail, &call.name);
    let available = width.saturating_sub(label.chars().count() + 3);
    let title = vec![
        span(format!("{mark} "), color),
        span(format!("{label} "), theme::TEXT),
        span(truncate(&subject, available), theme::MUTED),
    ];
    let mut lines = vec![Line::from(title).into()];
    if let Some(error) = call.error.as_deref().filter(|_| is_open) {
        lines.extend(detail_lines(error, width, theme::ERROR));
    }
    if is_open {
        lines.extend(render_detail(&call.detail, width));
    }
    lines
}

fn render_detail(detail: &ToolDetail, width: usize) -> Vec<TextLine> {
    match detail {
        ToolDetail::Shell { command, output } => {
            let has_more_command = command.lines().count() > 1;
            let command = if has_more_command {
                command.as_str()
            } else {
                ""
            };
            let mut lines = detail_lines(command, width, theme::CODE);
            lines.extend(detail_lines(output, width, theme::MUTED));
            lines
        }
        ToolDetail::Edit { diff, .. } => render_diff(diff, width),
        ToolDetail::Write { content, .. } => detail_lines(content, width, theme::MUTED),
        ToolDetail::Search { output, .. } | ToolDetail::Fetch { output, .. } => {
            detail_lines(output, width, theme::MUTED)
        }
        ToolDetail::Text { text, .. } => detail_lines(text, width, theme::MUTED),
        ToolDetail::Read { .. } | ToolDetail::SubAgent { .. } | ToolDetail::Plan { .. } => {
            Vec::new()
        }
    }
}

fn detail_lines(text: &str, width: usize, color: ratatui::style::Color) -> Vec<TextLine> {
    let text = text.trim_end();
    if text.is_empty() {
        return Vec::new();
    }
    let total = text.lines().count();
    let bar = span("  │ ", theme::BORDER);
    let mut lines: Vec<TextLine> = text
        .lines()
        .take(MAX_DETAIL_LINES)
        .map(|line| {
            let line = truncate(&printable(line), width.saturating_sub(4));
            TextLine {
                margin: bar.width(),
                ..Line::from(vec![bar.clone(), span(line, color)]).into()
            }
        })
        .collect();
    if total > MAX_DETAIL_LINES {
        let hidden = total - MAX_DETAIL_LINES;
        let more = span(format!("  │ … {hidden} more lines"), theme::DISABLED);
        lines.push(Line::from(more).into());
    }
    lines
}

fn render_diff(diff: &str, width: usize) -> Vec<TextLine> {
    let is_header = |line: &str| {
        ["---", "+++", "diff ", "index ", "Index:", "===", "\\"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
    };
    let shown: Vec<&str> = diff.lines().filter(|line| !is_header(line)).collect();
    let text = shown.join("\n");
    let mut lines = detail_lines(&text, width, theme::MUTED);
    for (text, source) in lines.iter_mut().zip(&shown) {
        let (foreground, background) = match source.chars().next() {
            Some('+') => (theme::TEXT, theme::DIFF_ADDED),
            Some('-') => (theme::TEXT, theme::DIFF_REMOVED),
            _ => continue,
        };
        if let Some(content) = text.line.spans.get_mut(1) {
            content.style = Style::new().fg(foreground).bg(background);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(item: &Item, is_open: bool) -> Vec<String> {
        render(item, 30, is_open)
            .lines
            .iter()
            .map(|text| text.line.to_string().trim_end().to_string())
            .collect()
    }

    fn shell(status: ToolStatus, output: &str) -> Item {
        Item::Tool(ToolCall {
            call_id: "c".into(),
            name: "Bash".into(),
            status,
            detail: ToolDetail::Shell {
                command: "cargo test\necho done".into(),
                output: output.into(),
            },
            error: None,
        })
    }

    #[test]
    fn a_tool_is_one_line_until_it_is_opened() {
        let item = shell(ToolStatus::Completed, "ok\n");
        assert_eq!(text(&item, false), ["● Shell cargo test"]);
        assert_eq!(
            text(&item, true),
            [
                "● Shell cargo test",
                "  │ cargo test",
                "  │ echo done",
                "  │ ok"
            ]
        );
    }

    #[test]
    fn work_reads_as_a_sentence() {
        let work = |edited_files, commands, searches| Work {
            edited_files,
            commands,
            searches,
            ..Work::default()
        };
        assert_eq!(describe_work(&work(2, 0, 0)), "Edited 2 files");
        assert_eq!(
            describe_work(&work(1, 3, 0)),
            "Edited 1 file and ran 3 commands"
        );
        assert_eq!(
            describe_work(&work(1, 1, 1)),
            "Edited 1 file, ran 1 command, and searched 1 time"
        );
        assert_eq!(describe_work(&Work::default()), "Wrote more before this");
    }

    #[test]
    fn long_output_is_cut() {
        let output = "line\n".repeat(100);
        let lines = text(&shell(ToolStatus::Failed, &output), true);
        assert_eq!(lines.last().unwrap(), "  │ … 60 more lines");
    }

    #[test]
    fn an_edit_shows_only_its_changed_lines() {
        let item = Item::Tool(ToolCall {
            call_id: "c".into(),
            name: "Edit".into(),
            status: ToolStatus::Completed,
            detail: ToolDetail::Edit {
                path: "a.rs".into(),
                diff: "--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new".into(),
            },
            error: None,
        });
        assert_eq!(
            text(&item, true),
            ["● Edit a.rs", "  │ @@ -1 +1 @@", "  │ -old", "  │ +new"]
        );
    }

    #[test]
    fn nothing_is_wider_than_asked() {
        let long = "한글과 long-unbreakable-text ".repeat(5);
        let items = [
            Item::User {
                text: long.clone(),
                id: None,
            },
            Item::Reasoning { text: long.clone() },
            Item::Error { message: long },
        ];
        for item in items {
            for is_open in [false, true] {
                let lines = render(&item, 20, is_open).lines;
                assert!(lines.iter().all(|text| text.line.width() <= 20), "{item:?}");
            }
        }
    }
}
