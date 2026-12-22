use std::path::Path;
use std::process::{Command, Output, Stdio};

use anyhow::{Context as _, Result, bail};
use process_wrap::std::{CommandWrap, ProcessSession};

/// Printed just before the program runs, so output from the user's shell
/// startup files can be told apart from the program's.
const OUTPUT_MARKER: &str = "\u{1e}zaseo-output\u{1e}";

pub(crate) fn git(directory: &Path, args: &[&str]) -> Result<String> {
    git_allowing(directory, args, &[])
}

/// Runs git, accepting these exit codes besides zero.
pub(crate) fn git_allowing(directory: &Path, args: &[&str], accepted: &[i32]) -> Result<String> {
    let mut command = Command::new("git");
    command
        .args(["--no-optional-locks", "-c", "core.quotepath=off"])
        .args(args)
        .current_dir(directory)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("LC_ALL", "C.UTF-8");
    let output = run(command).context("running git")?;
    let is_accepted = output
        .status
        .code()
        .is_some_and(|code| accepted.contains(&code));
    if output.status.success() || is_accepted {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    bail!("{}", failure(&output, "git"))
}

/// Runs a program through the user's interactive login shell, so functions and
/// environment that pick a GitHub account or key per directory apply. Without
/// a terminal it never waits on a prompt.
pub(crate) fn login_shell(program: &str, directory: &Path, args: &[&str]) -> Result<String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
    let script = format!("printf '%s' '{OUTPUT_MARKER}'; \"$@\"");
    let mut command = Command::new(&shell);
    command
        .args(["-lic", script.as_str(), "zaseo", program])
        .args(args)
        .current_dir(directory)
        .env("TERM", "dumb")
        .env("NO_COLOR", "1")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    let output = run(command).with_context(|| format!("running `{program}` through {shell}"))?;
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Ok(after_marker(&stdout).to_string());
    }
    bail!("{}", failure(&output, program))
}

/// Runs in a session of its own, away from our terminal. An interactive shell
/// takes the terminal it finds for itself, and several at once can leave it
/// with none of us: the next key then stops us, and the window closes.
fn run(mut command: Command) -> std::io::Result<Output> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    CommandWrap::from(command)
        .wrap(ProcessSession)
        .spawn()?
        .wait_with_output()
}

fn after_marker(stdout: &str) -> &str {
    stdout
        .split_once(OUTPUT_MARKER)
        .map_or(stdout, |(_, output)| output)
}

/// The last lines a program wrote are its error; earlier ones can come from
/// shell startup files or be progress.
fn failure(output: &Output, program: &str) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let last = stderr.lines().map(str::trim).rfind(|line| !line.is_empty());
    match last {
        Some(line) => line.to_string(),
        None => format!("`{program}` exited with {}", output.status),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_file_output_is_dropped() {
        let noisy = format!("welcome!\n{OUTPUT_MARKER}{{\"a\":1}}");
        assert_eq!(after_marker(&noisy), "{\"a\":1}");
        assert_eq!(after_marker("plain"), "plain");
    }

    #[test]
    fn a_program_runs_in_the_directory_and_reports_its_error() {
        let directory = tempfile::tempdir().unwrap();
        let output = login_shell("pwd", directory.path(), &[]).unwrap();
        let expected = directory.path().canonicalize().unwrap();
        assert_eq!(Path::new(output.trim()).canonicalize().unwrap(), expected);
        let error = git(directory.path(), &["status"]).unwrap_err();
        assert!(error.to_string().contains("not a git repository"));
    }
}
