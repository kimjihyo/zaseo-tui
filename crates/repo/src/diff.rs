use std::path::Path;

use anyhow::Result;

use crate::history::EMPTY_TREE;
use crate::process::{git, git_allowing};
use crate::status::{Change, StatusEntry};

/// Enough context to show a file whole, as the working tree's diffs do.
const WHOLE_FILE: &str = "--unified=1000000";
const SOME_CONTEXT: &str = "--unified=5";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
    /// Lines left out between two hunks.
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// The line's number in the new file; for a removed line, the number of
    /// the line that comes after it.
    pub new_line: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub change: Change,
    pub is_binary: bool,
    pub additions: usize,
    pub deletions: usize,
    pub lines: Vec<DiffLine>,
}

/// A file's changes since the last commit, staged or not.
pub fn worktree_diff(root: &Path, entry: &StatusEntry) -> Result<FileDiff> {
    let path = entry.path.as_str();
    let output = if entry.change == Change::Untracked {
        let args = ["diff", "--no-index", WHOLE_FILE, "--", "/dev/null", path];
        git_allowing(root, &args, &[1])?
    } else {
        let base = if crate::git::has_commits(root) {
            "HEAD"
        } else {
            EMPTY_TREE
        };
        git(root, &["diff", base, WHOLE_FILE, "--", path])?
    };
    Ok(single(parse_diff(&output), path, entry.change))
}

pub fn commit_file_diff(
    root: &Path,
    parent: Option<&str>,
    sha: &str,
    path: &str,
) -> Result<FileDiff> {
    let base = parent.unwrap_or(EMPTY_TREE);
    let output = git(
        root,
        &["diff", "--no-renames", SOME_CONTEXT, base, sha, "--", path],
    )?;
    Ok(single(parse_diff(&output), path, Change::Modified))
}

/// `path` starts at the directory, unlike the one in git's output.
fn single(diffs: Vec<FileDiff>, path: &str, change: Change) -> FileDiff {
    let diff = diffs.into_iter().next().unwrap_or_else(|| FileDiff {
        path: String::new(),
        change,
        is_binary: false,
        additions: 0,
        deletions: 0,
        lines: Vec::new(),
    });
    FileDiff {
        path: path.to_string(),
        ..diff
    }
}

