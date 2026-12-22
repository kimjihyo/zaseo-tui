use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result};
use ignore::gitignore::Gitignore;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Reports changes until it is dropped.
#[derive(Debug)]
pub struct Watcher {
    _watcher: RecommendedWatcher,
}

/// Calls back, from another thread, whenever a file or the state of git
/// changes. A single save can cause several calls.
pub fn watch(root: &Path, on_change: impl Fn() + Send + 'static) -> Result<Watcher> {
    let filter = Filter::new(root)?;
    let outside = filter.git_paths_outside_root();
    let root = filter.root.clone();
    let mut watcher =
        notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => {}
            Ok(event) => {
                if event.need_rescan() || event.paths.iter().any(|path| filter.matters(path)) {
                    on_change();
                }
            }
            // Events were lost, so anything may have changed.
            Err(_) => on_change(),
        })?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .with_context(|| format!("watching {}", root.display()))?;
    for (path, mode) in outside {
        watcher
            .watch(&path, mode)
            .with_context(|| format!("watching {}", path.display()))?;
    }
    Ok(Watcher { _watcher: watcher })
}

#[derive(Debug)]
struct GitDirectories {
    /// Holds this working tree's `HEAD` and `index`.
    own: PathBuf,
    /// Holds the refs, which linked working trees share.
    common: PathBuf,
}

#[derive(Debug)]
struct Filter {
    root: PathBuf,
    git: Option<GitDirectories>,
    ignored: Gitignore,
}

impl Filter {
    fn new(root: &Path) -> Result<Self> {
        // The system reports real paths.
        let root = root
            .canonicalize()
            .with_context(|| format!("opening {}", root.display()))?;
        let (ignored, _) = Gitignore::new(root.join(".gitignore"));
        Ok(Self {
            git: find_git(&root),
            root,
            ignored,
        })
    }

    fn git_paths_outside_root(&self) -> Vec<(PathBuf, RecursiveMode)> {
        let Some(git) = &self.git else {
            return Vec::new();
        };
        [
            (git.own.clone(), RecursiveMode::NonRecursive),
            (git.common.join("refs"), RecursiveMode::Recursive),
        ]
        .into_iter()
        .filter(|(path, _)| !path.starts_with(&self.root) && path.exists())
        .collect()
    }

    fn matters(&self, path: &Path) -> bool {
        if path.extension() == Some(OsStr::new("lock")) && self.is_in_git(path) {
            return false;
        }
        if let Some(git) = &self.git {
            if let Ok(inside) = path.strip_prefix(&git.own) {
                return starts_with_any(inside, &["HEAD", "index", "refs", "packed-refs"]);
            }
            if let Ok(inside) = path.strip_prefix(&git.common) {
                return starts_with_any(inside, &["refs", "packed-refs"]);
            }
        }
        let Ok(inside) = path.strip_prefix(&self.root) else {
            return false;
        };
        let is_dependency =
            |component: Component| matches!(component.as_os_str().to_str(), Some("node_modules"));
        !inside.components().any(is_dependency)
            && !self
                .ignored
                .matched_path_or_any_parents(inside, false)
                .is_ignore()
    }

    fn is_in_git(&self, path: &Path) -> bool {
        self.git
            .as_ref()
            .is_some_and(|git| path.starts_with(&git.own) || path.starts_with(&git.common))
    }
}

fn starts_with_any(path: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| path.starts_with(name))
}

fn find_git(root: &Path) -> Option<GitDirectories> {
    let entry = root
        .ancestors()
        .map(|directory| directory.join(".git"))
        .find(|entry| entry.exists())?;
    if entry.is_dir() {
        return Some(GitDirectories {
            own: entry.clone(),
            common: entry,
        });
    }
    // A linked working tree has a file that says where its directory is.
    let link = std::fs::read_to_string(&entry).ok()?;
    let own = entry
        .parent()?
        .join(link.strip_prefix("gitdir:")?.trim())
        .canonicalize()
        .ok()?;
    let common = std::fs::read_to_string(own.join("commondir"))
        .ok()
        .and_then(|common| own.join(common.trim()).canonicalize().ok())
        .unwrap_or_else(|| own.clone());
    Some(GitDirectories { own, common })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    #[test]
    fn only_what_the_app_shows_matters() {
        let repo = TestRepo::new();
        repo.write(".gitignore", "/build\n*.log\n");
        let filter = Filter::new(repo.path()).unwrap();
        let matters = |path: &str| filter.matters(&filter.root.join(path));
        for path in ["src/a.rs", ".git/HEAD", ".git/index", ".git/refs/heads/x"] {
            assert!(matters(path), "{path}");
        }
        for path in [
            "build/out/a.o",
            "a.log",
            "web/node_modules/a/index.js",
            ".git/index.lock",
            ".git/objects/ab/cd",
            ".git/FETCH_HEAD",
        ] {
            assert!(!matters(path), "{path}");
        }
    }

    fn wait(changes: &Receiver<()>) -> bool {
        changes.recv_timeout(Duration::from_secs(10)).is_ok()
    }

    /// Forgets what creating the files reported.
    fn settle(changes: &Receiver<()>) {
        while changes.recv_timeout(Duration::from_millis(500)).is_ok() {}
    }

    #[test]
    fn saving_a_file_and_committing_are_noticed() {
        let repo = TestRepo::new();
        repo.commit("first", &[("a.txt", "one\n")]);
        let (sender, changes) = channel();
        let _watcher = watch(repo.path(), move || {
            sender.send(()).ok();
        })
        .unwrap();
        settle(&changes);
        repo.write("a.txt", "two\n");
        assert!(wait(&changes));
        settle(&changes);
        repo.git(&["commit", "--quiet", "--all", "--message", "second"]);
        assert!(wait(&changes));
    }

    #[test]
    fn a_linked_working_tree_notices_its_own_branch() {
        let repo = TestRepo::new();
        repo.commit("first", &[("a.txt", "one\n")]);
        let directory = tempfile::tempdir().unwrap();
        let linked = directory.path().join("linked");
        let linked_path = linked.to_str().unwrap();
        repo.git(&["worktree", "add", "--quiet", "-b", "other", linked_path]);
        let (sender, changes) = channel();
        let _watcher = watch(&linked, move || {
            sender.send(()).ok();
        })
        .unwrap();
        settle(&changes);
        repo.git(&["-C", linked_path, "checkout", "--quiet", "--detach"]);
        assert!(wait(&changes));
    }
}
