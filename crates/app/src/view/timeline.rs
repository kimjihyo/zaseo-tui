use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use zaseo_paseo::{Item, Todo, ToolCall, ToolDetail, ToolStatus};

use super::markdown;
use super::text::{printable, span, truncate, wrap};
use super::theme;

/// Lines of a tool's output that show when it is open.
const MAX_DETAIL_LINES: usize = 40;

/// Renders one entry of a chat, without the space around it.
pub(super) fn render(item: &Item, width: usize, is_open: bool) -> Vec<Line<'static>> {
    match item {
        Item::User { text, .. } => render_user(text, width),
        Item::Assistant { text, .. } => markdown::render(text, width),
        Item::Reasoning { text } => render_reasoning(text, width, is_open),
        Item::Tool(call) => render_tool(call, width, is_open),
        Item::Todos(todos) => todos.iter().map(render_todo).collect(),
        Item::Error { message } => wrap(&[span(printable(message), theme::ERROR)], width),
        Item::Notice { message } => wrap(&[span(printable(message), theme::MUTED)], width),
    }
}

/// Whether two neighbors belong together, like the steps of one turn.
pub(super) fn is_joined(above: &Item, below: &Item) -> bool {
    let is_step = |item: &Item| matches!(item, Item::Tool(_) | Item::Reasoning { .. });
    is_step(above) && is_step(below)
}

fn render_user(text: &str, width: usize) -> Vec<Line<'static>> {
    let style = Style::new().fg(theme::TEXT).bg(theme::RAISED);
    let inner = width.saturating_sub(3).max(1);
    text.trim()
        .split('\n')
        .flat_map(|line| wrap(&[Span::styled(printable(line), style)], inner))
        .map(|line| {
            let padding = " ".repeat(inner.saturating_sub(line.width()) + 1);
            let mut spans = vec![Span::styled("▌ ", style.fg(theme::ACCENT))];
            spans.extend(line.spans);
            spans.push(Span::styled(padding, style));
            Line::from(spans)
        })
        .collect()
}

fn render_reasoning(text: &str, width: usize, is_open: bool) -> Vec<Line<'static>> {
    let style = Style::new().fg(theme::MUTED).add_modifier(Modifier::ITALIC);
    if is_open {
        let lines = text.trim().split('\n');
        return lines
            .flat_map(|line| wrap(&[Span::styled(printable(line), style)], width))
            .collect();
    }
    let first = text.trim().lines().next().unwrap_or_default();
    let summary = first.trim_matches(['*', '#', ' ']);
    let text = truncate(&printable(summary), width.saturating_sub(2));
    vec![Line::from(vec![
        span("✻ ", theme::DISABLED),
        Span::styled(text, style),
    ])]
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
        ToolDetail::Text { label, .. } => (name, label.as_str()),
    };
    let subject = subject.lines().next().unwrap_or_default();
    (label.to_string(), printable(subject))
}

fn render_tool(call: &ToolCall, width: usize, is_open: bool) -> Vec<Line<'static>> {
    let (mark, color) = match call.status {
        ToolStatus::Running => ("◌", theme::WARNING),
        ToolStatus::Completed => ("●", theme::SUCCESS),
        ToolStatus::Failed => ("✗", theme::ERROR),
        ToolStatus::Canceled => ("○", theme::DISABLED),
    };
    let (label, subject) = describe(&call.detail, &call.name);
    let available = width.saturating_sub(label.chars().count() + 3);
    let mut lines = vec![Line::from(vec![
        span(format!("{mark} "), color),
        span(format!("{label} "), theme::TEXT),
        span(truncate(&subject, available), theme::MUTED),
    ])];
    if let Some(error) = call.error.as_deref().filter(|_| is_open) {
        lines.extend(detail_lines(error, width, theme::ERROR));
    }
    if is_open {
        lines.extend(render_detail(&call.detail, width));
    }
    lines
}

fn render_detail(detail: &ToolDetail, width: usize) -> Vec<Line<'static>> {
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
        ToolDetail::Read { .. } | ToolDetail::SubAgent { .. } => Vec::new(),
    }
}

fn detail_lines(text: &str, width: usize, color: ratatui::style::Color) -> Vec<Line<'static>> {
    let text = text.trim_end();
    if text.is_empty() {
        return Vec::new();
    }
    let total = text.lines().count();
    let mut lines: Vec<Line> = text
        .lines()
        .take(MAX_DETAIL_LINES)
        .map(|line| {
            let line = truncate(&printable(line), width.saturating_sub(4));
            Line::from(vec![span("  │ ", theme::BORDER), span(line, color)])
        })
        .collect();
    if total > MAX_DETAIL_LINES {
        let hidden = total - MAX_DETAIL_LINES;
        lines.push(Line::from(span(
            format!("  │ … {hidden} more lines"),
            theme::DISABLED,
        )));
    }
    lines
}

fn render_diff(diff: &str, width: usize) -> Vec<Line<'static>> {
    let is_header = |line: &str| {
        ["---", "+++", "diff ", "index ", "Index:", "===", "\\"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
    };
    let shown: Vec<&str> = diff.lines().filter(|line| !is_header(line)).collect();
    let text = shown.join("\n");
    let mut lines = detail_lines(&text, width, theme::MUTED);
    for (line, source) in lines.iter_mut().zip(&shown) {
        let (foreground, background) = match source.chars().next() {
            Some('+') => (theme::TEXT, theme::DIFF_ADDED),
            Some('-') => (theme::TEXT, theme::DIFF_REMOVED),
            _ => continue,
        };
        if let Some(content) = line.spans.get_mut(1) {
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
            .iter()
            .map(|line| line.to_string().trim_end().to_string())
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
                let lines = render(&item, 20, is_open);
                assert!(lines.iter().all(|line| line.width() <= 20), "{item:?}");
            }
        }
    }
}
