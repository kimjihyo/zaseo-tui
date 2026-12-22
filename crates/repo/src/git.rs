use std::path::Path;

use anyhow::Result;

use crate::process::{git, login_shell};
use crate::status::{Change, StatusEntry};

pub fn stage(root: &Path, paths: &[String]) -> Result<()> {
    with_paths(root, &["add", "--all"], paths)
}

pub fn unstage(root: &Path, paths: &[String]) -> Result<()> {
    if has_commits(root) {
        with_paths(root, &["reset", "--quiet", "HEAD"], paths)
    } else {
        with_paths(root, &["rm", "--cached", "--quiet", "-r"], paths)
    }
}

pub fn stage_all(root: &Path) -> Result<()> {
    git(root, &["add", "--all"]).map(drop)
}

pub fn unstage_all(root: &Path) -> Result<()> {
    unstage(root, &[".".to_string()])
}

/// Commits what is staged, or every tracked change when nothing is, as Zed
/// does. Goes through the user's shell so commit hooks find their tools.
pub fn commit(root: &Path, message: &str) -> Result<()> {
    let has_staged = !git(root, &["diff", "--cached", "--name-only"])?.is_empty();
    let args: &[&str] = if has_staged {
        &["commit", "--quiet", "-m", message]
    } else {
        &["commit", "--quiet", "--all", "-m", message]
    };
    login_shell("git", root, args).map(drop)
}

/// Brings a file back to its last commit. An untracked file goes to the trash,
/// since git has no copy of it.
pub fn restore(root: &Path, entry: &StatusEntry) -> Result<()> {
    match entry.change {
        Change::Untracked => crate::files::move_to_trash(&root.join(&entry.path)),
        Change::Added | Change::Renamed => {
            unstage(root, std::slice::from_ref(&entry.path))?;
            crate::files::move_to_trash(&root.join(&entry.path))
        }
        Change::Modified | Change::Deleted | Change::Conflicted => with_paths(
            root,
            &["restore", "--source=HEAD", "--staged", "--worktree"],
            std::slice::from_ref(&entry.path),
        ),
    }
}

pub fn push(root: &Path, branch: &str, has_upstream: bool) -> Result<()> {
    let args: &[&str] = if has_upstream {
        &["push", "--quiet"]
    } else {
        &["push", "--quiet", "--set-upstream", "origin", branch]
    };
    login_shell("git", root, args).map(drop)
}

pub fn pull(root: &Path) -> Result<()> {
    login_shell("git", root, &["pull", "--quiet", "--ff-only"]).map(drop)
}

pub fn fetch(root: &Path) -> Result<()> {
    login_shell("git", root, &["fetch", "--quiet", "--prune"]).map(drop)
}

pub(crate) fn has_commits(root: &Path) -> bool {
    git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
}

fn with_paths(root: &Path, command: &[&str], paths: &[String]) -> Result<()> {
    let mut args = vec!["--literal-pathspecs"];
    args.extend(command);
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    git(root, &args).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::{Staging, load_status};
    use crate::testing::TestRepo;

    fn staging(repo: &TestRepo) -> Vec<(String, Staging)> {
        load_status(repo.path())
            .unwrap()
            .unwrap()
            .entries
            .into_iter()
            .map(|entry| (entry.path, entry.staging))
            .collect()
    }

    #[test]
    fn staging_and_unstaging_work_before_the_first_commit() {
        let repo = TestRepo::new();
        repo.write("a[1].rs", "1\n");
        stage(repo.path(), &["a[1].rs".into()]).unwrap();
        assert_eq!(staging(&repo), [("a[1].rs".into(), Staging::Staged)]);
        unstage(repo.path(), &["a[1].rs".into()]).unwrap();
        assert_eq!(staging(&repo), [("a[1].rs".into(), Staging::Unstaged)]);
    }

    #[test]
    fn a_commit_takes_only_what_is_staged() {
        let repo = TestRepo::new();
        repo.commit("base", &[("a.rs", "1\n"), ("b.rs", "1\n")]);
        repo.write("a.rs", "2\n");
        repo.write("b.rs", "2\n");
        stage(repo.path(), &["a.rs".into()]).unwrap();
        commit(repo.path(), "change a").unwrap();
        assert_eq!(staging(&repo), [("b.rs".into(), Staging::Unstaged)]);
        commit(repo.path(), "change the rest").unwrap();
        assert_eq!(staging(&repo), []);
        assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "change the rest\n");
    }

    #[test]
    fn restoring_undoes_staged_and_unstaged_edits() {
        let repo = TestRepo::new();
        repo.commit("base", &[("a.rs", "1\n")]);
        repo.write("a.rs", "2\n");
        stage_all(repo.path()).unwrap();
        repo.write("a.rs", "3\n");
        let entry = load_status(repo.path()).unwrap().unwrap().entries.remove(0);
        restore(repo.path(), &entry).unwrap();
        assert_eq!(staging(&repo), []);
        let restored = std::fs::read_to_string(repo.path().join("a.rs")).unwrap();
        assert_eq!(restored, "1\n");
    }

    #[test]
    fn a_first_push_sets_the_upstream() {
        let remote = TestRepo::new_bare();
        let repo = TestRepo::new();
        repo.commit("base", &[("a.rs", "1\n")]);
        let url = remote.path().display().to_string();
        repo.git(&["remote", "add", "origin", &url]);
        push(repo.path(), "main", false).unwrap();
        let status = load_status(repo.path()).unwrap().unwrap();
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        pull(repo.path()).unwrap();
        fetch(repo.path()).unwrap();
    }
}
