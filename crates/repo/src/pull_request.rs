use std::path::Path;

use anyhow::{Context as _, Result};
use serde::Deserialize;
use serde_json::Value;

use crate::diff::{FileDiff, parse_diff};
use crate::place::Place;
use crate::process::{git, login_shell};

const FIELDS: &str = "number,title,url,state,isDraft,reviewDecision,headRefName,baseRefName,additions,deletions,changedFiles";
const CHECKS_FIELD: &str = "statusCheckRollup";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PullRequestOverview {
    pub pull_request: Option<PullRequest>,
    pub stack: Option<Stack>,
    /// Why the stack couldn't be read, when it couldn't.
    pub stack_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub is_draft: bool,
    pub review_decision: String,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    status_check_rollup: Vec<Check>,
    /// The token `gh` uses may read the pull request but not its checks.
    #[serde(skip)]
    pub checks_unavailable: bool,
}

/// A check run (`status` and `conclusion`) or a commit status (`state`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Check {
    status: String,
    conclusion: String,
    state: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckCounts {
    pub passed: usize,
    pub failed: usize,
    pub pending: usize,
}

impl PullRequest {
    pub fn check_counts(&self) -> CheckCounts {
        let mut counts = CheckCounts::default();
        for check in &self.status_check_rollup {
            let verdict = if check.conclusion.is_empty() {
                check.state.as_str()
            } else {
                check.conclusion.as_str()
            };
            match verdict {
                "SUCCESS" | "NEUTRAL" | "SKIPPED" => counts.passed += 1,
                "FAILURE" | "ERROR" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED"
                | "STARTUP_FAILURE" => counts.failed += 1,
                _ if check.status == "COMPLETED" => counts.passed += 1,
                _ => counts.pending += 1,
            }
        }
        counts
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack {
    pub trunk: String,
    /// The bottom of the stack first.
    pub branches: Vec<StackBranch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StackBranch {
    pub name: String,
    pub is_current: bool,
    pub is_merged: bool,
    pub is_draft: bool,
    pub needs_rebase: bool,
    pub number: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StackCommand {
    Checkout(String),
    Sync,
    Rebase,
    Push,
    Submit,
}

impl StackCommand {
    fn args(&self) -> Vec<&str> {
        match self {
            Self::Checkout(branch) => vec!["stack", "checkout", branch],
            Self::Sync => vec!["stack", "sync"],
            Self::Rebase => vec!["stack", "rebase"],
            Self::Push => vec!["stack", "push"],
            Self::Submit => vec!["stack", "submit", "--auto"],
        }
    }
}

pub fn run_stack_command(root: &Path, command: &StackCommand) -> Result<()> {
    login_shell("gh", root, &command.args()).map(drop)
}

/// The current branch's pull request and stack. GitHub's stack comes first:
/// one made there, or in another clone, has no local `gh stack` state.
pub fn load_overview(root: &Path) -> Result<PullRequestOverview> {
    let (pull_request, local) = std::thread::scope(|scope| {
        let local = scope.spawn(|| load_local_stack(root));
        let pull_request = view_pull_request(root);
        let local = local
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("reading the local stack failed")));
        (pull_request, local)
    });
    let pull_request = pull_request?;
    let remote = match &pull_request {
        Some(pull_request) => load_remote_stack(root, pull_request),
        None => Ok(None),
    };
    let current_branch = git(root, &["branch", "--show-current"]).unwrap_or_default();
    let (stack, stack_error) = match choose_stack(remote, local, current_branch.trim()) {
        Ok(stack) => (stack, None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };
    Ok(PullRequestOverview {
        pull_request,
        stack,
        stack_error,
    })
}

pub fn load_pull_request_files(root: &Path, number: u64) -> Result<Vec<FileDiff>> {
    let output = login_shell("gh", root, &["pr", "diff", &number.to_string()])?;
    let place = Place::of(root)?;
    let mut files = parse_diff(&output);
    for file in &mut files {
        file.path = place.localize(&file.path);
    }
    Ok(files)
}

fn view_pull_request(root: &Path) -> Result<Option<PullRequest>> {
    let with_checks = format!("{FIELDS},{CHECKS_FIELD}");
    match view_fields(root, &with_checks) {
        Err(error) if says(&error, CHECKS_FIELD) => {
            let pull_request = view_fields(root, FIELDS)?;
            Ok(pull_request.map(|pull_request| PullRequest {
                checks_unavailable: true,
                ..pull_request
            }))
        }
        result => result,
    }
}

fn view_fields(root: &Path, fields: &str) -> Result<Option<PullRequest>> {
    match login_shell("gh", root, &["pr", "view", "--json", fields]) {
        Ok(output) => serde_json::from_str(&output)
            .map(Some)
            .context("reading `gh pr view`"),
        Err(error) if says(&error, "no pull requests found") => Ok(None),
        Err(error) => Err(error),
    }
}

fn says(error: &anyhow::Error, text: &str) -> bool {
    format!("{error:#}").contains(text)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalStack {
    trunk: String,
    branches: Vec<LocalBranch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalBranch {
    name: String,
    #[serde(default)]
    is_current: bool,
    #[serde(default)]
    is_merged: bool,
    #[serde(default)]
    needs_rebase: bool,
    /// Kept loose: `gh stack` doesn't document its shape.
    #[serde(default)]
    pr: Value,
}

impl From<LocalStack> for Stack {
    fn from(stack: LocalStack) -> Self {
        Self {
            trunk: stack.trunk,
            branches: stack
                .branches
                .into_iter()
                .map(|branch| StackBranch {
                    number: branch.pr.get("number").and_then(Value::as_u64),
                    is_draft: branch.pr.get("isDraft") == Some(&Value::Bool(true)),
                    name: branch.name,
                    is_current: branch.is_current,
                    is_merged: branch.is_merged,
                    needs_rebase: branch.needs_rebase,
                })
                .collect(),
        }
    }
}

fn load_local_stack(root: &Path) -> Result<Option<Stack>> {
    match login_shell("gh", root, &["stack", "view", "--json"]) {
        Ok(output) => {
            let stack: LocalStack =
                serde_json::from_str(&output).context("reading `gh stack view`")?;
            Ok(Some(stack.into()))
        }
        Err(error) if says(&error, "not part of a stack") => Ok(None),
        Err(error) => Err(error),
    }
}

/// A stack from GitHub's `repos/{owner}/{repo}/stacks`.
#[derive(Deserialize)]
struct RemoteStack {
    base: RemoteRef,
    pull_requests: Vec<RemotePullRequest>,
}

#[derive(Deserialize)]
struct RemoteRef {
    #[serde(rename = "ref")]
    name: String,
}

#[derive(Deserialize)]
struct RemotePullRequest {
    number: u64,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    merged_at: Option<String>,
    head: RemoteRef,
}

fn load_remote_stack(root: &Path, pull_request: &PullRequest) -> Result<Option<RemoteStack>> {
    let repository = repository_name(&pull_request.url)
        .with_context(|| format!("unexpected pull request URL {}", pull_request.url))?;
    let number = pull_request.number;
    let endpoint = format!("repos/{repository}/stacks?pull_request={number}");
    let output = login_shell("gh", root, &["api", &endpoint])?;
    let stacks: Vec<RemoteStack> =
        serde_json::from_str(&output).context("reading GitHub's stacks")?;
    Ok(stacks.into_iter().find(|stack| {
        stack
            .pull_requests
            .iter()
            .any(|pull_request| pull_request.number == number)
    }))
}

/// `{owner}/{repo}` of a pull request URL.
fn repository_name(url: &str) -> Option<&str> {
    let (repository, _) = url.split_once("/pull/")?;
    let (_, path) = repository.split_once("://")?;
    path.split_once('/').map(|(_, name)| name)
}

/// A local stack for the same branches still knows which need a rebase.
fn choose_stack(
    remote: Result<Option<RemoteStack>>,
    local: Result<Option<Stack>>,
    current_branch: &str,
) -> Result<Option<Stack>> {
    match remote {
        Ok(Some(remote)) => {
            let local = local.ok().flatten();
            Ok(Some(merge_stacks(remote, local.as_ref(), current_branch)))
        }
        Ok(None) => local,
        Err(remote_error) => match local {
            Ok(None) => Err(remote_error),
            local => local,
        },
    }
}

fn merge_stacks(remote: RemoteStack, local: Option<&Stack>, current_branch: &str) -> Stack {
    let branches = remote
        .pull_requests
        .into_iter()
        .map(|pull_request| {
            let name = pull_request.head.name;
            let local =
                local.and_then(|stack| stack.branches.iter().find(|branch| branch.name == name));
            StackBranch {
                is_current: name == current_branch,
                is_merged: pull_request.merged_at.is_some(),
                is_draft: pull_request.draft,
                needs_rebase: local.is_some_and(|branch| branch.needs_rebase),
                number: Some(pull_request.number),
                name,
            }
        })
        .collect();
    Stack {
        trunk: remote.base.name,
        branches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    fn remote() -> RemoteStack {
        serde_json::from_str(
            r#"{"base": {"ref": "main"}, "pull_requests": [
                {"number": 1, "merged_at": "2026-01-01", "head": {"ref": "one"}},
                {"number": 2, "draft": true, "merged_at": null, "head": {"ref": "two"}}
            ]}"#,
        )
        .unwrap()
    }

    fn local() -> Stack {
        let stack: LocalStack = serde_json::from_str(
            r#"{"trunk": "main", "branches": [
                {"name": "two", "isCurrent": true, "needsRebase": true, "pr": {"number": 2, "isDraft": true}},
                {"name": "three", "pr": null}
            ]}"#,
        )
        .unwrap();
        stack.into()
    }

    #[test]
    fn checks_count_by_their_verdict() {
        let pull_request: PullRequest = serde_json::from_str(
            r#"{"number": 7, "url": "u", "statusCheckRollup": [
                {"status": "COMPLETED", "conclusion": "SUCCESS"},
                {"status": "COMPLETED", "conclusion": "FAILURE"},
                {"status": "IN_PROGRESS", "conclusion": ""},
                {"state": "PENDING"},
                {"state": "SUCCESS"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            pull_request.check_counts(),
            CheckCounts {
                passed: 2,
                failed: 1,
                pending: 2
            }
        );
    }

    #[test]
    fn github_decides_the_stack_and_the_local_one_adds_rebase_state() {
        let stack = choose_stack(Ok(Some(remote())), Ok(Some(local())), "two")
            .unwrap()
            .unwrap();
        let names: Vec<_> = stack
            .branches
            .iter()
            .map(|branch| (branch.name.as_str(), branch.is_current, branch.needs_rebase))
            .collect();
        assert_eq!(names, [("one", false, false), ("two", true, true)]);
        assert!(stack.branches[0].is_merged);
    }

    #[test]
    fn the_local_stack_stands_in_when_github_has_none_or_fails() {
        let kept = choose_stack(Ok(None), Ok(Some(local())), "two").unwrap();
        assert_eq!(kept, Some(local()));
        let kept = choose_stack(Err(anyhow!("offline")), Ok(Some(local())), "two").unwrap();
        assert_eq!(kept, Some(local()));
        let error = choose_stack(Err(anyhow!("offline")), Ok(None), "two").unwrap_err();
        assert_eq!(error.to_string(), "offline");
    }

    #[test]
    fn a_pull_request_url_names_its_repository() {
        assert_eq!(
            repository_name("https://github.com/owner/repo/pull/12"),
            Some("owner/repo")
        );
        assert_eq!(repository_name("https://github.com/owner/repo"), None);
    }
}
