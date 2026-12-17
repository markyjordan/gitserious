//! The README's brand assets, drawn from the TUI Home wordmark.

use std::path::Path;

use crate::kit::generated::Generated;
use crate::kit::rust::constant;
use crate::kit::wordmark::{self, Style};

/// The file that declares `WORDMARK`.
pub const SOURCE: &str = "crates/gitserious-tui/src/pages/home/mod.rs";

const DARK: &str = "#161b22";
const LIGHT: &str = "#F0F6FC";
/// Device pixels per pixel, so every cell edge lands on a whole device pixel.
const SCALE: usize = 8;

/// `wordmark-light.svg` and `wordmark-dark.svg` are for GitHub's light and dark themes.
const ASSETS: [(&str, Style); 3] = [
    (
        "wordmark-light.svg",
        Style {
            text: DARK,
            background: None,
            padding: 0,
        },
    ),
    (
        "wordmark-dark.svg",
        Style {
            text: LIGHT,
            background: None,
            padding: 0,
        },
    ),
    (
        "logo.svg",
        Style {
            text: LIGHT,
            background: Some(DARK),
            padding: 4,
        },
    ),
];

/// Every asset under `root`, rendered from the wordmark in [`SOURCE`].
pub fn assets(root: &Path) -> Result<Vec<Generated>, String> {
    let source = std::fs::read_to_string(root.join(SOURCE))
        .map_err(|error| format!("cannot read {SOURCE}: {error}"))?;
    let rows = constant::string_array(&source, "WORDMARK")
        .map_err(|error| format!("{SOURCE}: {error}"))?;
    let grid = wordmark::pixels(&rows).map_err(|error| format!("{SOURCE}: {error}"))?;
    Ok(ASSETS
        .iter()
        .map(|(name, style)| Generated {
            path: root.join("assets").join("brand").join(name),
            content: wordmark::svg(&grid, style, "gitserious", SCALE).into_bytes(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::cargo::workspace_root;
    use crate::kit::generated;

    #[test]
    fn the_committed_assets_match_the_wordmark() -> Result<(), String> {
        let assets = assets(&workspace_root())?;

        assert_eq!(assets.len(), 3);
        assert_eq!(generated::stale(&assets), Vec::<&Path>::new());
        Ok(())
    }
}
