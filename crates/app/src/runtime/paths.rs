use std::path::PathBuf;

use anyhow::{Context as _, Result};

use crate::state::saved::Saved;

/// Where zaseo keeps its files, following the XDG directories.
#[derive(Debug, Clone)]
pub(super) struct Paths {
    config: PathBuf,
    data: PathBuf,
    state: PathBuf,
    pub paseo_home: PathBuf,
}

impl Paths {
    pub(super) fn from_environment() -> Result<Self> {
        let home = std::env::home_dir().context("finding the home directory")?;
        let directory = |variable: &str, fallback: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        Ok(Self {
            config: directory("XDG_CONFIG_HOME", ".config").join("zaseo"),
            data: directory("XDG_DATA_HOME", ".local/share").join("zaseo"),
            state: directory("XDG_STATE_HOME", ".local/state").join("zaseo"),
            paseo_home: directory("PASEO_HOME", ".paseo"),
        })
    }

    pub(super) fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    /// Where the bundled Neovim configuration is written.
    pub(super) fn editor_config(&self) -> PathBuf {
        self.data.join("editor")
    }

    /// Language servers and parsers that `script/setup` installed.
    pub(super) fn tools(&self) -> PathBuf {
        self.data.clone()
    }

    fn state_file(&self) -> PathBuf {
        self.state.join("state.json")
    }

    /// The last run's state, or a fresh one if it can't be read.
    pub(super) fn read_state(&self) -> Saved {
        std::fs::read(self.state_file())
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default()
    }

    /// Losing this only loses the layout, so failures are not worth a stop.
    pub(super) fn write_state(&self, saved: &Saved) {
        let Ok(json) = serde_json::to_vec_pretty(saved) else {
            return;
        };
        let path = self.state_file();
        let partial = path.with_extension(format!("{}.partial", std::process::id()));
        std::fs::create_dir_all(&self.state)
            .and_then(|()| std::fs::write(&partial, json))
            .and_then(|()| std::fs::rename(&partial, &path))
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_comes_back_and_a_broken_file_starts_afresh() {
        let directory = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: directory.path().join("config"),
            data: directory.path().join("data"),
            state: directory.path().join("state"),
            paseo_home: directory.path().join("paseo"),
        };
        assert_eq!(paths.read_state(), Saved::default());
        let saved = Saved {
            root: Some("/somewhere".into()),
            ..Saved::default()
        };
        paths.write_state(&saved);
        assert_eq!(paths.read_state(), saved);
        std::fs::write(paths.state_file(), "{").unwrap();
        assert_eq!(paths.read_state(), Saved::default());
    }
}
