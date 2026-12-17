//! Files a task makes from the repository and commits, so a check can say when they are stale.

use std::io;
use std::path::{Path, PathBuf};

/// A file's path and the bytes it should hold.
pub struct Generated {
    pub path: PathBuf,
    pub content: Vec<u8>,
}

/// Writes each file, creating its folder.
pub fn write(files: &[Generated]) -> io::Result<()> {
    for file in files {
        if let Some(folder) = file.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&file.path, &file.content)?;
    }
    Ok(())
}

/// The files missing on disk or holding other bytes. A checkout that turns line endings into
/// CRLF, as Git on Windows can, does not make a file stale.
pub fn stale(files: &[Generated]) -> Vec<&Path> {
    files
        .iter()
        .filter(|file| {
            std::fs::read(&file.path).map_or(true, |bytes| without_crlf(&bytes) != file.content)
        })
        .map(|file| file.path.as_path())
        .collect()
}

fn without_crlf(bytes: &[u8]) -> Vec<u8> {
    let mut kept = Vec::with_capacity(bytes.len());
    for (index, byte) in bytes.iter().enumerate() {
        if !(*byte == b'\r' && bytes.get(index + 1) == Some(&b'\n')) {
            kept.push(*byte);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_missing_or_changed_files_are_stale() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = |name: &str, content: &str| Generated {
            path: folder.path().join(name),
            content: content.as_bytes().to_vec(),
        };
        write(&[file("same", "a"), file("changed", "b")])?;

        let wanted = [
            file("same", "a"),
            file("changed", "c"),
            file("missing", "d"),
        ];
        assert_eq!(
            stale(&wanted),
            [folder.path().join("changed"), folder.path().join("missing")]
        );
        Ok(())
    }

    #[test]
    fn a_crlf_checkout_of_the_same_lines_is_not_stale() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("asset.svg");
        std::fs::write(&path, "<svg>\r\n</svg>\r\n")?;

        let same = Generated {
            path: path.clone(),
            content: b"<svg>\n</svg>\n".to_vec(),
        };
        let other = Generated {
            path,
            content: b"<svg>\n</svg>\nmore\n".to_vec(),
        };
        assert_eq!(stale(&[same]), Vec::<&Path>::new());
        assert_eq!(stale(&[other]).len(), 1);
        Ok(())
    }
}