/// Reads git's unified diff of any number of files.
pub(crate) fn parse_diff(output: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut hunk = Hunk::default();
    for line in output.lines() {
        if hunk.is_open() {
            if let Some(file) = files.last_mut() {
                hunk.take(line, file);
            }
            continue;
        }
        if let Some(paths) = line.strip_prefix("diff --git ") {
            files.push(FileDiff {
                path: path_in_header(paths),
                change: Change::Modified,
                is_binary: false,
                additions: 0,
                deletions: 0,
                lines: Vec::new(),
            });
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if let Some(header) = line.strip_prefix("@@ ") {
            hunk = Hunk::parse(header);
            if !file.lines.is_empty() || hunk.new_line > 1 {
                file.lines.push(DiffLine {
                    kind: DiffLineKind::Gap,
                    new_line: hunk.new_line,
                    text: String::new(),
                });
            }
        } else {
            read_file_header(line, file);
        }
    }
    files
}

fn read_file_header(line: &str, file: &mut FileDiff) {
    if line.starts_with("new file") {
        file.change = Change::Added;
    } else if line.starts_with("deleted file") {
        file.change = Change::Deleted;
    } else if let Some(path) = line.strip_prefix("rename to ") {
        file.change = Change::Renamed;
        file.path = path.to_string();
    } else if line.starts_with("Binary files") {
        file.is_binary = true;
    } else if let Some(path) = line.strip_prefix("+++ b/") {
        file.path = path.trim_end_matches('\t').to_string();
    }
}

/// `a/<path> b/<path>`, where both paths are the same unless git says
/// otherwise on a later line.
fn path_in_header(paths: &str) -> String {
    let half = paths.len().saturating_sub(1) / 2;
    paths
        .get(half + 1..)
        .and_then(|path| path.strip_prefix("b/"))
        .unwrap_or(paths)
        .to_string()
}

#[derive(Default)]
struct Hunk {
    old_left: u32,
    new_left: u32,
    new_line: u32,
}

impl Hunk {
    /// `-start,count +start,count @@ …`
    fn parse(header: &str) -> Self {
        let mut ranges = header.split(' ');
        let (_, old_left) = parse_range(ranges.next(), '-');
        let (new_line, new_left) = parse_range(ranges.next(), '+');
        Self {
            old_left,
            new_left,
            new_line: new_line.max(1),
        }
    }

    fn is_open(&self) -> bool {
        self.old_left > 0 || self.new_left > 0
    }

    fn take(&mut self, line: &str, file: &mut FileDiff) {
        let mut chars = line.chars();
        let kind = match chars.next() {
            Some('+') => DiffLineKind::Added,
            Some('-') => DiffLineKind::Removed,
            Some('\\') => return,
            _ => DiffLineKind::Context,
        };
        file.lines.push(DiffLine {
            kind,
            new_line: self.new_line,
            text: chars.as_str().to_string(),
        });
        if kind != DiffLineKind::Added {
            self.old_left = self.old_left.saturating_sub(1);
        }
        if kind != DiffLineKind::Removed {
            self.new_left = self.new_left.saturating_sub(1);
            self.new_line += 1;
        }
        match kind {
            DiffLineKind::Added => file.additions += 1,
            DiffLineKind::Removed => file.deletions += 1,
            DiffLineKind::Context | DiffLineKind::Gap => {}
        }
    }
}

fn parse_range(range: Option<&str>, sign: char) -> (u32, u32) {
    let range = range
        .and_then(|range| range.strip_prefix(sign))
        .unwrap_or_default();
    let (start, count) = range.split_once(',').unwrap_or((range, "1"));
    (
        start.parse().unwrap_or_default(),
        count.parse().unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::load_status;
    use crate::testing::TestRepo;

    fn rendered(diff: &FileDiff) -> Vec<String> {
        diff.lines
            .iter()
            .map(|line| {
                let sign = match line.kind {
                    DiffLineKind::Context => ' ',
                    DiffLineKind::Added => '+',
                    DiffLineKind::Removed => '-',
                    DiffLineKind::Gap => '~',
                };
                format!("{}{sign}{}", line.new_line, line.text)
            })
            .collect()
    }

    #[test]
    fn a_working_tree_diff_shows_the_whole_file() {
        let repo = TestRepo::new();
        repo.commit("base", &[("a b.rs", "one\ntwo\n--three\n")]);
        repo.write("a b.rs", "one\n2\n++three\n");
        let entry = load_status(repo.path()).unwrap().unwrap().entries.remove(0);
        let diff = worktree_diff(repo.path(), &entry).unwrap();
        assert_eq!(diff.path, "a b.rs");
        assert_eq!((diff.additions, diff.deletions), (2, 2));
        assert_eq!(
            rendered(&diff),
            ["1 one", "2-two", "2---three", "2+2", "3+++three"]
        );
    }

    #[test]
    fn an_untracked_file_is_all_additions() {
        let repo = TestRepo::new();
        repo.write("new.rs", "one\ntwo\n");
        let entry = load_status(repo.path()).unwrap().unwrap().entries.remove(0);
        let diff = worktree_diff(repo.path(), &entry).unwrap();
        assert_eq!((diff.path.as_str(), diff.change), ("new.rs", Change::Added));
        assert_eq!(rendered(&diff), ["1+one", "2+two"]);
    }

    #[test]
    fn a_commit_diff_marks_the_lines_it_leaves_out() {
        let repo = TestRepo::new();
        let numbers = |changed: &str| {
            (1..=40)
                .map(|line| match line {
                    3 | 37 => format!("{changed}{line}\n"),
                    _ => format!("{line}\n"),
                })
                .collect::<String>()
        };
        let parent = repo.commit("base", &[("a.rs", &numbers(""))]);
        let sha = repo.commit("change", &[("a.rs", &numbers("x"))]);
        let diff = commit_file_diff(repo.path(), Some(&parent), &sha, "a.rs").unwrap();
        let gaps: Vec<u32> = diff
            .lines
            .iter()
            .filter(|line| line.kind == DiffLineKind::Gap)
            .map(|line| line.new_line)
            .collect();
        assert_eq!(gaps, [32]);
        assert_eq!((diff.additions, diff.deletions), (2, 2));
    }

    #[test]
    fn the_first_commit_compares_with_nothing() {
        let repo = TestRepo::new();
        let sha = repo.commit("base", &[("a.rs", "one\n")]);
        let diff = commit_file_diff(repo.path(), None, &sha, "a.rs").unwrap();
        assert_eq!(rendered(&diff), ["1+one"]);
    }

    #[test]
    fn a_diff_of_many_files_keeps_each_ones_kind() {
        let files = parse_diff(
            "diff --git a/x.png b/x.png\nindex 1..2 100644\nBinary files a/x.png and b/x.png differ\n\
             diff --git a/old.rs b/new.rs\nsimilarity index 100%\nrename from old.rs\nrename to new.rs\n\
             diff --git a/gone.rs b/gone.rs\ndeleted file mode 100644\n--- a/gone.rs\n+++ /dev/null\n\
             @@ -1 +0,0 @@\n-one\n\\ No newline at end of file\n",
        );
        let kinds: Vec<_> = files
            .iter()
            .map(|file| (file.path.as_str(), file.change, file.is_binary))
            .collect();
        assert_eq!(
            kinds,
            [
                ("x.png", Change::Modified, true),
                ("new.rs", Change::Renamed, false),
                ("gone.rs", Change::Deleted, false),
            ]
        );
        assert_eq!(rendered(&files[2]), ["1-one"]);
    }
}
