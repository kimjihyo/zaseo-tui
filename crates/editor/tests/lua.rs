//! Runs the scripts in `nvim-tests/` with the bundled Lua modules loaded.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

fn run(script: &str) {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("nvim")
        .args(["--clean", "--headless", "--cmd"])
        .arg(format!("set rtp^={}", repository.join("nvim").display()))
        .arg("-l")
        .arg(repository.join("nvim-tests").join(script))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
}

#[test]
fn definition() {
    run("definition.lua");
}

#[test]
fn lookup() {
    run("lookup.lua");
}

#[test]
fn typescript() {
    run("typescript.lua");
}

#[test]
fn format() {
    run("format.lua");
}
