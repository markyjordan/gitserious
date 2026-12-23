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

    /// The six lifecycle stage directories under `src/repo/`.
    const STAGES: [&str; 6] = ["setup", "verify", "build", "release", "ops", "tools"];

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

    #[test]
    fn lifecycle_stages_do_not_import_sideways() -> std::io::Result<()> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/repo");
        for stage in STAGES {
            let stage_dir = repo.join(stage);
            let files = sources(&stage_dir)?;
            assert!(
                !files.is_empty(),
                "no sources under {}",
                stage_dir.display()
            );
            for (path, source) in files {
                let normalized = path.replace('\\', "/");
                let is_mod = normalized.ends_with(&format!("src/repo/{stage}/mod.rs"));
                for other in STAGES {
                    if other == stage {
                        continue;
                    }
                    // verify/drift.rs compares committed generated artifacts against build/*.
                    if normalized.ends_with("src/repo/verify/drift.rs") && other == "build" {
                        continue;
                    }
                    let crate_import = format!("crate::repo::{other}");
                    assert!(
                        !source.contains(&crate_import),
                        "{path} imports sideways from stage {other} ({crate_import})"
                    );
                    if is_mod {
                        let super_import = format!("super::{other}");
                        assert!(
                            !source.contains(&super_import),
                            "{path} imports sideways from stage {other} ({super_import})"
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
