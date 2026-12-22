use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use grep_matcher::Matcher as _;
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
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(!options.is_case_sensitive)
        .word(options.is_whole_word)
        .fixed_strings(!options.is_regex)
        .line_terminator(Some(b'\n'))
        .build(&options.query)
        .context("reading the search pattern")?;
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
