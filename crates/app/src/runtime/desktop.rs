use std::ffi::OsString;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crossterm::clipboard::CopyToClipboard;

const OPENER: &str = if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

/// Opens web pages only, whatever the text came from.
pub(super) fn open_url(url: &str) {
    if !is_web_page(url) {
        return;
    }
    open(OsString::from(url));
}

pub(super) fn open_picture(path: PathBuf) {
    std::thread::spawn(move || {
        if path.is_absolute() && super::pictures::is_picture(&path) {
            open(path.into_os_string());
        }
    });
}

fn open(target: OsString) {
    let mut command = Command::new(OPENER);
    command
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::thread::spawn(move || command.status().ok());
}

fn is_web_page(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub(super) fn copy(text: String) {
    let is_remote = std::env::var_os("SSH_TTY").is_some();
    if cfg!(target_os = "macos") && !is_remote {
        std::thread::spawn(move || copy_with_program(&text).ok());
    } else {
        // Asks the terminal, which works across a remote connection.
        crossterm::execute!(std::io::stdout(), CopyToClipboard::to_clipboard_from(text)).ok();
    }
}

fn copy_with_program(text: &str) -> std::io::Result<()> {
    let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(text.as_bytes())?;
    }
    child.wait().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_open() {
        assert!(is_web_page("https://github.com/o/r/pull/1"));
        assert!(!is_web_page("file:///etc/passwd"));
        assert!(!is_web_page("-a Calculator"));
    }
}
