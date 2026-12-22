//! `zaseo [DIRECTORY]`

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};

const HELP: &str = "\
Workspaces, agent chats, git, pull requests, search, an editor and a terminal
in one window.

Usage: zaseo [DIRECTORY]

Without a directory it opens the last one. Press ctrl-a ? inside for the
shortcuts. ~/.config/zaseo/config.toml holds the settings.

Options:
  -h, --help     Show this help
  -V, --version  Show the version
";

enum Invocation {
    Open(Option<PathBuf>),
    Print(String),
}

fn read_arguments(arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<Invocation> {
    let mut directory = None;
    for argument in arguments {
        match argument.to_str() {
            Some("-h" | "--help") => return Ok(Invocation::Print(HELP.to_string())),
            Some("-V" | "--version") => {
                let version = format!("zaseo {}\n", env!("CARGO_PKG_VERSION"));
                return Ok(Invocation::Print(version));
            }
            Some(option) if option.starts_with('-') => bail!("unknown option {option}"),
            _ if directory.is_some() => bail!("only one directory can be opened"),
            _ => directory = Some(PathBuf::from(argument)),
        }
    }
    let directory = directory.map(|directory| {
        let path = directory
            .canonicalize()
            .with_context(|| format!("opening {}", directory.display()))?;
        anyhow::ensure!(path.is_dir(), "{} isn't a directory", path.display());
        Ok(path)
    });
    Ok(Invocation::Open(directory.transpose()?))
}

fn run() -> Result<()> {
    match read_arguments(std::env::args_os().skip(1))? {
        Invocation::Open(directory) => zaseo::runtime::run(directory),
        Invocation::Print(text) => Ok(std::io::stdout().write_all(text.as_bytes())?),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr(), "zaseo: {error:#}").ok();
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Invocation> {
        read_arguments(arguments.iter().map(Into::into))
    }

    #[test]
    fn a_directory_is_opened_by_its_real_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().to_str().unwrap();
        let Ok(Invocation::Open(Some(opened))) = read(&[path]) else {
            panic!("not opened");
        };
        assert_eq!(opened, directory.path().canonicalize().unwrap());
        assert!(matches!(read(&[]), Ok(Invocation::Open(None))));
    }

    #[test]
    fn mistakes_are_named() {
        let message = |arguments: &[&str]| match read(arguments) {
            Err(error) => error.to_string(),
            Ok(_) => panic!("{arguments:?} was accepted"),
        };
        assert_eq!(message(&["--fast"]), "unknown option --fast");
        assert_eq!(message(&["/nowhere"]), "opening /nowhere");
        assert_eq!(message(&["a", "b"]), "only one directory can be opened");
    }
}
