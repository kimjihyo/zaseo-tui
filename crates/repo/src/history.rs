use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use crate::graph::{GraphBuilder, GraphColor, GraphRow};
use crate::place::Place;
use crate::process::git;
use crate::status::Change;

pub(crate) const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

const FIELD: char = '\u{1f}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefBadge {
    pub name: String,
    pub color: GraphColor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Seconds since the epoch.
    pub time: i64,
    pub subject: String,
    pub badges: Vec<RefBadge>,
    pub tags: Vec<String>,
    pub graph: GraphRow,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    pub commits: Vec<Commit>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub change: Change,
}

/// The latest `limit` commits of the current branch and its upstream.
pub fn load_history(root: &Path, limit: usize) -> Result<History> {
    if !crate::git::has_commits(root) {
        return Ok(History::default());
    }
    let upstream = git(
        root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .ok()
    .map(|name| name.trim().to_string());
    let count = format!("--max-count={}", limit + 1);
    let format = format!("--format=%H{FIELD}%P{FIELD}%an{FIELD}%at{FIELD}%D{FIELD}%s");
    let mut args = vec![
        "log",
        "--topo-order",
        "--decorate=short",
        "-z",
        &count,
        &format,
        "HEAD",
    ];
    args.extend(upstream.as_deref());
    let output = git(root, &args)?;
    Ok(parse_history(&output, upstream.as_deref(), limit))
}

struct Record<'a> {
    sha: &'a str,
    parents: Vec<String>,
    author: &'a str,
    time: i64,
    decorations: Vec<&'a str>,
    subject: &'a str,
}

fn parse_record(record: &str) -> Option<Record<'_>> {
    let mut fields = record.splitn(6, FIELD);
    Some(Record {
        sha: fields.next()?,
        parents: fields.next()?.split_whitespace().map(Into::into).collect(),
        author: fields.next()?,
        time: fields.next()?.parse().ok()?,
        decorations: fields
            .next()?
            .split(", ")
            .filter(|name| !name.is_empty())
            .collect(),
        subject: fields.next()?,
    })
}

fn badges(decorations: &[&str], upstream: Option<&str>) -> Vec<RefBadge> {
    let local = decorations
        .iter()
        .find_map(|name| name.strip_prefix("HEAD -> "))
        .map(|name| RefBadge {
            name: name.to_string(),
            color: GraphColor::Local,
        });
    let remote = upstream
        .filter(|upstream| decorations.contains(upstream))
        .map(|name| RefBadge {
            name: name.to_string(),
            color: GraphColor::Remote,
        });
    local.into_iter().chain(remote).collect()
}

fn parse_history(output: &str, upstream: Option<&str>, limit: usize) -> History {
    let records: Vec<Record> = output.split('\0').filter_map(parse_record).collect();
    let mut ref_colors = HashMap::new();
    let mut head = None;
    for record in &records {
        let is_head = record
            .decorations
            .iter()
            .any(|name| *name == "HEAD" || name.starts_with("HEAD -> "));
        if is_head {
            head = Some(record.sha.to_string());
        }
        if let Some(badge) = badges(&record.decorations, upstream).first() {
            ref_colors.insert(record.sha.to_string(), badge.color);
        }
    }
    let mut graph = GraphBuilder::new(head, ref_colors);
    let has_more = records.len() > limit;
    let commits = records
        .into_iter()
        .take(limit)
        .map(|record| Commit {
            graph: graph.next_row(record.sha, &record.parents),
            badges: badges(&record.decorations, upstream),
            tags: record
                .decorations
                .iter()
                .filter_map(|name| name.strip_prefix("tag: "))
                .map(str::to_string)
                .collect(),
            sha: record.sha.to_string(),
            parents: record.parents,
            author: record.author.to_string(),
            time: record.time,
            subject: record.subject.to_string(),
        })
        .collect();
    History { commits, has_more }
}

pub fn commit_files(root: &Path, parent: Option<&str>, sha: &str) -> Result<Vec<ChangedFile>> {
    let base = parent.unwrap_or(EMPTY_TREE);
    let output = git(
        root,
        &["diff", "--name-status", "--no-renames", "-z", base, sha],
    )?;
    let place = Place::of(root)?;
    let mut fields = output.split('\0');
    let mut files = Vec::new();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let change = status.chars().next().and_then(Change::from_letter);
        files.push(ChangedFile {
            path: place.localize(path),
            change: change.unwrap_or(Change::Modified),
        });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;

    #[test]
    fn it_lists_commits_with_their_branches_and_tags() {
        let remote = TestRepo::new_bare();
        let repo = TestRepo::new();
        repo.commit("base", &[("a.rs", "1\n")]);
        repo.git(&["tag", "v1"]);
        let url = remote.path().display().to_string();
        repo.git(&["remote", "add", "origin", &url]);
        repo.git(&["push", "--quiet", "--set-upstream", "origin", "main"]);
        repo.commit("next", &[("a.rs", "2\n")]);

        let history = load_history(repo.path(), 10).unwrap();
        let names = |commit: &Commit| -> Vec<String> {
            commit
                .badges
                .iter()
                .map(|badge| badge.name.clone())
                .collect()
        };
        assert_eq!(history.commits[0].subject, "next");
        assert_eq!(names(&history.commits[0]), ["main"]);
        assert_eq!(names(&history.commits[1]), ["origin/main"]);
        assert_eq!(history.commits[1].tags, ["v1"]);
        assert!(!history.has_more);
        assert!(load_history(repo.path(), 1).unwrap().has_more);
    }

    #[test]
    fn a_repository_without_commits_has_no_history() {
        assert_eq!(
            load_history(TestRepo::new().path(), 10).unwrap(),
            History::default()
        );
    }

    #[test]
    fn a_commit_lists_the_files_it_changed() {
        let repo = TestRepo::new();
        let first = repo.commit("base", &[("a.rs", "1\n"), ("b.rs", "1\n")]);
        std::fs::remove_file(repo.path().join("b.rs")).unwrap();
        let second = repo.commit("next", &[("a.rs", "2\n"), ("c d.rs", "1\n")]);
        let list = |parent: Option<&str>, sha: &str| -> Vec<(char, String)> {
            commit_files(repo.path(), parent, sha)
                .unwrap()
                .into_iter()
                .map(|file| (file.change.letter(), file.path))
                .collect()
        };
        assert_eq!(
            list(None, &first),
            [('A', "a.rs".into()), ('A', "b.rs".into())]
        );
        assert_eq!(
            list(Some(&first), &second),
            [
                ('M', "a.rs".into()),
                ('D', "b.rs".into()),
                ('A', "c d.rs".into())
            ]
        );
    }
}
