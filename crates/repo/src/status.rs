use std::path::Path;

use anyhow::Result;

use crate::place::Place;
use crate::process::git;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    Deleted,
    Renamed,
    Conflicted,
    Untracked,
}

impl Change {
    pub fn letter(self) -> char {
        match self {
            Self::Added => 'A',
            Self::Modified => 'M',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Conflicted => '!',
            Self::Untracked => 'U',
        }
    }

    pub(crate) fn from_letter(letter: char) -> Option<Self> {
        match letter {
            'A' | 'C' => Some(Self::Added),
            'M' | 'T' => Some(Self::Modified),
            'D' => Some(Self::Deleted),
            'R' => Some(Self::Renamed),
            _ => None,
        }
    }
}

/// How much of a file's change is staged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Staging {
    Staged,
    Partial,
    Unstaged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    pub change: Change,
    pub staging: Staging,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub entries: Vec<StatusEntry>,
}

pub(crate) fn is_repository(root: &Path) -> bool {
    root.ancestors().any(|path| path.join(".git").exists())
}

/// `None` if this isn't a git repository.
pub fn load_status(root: &Path) -> Result<Option<Status>> {
    if !is_repository(root) {
        return Ok(None);
    }
    let output = git(
        root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
            "-z",
        ],
    )?;
    let mut status = parse(&output);
    let place = Place::of(root)?;
    for entry in &mut status.entries {
        entry.path = place.localize(&entry.path);
    }
    status
        .entries
        .sort_by(|left, right| left.path.cmp(&right.path));
    Ok(Some(status))
}

fn parse(output: &str) -> Status {
    let mut status = Status::default();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        let Some((kind, rest)) = record.split_once(' ') else {
            continue;
        };
        match kind {
            "#" => parse_header(rest, &mut status),
            "1" => status.entries.extend(parse_tracked(rest, 7)),
            "2" => {
                status.entries.extend(parse_tracked(rest, 8));
                records.next();
            }
            "u" => status
                .entries
                .extend(rest.splitn(10, ' ').nth(9).map(|path| StatusEntry {
                    path: path.to_string(),
                    change: Change::Conflicted,
                    staging: Staging::Unstaged,
                })),
            "?" => status.entries.push(StatusEntry {
                path: rest.to_string(),
                change: Change::Untracked,
                staging: Staging::Unstaged,
            }),
            _ => {}
        }
    }
    status
}

fn parse_header(header: &str, status: &mut Status) {
    let Some((key, value)) = header.split_once(' ') else {
        return;
    };
    match key {
        "branch.head" if value != "(detached)" => status.branch = Some(value.to_string()),
        "branch.upstream" => status.upstream = Some(value.to_string()),
        "branch.ab" => {
            for count in value.split(' ') {
                if let Some(ahead) = count.strip_prefix('+') {
                    status.ahead = ahead.parse().unwrap_or_default();
                } else if let Some(behind) = count.strip_prefix('-') {
                    status.behind = behind.parse().unwrap_or_default();
                }
            }
        }
        _ => {}
    }
}

/// `XY` followed by fields that come before the path.
fn parse_tracked(record: &str, fields_before_path: usize) -> Option<StatusEntry> {
    let mut fields = record.splitn(fields_before_path + 1, ' ');
    let mut letters = fields.next()?.chars();
    let index = Change::from_letter(letters.next()?);
    let worktree = Change::from_letter(letters.next()?);
    let path = fields.last()?.to_string();
    let staging = match (index, worktree) {
        (Some(_), Some(_)) => Staging::Partial,
        (Some(_), None) => Staging::Staged,
        _ => Staging::Unstaged,
    };
    let change = match (index, worktree) {
        (_, Some(Change::Deleted)) => Change::Deleted,
        (Some(index), _) => index,
        (None, Some(worktree)) => worktree,
        (None, None) => return None,
    };
    Some(StatusEntry {
        path,
        change,
        staging,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;

    fn summary(status: &Status) -> Vec<(char, Staging, &str)> {
        status
            .entries
            .iter()
            .map(|entry| (entry.change.letter(), entry.staging, entry.path.as_str()))
            .collect()
    }

    #[test]
    fn it_tells_staged_partial_and_unstaged_changes_apart() {
        let repo = TestRepo::new();
        repo.commit(
            "base",
            &[("both.rs", "1\n"), ("gone.rs", "1\n"), ("work.rs", "1\n")],
        );
        repo.write("both.rs", "2\n");
        repo.write("new file.rs", "1\n");
        repo.git(&["add", "both.rs", "new file.rs"]);
        repo.write("both.rs", "3\n");
        repo.write("work.rs", "2\n");
        repo.write("dir/한글.rs", "1\n");
        std::fs::remove_file(repo.path().join("gone.rs")).unwrap();
        let status = load_status(repo.path()).unwrap().unwrap();
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(
            summary(&status),
            [
                ('M', Staging::Partial, "both.rs"),
                ('U', Staging::Unstaged, "dir/한글.rs"),
                ('D', Staging::Unstaged, "gone.rs"),
                ('A', Staging::Staged, "new file.rs"),
                ('M', Staging::Unstaged, "work.rs"),
            ]
        );
    }

    #[test]
    fn a_rename_shows_its_new_path_and_a_conflict_its_state() {
        let status = parse(
            "# branch.head topic\0# branch.upstream origin/topic\0# branch.ab +2 -3\0\
             2 R. N... 100644 100644 100644 aaa bbb R100 new name.rs\0old name.rs\0\
             u UU N... 100644 100644 100644 100644 a b c clash.rs\0",
        );
        assert_eq!((status.ahead, status.behind), (2, 3));
        assert_eq!(status.upstream.as_deref(), Some("origin/topic"));
        assert_eq!(
            summary(&status),
            [
                ('R', Staging::Staged, "new name.rs"),
                ('!', Staging::Unstaged, "clash.rs"),
            ]
        );
    }

    #[test]
    fn a_detached_head_has_no_branch() {
        assert_eq!(parse("# branch.head (detached)\0").branch, None);
    }

    #[test]
    fn a_plain_directory_has_no_status() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(load_status(directory.path()).unwrap(), None);
    }
}
