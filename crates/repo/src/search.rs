use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result, ensure};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use grep_matcher::{Captures as _, Matcher as _};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::sinks::Lossy;
use grep_searcher::{BinaryDetection, SearcherBuilder};
use ignore::{WalkBuilder, WalkState};

const MAX_MATCHED_LINES: usize = 10_000;
/// Long lines come from generated files; only their start is kept.
const MAX_LINE_BYTES: usize = 2_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub query: String,
    pub is_case_sensitive: bool,
    pub is_whole_word: bool,
    pub is_regex: bool,
    pub includes_ignored: bool,
    /// Comma-separated globs or paths.
    pub include: String,
    pub exclude: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMatch {
    /// From 1.
    pub line: u32,
    pub text: String,
    /// Byte ranges of the matches in `text`.
    pub highlights: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMatches {
    pub path: String,
    pub lines: Vec<LineMatch>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub files: Vec<FileMatches>,
    pub is_limited: bool,
}

/// Stops a search that a newer one replaced.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_canceled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub fn search(root: &Path, options: &SearchOptions, cancel: &Cancel) -> Result<SearchResults> {
    if options.query.is_empty() {
        return Ok(SearchResults::default());
    }
    let matcher = matcher(options)?;
    let include = glob_set(&options.include)?;
    let exclude = glob_set(&options.exclude)?;
    let found = Mutex::new(Vec::new());
    let line_count = AtomicUsize::new(0);

    WalkBuilder::new(root)
        .hidden(false)
        .standard_filters(!options.includes_ignored)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build_parallel()
        .run(|| {
            Box::new(|entry| {
                if cancel.is_canceled() || line_count.load(Ordering::Relaxed) >= MAX_MATCHED_LINES {
                    return WalkState::Quit;
                }
                let Ok(entry) = entry else {
                    return WalkState::Continue;
                };
                if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                    return WalkState::Continue;
                }
                let Ok(relative) = entry.path().strip_prefix(root) else {
                    return WalkState::Continue;
                };
                let is_included = include.as_ref().is_none_or(|set| set.is_match(relative));
                let is_excluded = exclude.as_ref().is_some_and(|set| set.is_match(relative));
                if !is_included || is_excluded {
                    return WalkState::Continue;
                }
                let lines = search_file(entry.path(), &matcher, &line_count);
                if !lines.is_empty() {
                    found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(FileMatches {
                            path: relative.to_string_lossy().into_owned(),
                            lines,
                        });
                }
                WalkState::Continue
            })
        });

    let mut files = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(SearchResults {
        files,
        is_limited: line_count.into_inner() >= MAX_MATCHED_LINES,
    })
}

fn matcher(options: &SearchOptions) -> Result<RegexMatcher> {
    RegexMatcherBuilder::new()
        .case_insensitive(!options.is_case_sensitive)
        .word(options.is_whole_word)
        .fixed_strings(!options.is_regex)
        .line_terminator(Some(b'\n'))
        .build(&options.query)
        .context("reading the search pattern")
}

/// What to replace in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplaceTarget {
    Files(Vec<String>),
    /// A line as the search found it.
    Line {
        path: String,
        line: LineMatch,
    },
}

/// Replaces every match and returns how many there were. In a regular
/// expression's replacement `$1` and `${name}` stand for its groups.
pub fn replace(
    root: &Path,
    options: &SearchOptions,
    replacement: &str,
    target: &ReplaceTarget,
) -> Result<usize> {
    if options.query.is_empty() {
        return Ok(0);
    }
    let matcher = matcher(options)?;
    let (paths, only) = match target {
        ReplaceTarget::Files(paths) => (paths.as_slice(), None),
        ReplaceTarget::Line { path, line } => (std::slice::from_ref(path), Some(line)),
    };
    let mut count = 0;
    for path in paths {
        let file = root.join(path);
        let before = std::fs::read(&file).with_context(|| format!("reading {path}"))?;
        let mut after = Vec::with_capacity(before.len());
        let mut count_in_file = 0;
        for (number, whole) in (1..).zip(before.split_inclusive(|byte| *byte == b'\n')) {
            let (text, ending) = split_ending(whole);
            if only.is_some_and(|only| only.line != number) {
                after.extend_from_slice(whole);
                continue;
            }
            if let Some(only) = only {
                let is_same = String::from_utf8_lossy(text).starts_with(&only.text);
                ensure!(is_same, "{path} changed since the search");
            }
            let replaced = replace_line(&matcher, options, text, replacement, &mut after)?;
            count_in_file += replaced;
            after.extend_from_slice(ending);
        }
        if count_in_file > 0 {
            std::fs::write(&file, after).with_context(|| format!("writing {path}"))?;
        }
        count += count_in_file;
    }
    Ok(count)
}

