use std::cmp::Ordering;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use ignore::WalkBuilder;
use ignore::gitignore::GitignoreBuilder;

const MAX_LISTED_FILES: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the root, with `/` between components.
    pub path: String,
    pub is_directory: bool,
    pub is_ignored: bool,
}

/// A directory's entries, directories first.
pub fn list_directory(root: &Path, directory: &str) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(root.join(directory))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == ".DS_Store" {
            continue;
        }
        let path = if directory.is_empty() {
            name
        } else {
            format!("{directory}/{name}")
        };
        let is_directory = entry.path().is_dir();
        entries.push(Entry {
            path,
            is_directory,
            is_ignored: false,
        });
    }
    mark_ignored(root, directory, &mut entries);
    entries.sort_by(compare_entries);
    Ok(entries)
}

fn compare_entries(left: &Entry, right: &Entry) -> Ordering {
    right
        .is_directory
        .cmp(&left.is_directory)
        .then_with(|| left.path.to_lowercase().cmp(&right.path.to_lowercase()))
        .then_with(|| left.path.cmp(&right.path))
}

/// Applies the `.gitignore` files from the root down to the directory.
fn mark_ignored(root: &Path, directory: &str, entries: &mut [Entry]) {
    let mut builder = GitignoreBuilder::new(root);
    let mut current = root.to_path_buf();
    builder.add(current.join(".gitignore"));
    builder.add(root.join(".git/info/exclude"));
    for component in directory.split('/').filter(|part| !part.is_empty()) {
        current.push(component);
        builder.add(current.join(".gitignore"));
    }
    let Ok(rules) = builder.build() else {
        return;
    };
    for entry in entries {
        entry.is_ignored = rules
            .matched_path_or_any_parents(&entry.path, entry.is_directory)
            .is_ignore();
    }
}

/// Every file that isn't ignored, for finding one by name.
pub fn list_files(root: &Path) -> Vec<String> {
    let mut files: Vec<String> = WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let path = entry.path().strip_prefix(root).ok()?;
            Some(path.to_string_lossy().into_owned())
        })
        .take(MAX_LISTED_FILES)
        .collect();
    files.sort();
    files
}

/// Names come from a prompt, so they must stay inside the root.
pub fn validate_new_name(path: &str) -> Result<()> {
    let is_inside = !path.is_empty()
        && !path.starts_with('/')
        && path
            .trim_end_matches('/')
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    if !is_inside {
        bail!("`{path}` isn't a path inside the project");
    }
    Ok(())
}

/// Creates a file, or a directory when the path ends with `/`.
pub fn create_entry(root: &Path, path: &str) -> Result<()> {
    validate_new_name(path)?;
    let target = root.join(path);
    if target.exists() {
        bail!("{path} already exists");
    }
    if path.ends_with('/') {
        return std::fs::create_dir_all(&target).with_context(|| format!("creating {path}"));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, "").with_context(|| format!("creating {path}"))
}

pub fn rename_entry(root: &Path, from: &str, to: &str) -> Result<()> {
    validate_new_name(to)?;
    let target = root.join(to);
    let is_case_change = from.to_lowercase() == to.to_lowercase();
    if target.exists() && !is_case_change {
        bail!("{to} already exists");
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(root.join(from), target).with_context(|| format!("renaming {from}"))
}

pub fn move_to_trash(path: &Path) -> Result<()> {
    trash::delete(path).with_context(|| format!("moving {} to the trash", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;

    #[test]
    fn a_directory_lists_folders_first_and_marks_ignored_entries() {
        let repo = TestRepo::new();
        repo.write(".gitignore", "target/\n*.log\n");
        repo.write("src/.gitignore", "gen.rs\n");
        for path in [
            "b.rs",
            "A.rs",
            "x.log",
            "target/out",
            "src/gen.rs",
            "src/lib.rs",
        ] {
            repo.write(path, "");
        }
        let list = |directory: &str| -> Vec<(String, bool)> {
            list_directory(repo.path(), directory)
                .unwrap()
                .into_iter()
                .map(|entry| (entry.path, entry.is_ignored))
                .collect()
        };
        assert_eq!(
            list(""),
            [
                ("src".into(), false),
                ("target".into(), true),
                (".gitignore".into(), false),
                ("A.rs".into(), false),
                ("b.rs".into(), false),
                ("x.log".into(), true),
            ]
        );
        assert_eq!(
            list("src"),
            [
                ("src/.gitignore".into(), false),
                ("src/gen.rs".into(), true),
                ("src/lib.rs".into(), false),
            ]
        );
    }

    #[test]
    fn finding_files_skips_ignored_ones_but_not_hidden_ones() {
        let repo = TestRepo::new();
        repo.write(".gitignore", "out\n");
        repo.write("out/a.js", "");
        repo.write(".github/ci.yml", "");
        repo.write("src/lib.rs", "");
        assert_eq!(
            list_files(repo.path()),
            [".github/ci.yml", ".gitignore", "src/lib.rs"]
        );
    }

    #[test]
    fn new_names_stay_inside_the_project_and_never_overwrite() {
        let repo = TestRepo::new();
        for path in ["", "/etc/x", "../x", "a/../../x", "a//b"] {
            assert!(create_entry(repo.path(), path).is_err(), "{path}");
        }
        create_entry(repo.path(), "a/b.rs").unwrap();
        create_entry(repo.path(), "c/").unwrap();
        assert!(repo.path().join("c").is_dir());
        assert!(create_entry(repo.path(), "a/b.rs").is_err());
        repo.write("taken.rs", "keep");
        assert!(rename_entry(repo.path(), "a/b.rs", "taken.rs").is_err());
        rename_entry(repo.path(), "a/b.rs", "d/e.rs").unwrap();
        assert!(repo.path().join("d/e.rs").is_file());
    }
}
