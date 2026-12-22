//! Keeps the layers apart, so that state stays testable without IO.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn sources(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(sources(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

fn assert_free_of(layer: &str, forbidden: &[&str]) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(layer);
    for file in sources(&directory) {
        let source = std::fs::read_to_string(&file).unwrap();
        for name in forbidden {
            assert!(!source.contains(name), "{} uses `{name}`", file.display());
        }
    }
}

const IO: [&str; 7] = [
    "tokio",
    "std::process",
    "std::fs",
    "std::thread",
    "std::env",
    "std::time::Instant",
    "crate::runtime",
];

#[test]
fn state_and_input_do_no_io() {
    assert_free_of("state", &IO);
    assert_free_of("state", &["crate::view", "crossterm"]);
    assert_free_of(
        "input",
        &["tokio", "std::process", "crate::runtime", "crate::view"],
    );
}

#[test]
fn the_view_only_draws() {
    assert_free_of("view", &IO);
}
