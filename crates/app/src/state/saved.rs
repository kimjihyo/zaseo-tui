use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::chats::ChatSettings;
use super::layout::Widths;
use super::panel::Panel;
use super::panes::Pane;

/// What the next run starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub root: Option<PathBuf>,
    pub panes: Vec<Pane>,
    pub panel: Panel,
    pub widths: Widths,
    pub chat: ChatSettings,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            root: None,
            panes: vec![Pane::Workspaces, Pane::Chat, Pane::Panel, Pane::Editor],
            panel: Panel::default(),
            widths: Widths::default(),
            chat: ChatSettings::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_a_round_trip_and_missing_fields() {
        let saved = Saved {
            root: Some("/tmp/x".into()),
            ..Saved::default()
        };
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&json).unwrap(), saved);
        assert_eq!(
            serde_json::from_str::<Saved>("{}").unwrap(),
            Saved::default()
        );
    }
}
