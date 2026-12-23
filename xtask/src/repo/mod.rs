//! gitserious's own tasks and policy, one module per lifecycle stage.

pub mod build;
pub mod cli;
pub mod ops;
pub mod policy;
pub mod release;
pub mod setup;
pub mod tools;
pub mod verify;

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every path the kit must not name: this crate's gitserious half, and any gitserious crate.
    const GITSERIOUS: [&str; 2] = ["crate::repo", "gitserious_"];

    fn sources(folder: &Path) -> std::io::Result<Vec<(String, String)>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                found.extend(sources(&path)?);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push((path.display().to_string(), std::fs::read_to_string(&path)?));
            }
        }
        Ok(found)
    }

    #[test]
    fn the_kit_names_nothing_of_gitserious() -> std::io::Result<()> {
        let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/kit");
        let sources = sources(&kit)?;

        assert!(!sources.is_empty(), "no sources under {}", kit.display());
        for (path, source) in sources {
            for name in GITSERIOUS {
                assert!(!source.contains(name), "{path} names {name}");
            }
        }
        Ok(())
    }
}
