/// What the panel between the chat and the editor shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    #[default]
    Project,
    Git,
    PullRequest,
    Search,
}

impl Panel {
    pub const ALL: [Self; 4] = [Self::Project, Self::Git, Self::PullRequest, Self::Search];

    pub fn title(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::Git => "Git",
            Self::PullRequest => "PR",
            Self::Search => "Search",
        }
    }
}
