//! Man pages on disk, wherever a project's roff comes from.

use std::io;
use std::path::{Path, PathBuf};

/// A man page as roff, ready to write.
pub struct RenderedPage {
    pub name: String,
    pub section: u8,
    pub roff: Vec<u8>,
}

/// Writes each page to `out/man{section}/{name}.{section}`, creating the folders, and returns
/// the paths it wrote. It touches nothing else in `out`.
pub fn write(out: &Path, pages: &[RenderedPage]) -> io::Result<Vec<PathBuf>> {
    pages
        .iter()
        .map(|page| {
            let folder = out.join(format!("man{}", page.section));
            std::fs::create_dir_all(&folder)?;
            let path = folder.join(format!("{}.{}", page.name, page.section));
            std::fs::write(&path, &page.roff)?;
            Ok(path)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str, section: u8) -> RenderedPage {
        RenderedPage {
            name: name.to_owned(),
            section,
            roff: format!(".TH {name} {section}\n").into_bytes(),
        }
    }

    #[test]
    fn each_page_goes_in_its_sections_folder_named_after_it() -> io::Result<()> {
        let out = tempfile::tempdir()?;
        let kept = out.path().join("man1/kept.1");
        std::fs::create_dir_all(out.path().join("man1"))?;
        std::fs::write(&kept, "kept")?;

        let written = write(out.path(), &[page("tool", 1), page("tool-format", 5)])?;

        assert_eq!(
            written,
            [
                out.path().join("man1/tool.1"),
                out.path().join("man5/tool-format.5")
            ]
        );
        assert_eq!(std::fs::read_to_string(&written[0])?, ".TH tool 1\n");
        assert_eq!(std::fs::read_to_string(&written[1])?, ".TH tool-format 5\n");
        assert_eq!(std::fs::read_to_string(kept)?, "kept");
        Ok(())
    }
}