fn split_ending(line: &[u8]) -> (&[u8], &[u8]) {
    let length = if line.ends_with(b"\r\n") {
        line.len() - 2
    } else if line.ends_with(b"\n") {
        line.len() - 1
    } else {
        line.len()
    };
    line.split_at(length)
}

fn replace_line(
    matcher: &RegexMatcher,
    options: &SearchOptions,
    line: &[u8],
    replacement: &str,
    output: &mut Vec<u8>,
) -> Result<usize> {
    let mut count = 0;
    let mut captures = matcher.new_captures()?;
    matcher.replace_with_captures(line, &mut captures, output, |captures, output| {
        count += 1;
        if options.is_regex {
            let index = |name: &str| matcher.capture_index(name);
            captures.interpolate(index, line, replacement.as_bytes(), output);
        } else {
            output.extend_from_slice(replacement.as_bytes());
        }
        true
    })?;
    Ok(count)
}

fn search_file(path: &Path, matcher: &RegexMatcher, line_count: &AtomicUsize) -> Vec<LineMatch> {
    let mut lines = Vec::new();
    let mut searcher = SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(0))
        .line_number(true)
        .build();
    let sink = Lossy(|number, line| {
        let line = line.trim_end_matches(['\n', '\r']);
        let end = line.floor_char_boundary(MAX_LINE_BYTES);
        let text = line.get(..end).unwrap_or_default();
        let mut highlights = Vec::new();
        matcher
            .find_iter(text.as_bytes(), |found| {
                highlights.push(found.start()..found.end());
                true
            })
            .ok();
        lines.push(LineMatch {
            line: u32::try_from(number).unwrap_or(u32::MAX),
            text: text.to_string(),
            highlights,
        });
        Ok(line_count.fetch_add(1, Ordering::Relaxed) + 1 < MAX_MATCHED_LINES)
    });
    searcher.search_path(matcher, path, sink).ok();
    lines
}

