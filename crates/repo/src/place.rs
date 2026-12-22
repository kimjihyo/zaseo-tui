use std::path::Path;

use anyhow::Result;

use crate::process::git;

/// Where a directory is in its repository. Git lists files from the top of
/// the repository, but everything else here starts at the directory.
#[derive(Debug, Clone, Default)]
pub(crate) struct Place {
    /// Like `packages/web/`, or empty at the top.
    prefix: String,
}

impl Place {
    pub(crate) fn of(directory: &Path) -> Result<Self> {
        let prefix = git(directory, &["rev-parse", "--show-prefix"])?;
        Ok(Self {
            prefix: prefix.trim_end_matches('\n').to_string(),
        })
    }

    /// Turns git's path into one from the directory, like `../other/file`.
    pub(crate) fn localize(&self, path: &str) -> String {
        let mut shared = 0;
        for (index, _) in self.prefix.match_indices('/') {
            let end = index + 1;
            if path.get(..end) != self.prefix.get(..end) {
                break;
            }
            shared = end;
        }
        let ups = self.prefix.get(shared..).unwrap_or_default();
        let rest = path.get(shared..).unwrap_or(path);
        format!("{}{rest}", "../".repeat(ups.matches('/').count()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_start_at_the_directory() {
        let place = |prefix: &str| Place {
            prefix: prefix.into(),
        };
        assert_eq!(place("").localize("a/b.rs"), "a/b.rs");
        assert_eq!(place("web/").localize("web/src/a.ts"), "src/a.ts");
        assert_eq!(place("web/").localize("website/a.ts"), "../website/a.ts");
        assert_eq!(place("apps/web/").localize("apps/api/a.ts"), "../api/a.ts");
        assert_eq!(place("한글/웹/").localize("README.md"), "../../README.md");
    }
}
