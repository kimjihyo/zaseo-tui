use std::path::Path;

use anyhow::{Context as _, Result};
use serde::Deserialize;

/// What `~/.config/zaseo/config.toml` can set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Config {
    pub paseo: PaseoConfig,
    pub editor: EditorConfig,
    pub terminal: TerminalConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct PaseoConfig {
    /// `host:port` of the daemon.
    pub address: String,
    /// The `paseo` program, for starting the daemon.
    pub command: Option<String>,
    /// Whether to start the daemon if it isn't running.
    pub starts_daemon: bool,
}

impl Default for PaseoConfig {
    fn default() -> Self {
        Self {
            address: "127.0.0.1:6767".to_string(),
            command: None,
            starts_daemon: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct EditorConfig {
    pub command: String,
    pub has_language_servers: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            command: "nvim".to_string(),
            has_language_servers: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct TerminalConfig {
    /// `$SHELL` if this isn't set.
    pub shell: Option<String>,
}

impl Config {
    pub(super) fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("reading {}", path.display()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_keeps_its_default_and_typos_are_reported() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        assert_eq!(Config::load(&path).unwrap(), Config::default());

        std::fs::write(&path, "[paseo]\naddress = \"localhost:1\"\n").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.paseo.address, "localhost:1");
        assert!(config.paseo.starts_daemon);

        std::fs::write(&path, "[editor]\ncomand = \"vim\"\n").unwrap();
        let error = format!("{:#}", Config::load(&path).unwrap_err());
        assert!(error.contains("config.toml"), "{error}");
        assert!(error.contains("comand"), "{error}");
    }
}