/// `None` when nothing is typed. A plain path also covers what is under it,
/// and a glob without a slash matches in any directory.
fn glob_set(patterns: &str) -> Result<Option<GlobSet>> {
    let mut builder = GlobSetBuilder::new();
    let mut is_empty = true;
    let trimmed = patterns
        .split(',')
        .map(|pattern| pattern.trim().trim_matches('/'))
        .filter(|pattern| !pattern.is_empty());
    for pattern in trimmed {
        is_empty = false;
        for variant in [
            pattern.to_string(),
            format!("{pattern}/**"),
            format!("**/{pattern}"),
            format!("**/{pattern}/**"),
        ] {
            let glob = GlobBuilder::new(&variant)
                .literal_separator(true)
                .build()
                .with_context(|| format!("reading the filter `{pattern}`"))?;
            builder.add(glob);
        }
    }
    if is_empty {
        return Ok(None);
    }
    Ok(Some(builder.build()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestRepo;

    fn repo() -> TestRepo {
        let repo = TestRepo::new();
        repo.write(".gitignore", "dist\n");
        repo.write("dist/out.js", "needle\n");
        repo.write("src/lib.rs", "one\n  let Needle = needle;\n");
        repo.write("src/deep/mod.ts", "needles\n");
        repo.write("a+b.txt", "a+b\naab\n");
        repo.write("image.bin", "needle\0\n");
        repo
    }

    fn found(repo: &TestRepo, options: SearchOptions) -> Vec<String> {
        search(repo.path(), &options, &Cancel::default())
            .unwrap()
            .files
            .iter()
            .flat_map(|file| {
                file.lines
                    .iter()
                    .map(|line| format!("{}:{} x{}", file.path, line.line, line.highlights.len()))
            })
            .collect()
    }

    fn query(query: &str) -> SearchOptions {
        SearchOptions {
            query: query.into(),
            ..SearchOptions::default()
        }
    }

    #[test]
    fn it_replaces_every_match_and_keeps_the_rest_as_it_is() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one One\r\nnone\n\none");
        repo.write("b.txt", "one\n");
        let files = ReplaceTarget::Files(vec!["a.txt".into()]);
        let options = SearchOptions {
            is_whole_word: true,
            ..query("one")
        };
        let count = replace(repo.path(), &options, "$1", &files).unwrap();
        assert_eq!(count, 3);
        assert_eq!(repo.read("a.txt"), "$1 $1\r\nnone\n\n$1");
        assert_eq!(repo.read("b.txt"), "one\n");
    }

    #[test]
    fn a_replacement_can_use_the_groups_of_a_regular_expression() {
        let repo = TestRepo::new();
        repo.write("a.txt", "get(key)\n");
        let files = ReplaceTarget::Files(vec!["a.txt".into()]);
        let options = SearchOptions {
            is_regex: true,
            ..query(r"get\((\w+)\)")
        };
        replace(repo.path(), &options, "map[$1]", &files).unwrap();
        assert_eq!(repo.read("a.txt"), "map[key]\n");
    }

    #[test]
    fn one_line_is_replaced_only_if_it_is_still_the_same() {
        let repo = TestRepo::new();
        repo.write("a.txt", "one\none\n");
        let line = ReplaceTarget::Line {
            path: "a.txt".into(),
            line: LineMatch {
                line: 2,
                text: "one".into(),
                highlights: Vec::new(),
            },
        };
        let replace_it = || replace(repo.path(), &query("one"), "two", &line);
        assert_eq!(replace_it().unwrap(), 1);
        assert_eq!(repo.read("a.txt"), "one\ntwo\n");
        assert!(replace_it().is_err());
        assert_eq!(repo.read("a.txt"), "one\ntwo\n");
    }

    #[test]
    fn it_finds_lines_and_every_match_in_them() {
        let repo = repo();
        assert_eq!(
            found(&repo, query("needle")),
            ["src/deep/mod.ts:1 x1", "src/lib.rs:2 x2"]
        );
        assert_eq!(found(&repo, query("")), Vec::<String>::new());
    }

    #[test]
    fn options_narrow_the_matches() {
        let repo = repo();
        let case = SearchOptions {
            is_case_sensitive: true,
            ..query("Needle")
        };
        assert_eq!(found(&repo, case), ["src/lib.rs:2 x1"]);
        let word = SearchOptions {
            is_whole_word: true,
            ..query("needle")
        };
        assert_eq!(found(&repo, word), ["src/lib.rs:2 x2"]);
        assert_eq!(found(&repo, query("a+b")), ["a+b.txt:1 x1"]);
        let regex = SearchOptions {
            is_regex: true,
            ..query("a+b")
        };
        assert_eq!(found(&repo, regex), ["a+b.txt:2 x1"]);
        let ignored = SearchOptions {
            includes_ignored: true,
            include: "dist".into(),
            ..query("needle")
        };
        assert_eq!(found(&repo, ignored), ["dist/out.js:1 x1"]);
    }

    #[test]
    fn filters_take_paths_and_globs() {
        let repo = repo();
        let filtered = |include: &str, exclude: &str| {
            found(
                &repo,
                SearchOptions {
                    include: include.into(),
                    exclude: exclude.into(),
                    ..query("needle")
                },
            )
        };
        assert_eq!(filtered("*.ts", ""), ["src/deep/mod.ts:1 x1"]);
        assert_eq!(filtered("src/, x", "deep"), ["src/lib.rs:2 x2"]);
        assert_eq!(filtered("", "src"), Vec::<String>::new());
    }

    #[test]
    fn a_broken_pattern_is_an_error_and_a_canceled_search_ends() {
        let repo = repo();
        let broken = SearchOptions {
            is_regex: true,
            ..query("(")
        };
        assert!(search(repo.path(), &broken, &Cancel::default()).is_err());
        let cancel = Cancel::default();
        cancel.cancel();
        let results = search(repo.path(), &query("needle"), &cancel).unwrap();
        assert!(results.files.is_empty());
    }
}
