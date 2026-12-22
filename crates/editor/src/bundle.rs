use std::path::Path;

use anyhow::{Context as _, Result};

macro_rules! bundled {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!("../../../nvim/", $path)))),*]
    };
}

/// Neovim's side of the editor, carried in the binary so an installed zaseo
/// needs nothing from the repository.
const FILES: &[(&str, &str)] = bundled![
    "init.lua",
    "colors/zaseo.lua",
    "lua/zaseo/activity.lua",
    "lua/zaseo/bridge.lua",
    "lua/zaseo/commands.lua",
    "lua/zaseo/comments.lua",
    "lua/zaseo/completion.lua",
    "lua/zaseo/definition.lua",
    "lua/zaseo/diff.lua",
    "lua/zaseo/format.lua",
    "lua/zaseo/keymaps.lua",
    "lua/zaseo/lookup.lua",
    "lua/zaseo/lsp.lua",
    "lua/zaseo/options.lua",
    "lua/zaseo/places.lua",
    "lua/zaseo/previews.lua",
    "lua/zaseo/signs.lua",
    "lua/zaseo/syntax.lua",
    "lua/zaseo/tabline.lua",
];

/// Writes the bundled configuration where Neovim can load it.
pub fn install_config(directory: &Path) -> Result<()> {
    for (name, content) in FILES {
        let path = directory.join(name);
        if std::fs::read_to_string(&path).is_ok_and(|current| current == *content) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lua_files(directory: &Path, root: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                lua_files(&path, root, found);
            } else if path.extension().is_some_and(|extension| extension == "lua") {
                let relative = path.strip_prefix(root).unwrap();
                found.push(relative.to_string_lossy().into_owned());
            }
        }
    }

    #[test]
    fn every_lua_file_is_bundled() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../nvim");
        let mut on_disk = Vec::new();
        lua_files(&root, &root, &mut on_disk);
        on_disk.sort();
        let mut bundled: Vec<_> = FILES.iter().map(|(name, _)| name.to_string()).collect();
        bundled.sort();
        assert_eq!(bundled, on_disk);
    }
}
