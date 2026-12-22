/// A remark on lines of a file, waiting to be sent to the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineComment {
    pub path: String,
    pub first_line: u32,
    pub last_line: u32,
    pub text: String,
}

impl LineComment {
    pub fn location(&self) -> String {
        let Self {
            path,
            first_line,
            last_line,
            ..
        } = self;
        if first_line == last_line {
            format!("{path}:{first_line}")
        } else {
            format!("{path}:{first_line}-{last_line}")
        }
    }
}

/// The message an agent gets: one list item per comment.
pub fn format(comments: &[LineComment]) -> String {
    let items: Vec<String> = comments
        .iter()
        .map(|comment| {
            let text = comment.text.trim().replace('\n', "\n  ");
            format!("- `{}`: {text}", comment.location())
        })
        .collect();
    items.join("\n")
}

pub fn append_to_draft(draft: &str, addition: &str) -> String {
    let kept = draft.trim_end();
    if kept.is_empty() {
        addition.to_string()
    } else {
        format!("{kept}\n\n{addition}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_become_a_list_that_names_their_lines() {
        let comment = |first_line, last_line, text: &str| LineComment {
            path: "src/a.rs".into(),
            first_line,
            last_line,
            text: text.into(),
        };
        assert_eq!(
            format(&[
                comment(3, 3, "rename this"),
                comment(5, 9, "split\nit up\n")
            ]),
            "- `src/a.rs:3`: rename this\n- `src/a.rs:5-9`: split\n  it up"
        );
    }

    #[test]
    fn they_go_after_what_is_already_written() {
        assert_eq!(append_to_draft("  \n", "- x"), "- x");
        assert_eq!(
            append_to_draft("Please fix:\n", "- x"),
            "Please fix:\n\n- x"
        );
    }
}
