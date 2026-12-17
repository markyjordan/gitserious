//! Which workspace crates may depend on which, and on what.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{Package, normalize, relative, rust_files};

/// The architecture's dependency rules.
pub struct Layers {
    /// Each crate and the workspace crates it may depend on, in any kind or target.
    pub permitted: &'static [(&'static str, &'static [&'static str])],
    /// Terminal and command-line crates.
    pub presentation: &'static [&'static str],
    /// The crates that may depend on no presentation crate.
    pub presentation_free: &'static [&'static str],
}

/// A string-literal `#[path]`, `include!`, `include_str!`, or `include_bytes!`.
pub(super) static INCLUSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"#\[path\s*=\s*"([^"]+)"\]|\binclude(?:_str|_bytes)?!\(\s*"([^"]+)"\s*\)"#)
        .unwrap_or_else(|error| unreachable!("{error}"))
});

/// Every breach of `layers`: a dependency it forbids, and a source file that compiles a file
/// outside its own crate, an edge Cargo cannot see.
pub fn check(packages: &[Package], layers: &Layers, root: &Path) -> std::io::Result<Vec<String>> {
    let mut errors = dependency_errors(packages, layers);
    errors.extend(inclusion_errors(packages, root)?);
    Ok(errors)
}

fn dependency_errors(packages: &[Package], layers: &Layers) -> Vec<String> {
    let mut errors = Vec::new();
    for package in packages {
        let name = &package.name;
        let Some((_, permitted)) = layers.permitted.iter().find(|(crate_, _)| crate_ == name)
        else {
            errors.push(format!(
                "{name} is a workspace crate with no entry in PERMITTED; add the edges the \
                 architecture allows it"
            ));
            continue;
        };
        for dependency in &package.dependencies {
            let (target, kind) = (&dependency.name, dependency.kind);
            let in_workspace = packages.iter().any(|package| &package.name == target);
            if in_workspace && !permitted.contains(&target.as_str()) {
                errors.push(format!(
                    "{name} depends on {target} ({kind}), an edge the architecture forbids; \
                     remove it or justify it in PERMITTED"
                ));
            }
            if layers.presentation_free.contains(&name.as_str())
                && layers.presentation.contains(&target.as_str())
            {
                errors.push(format!(
                    "{name} depends on {target} ({kind}), but {name} owns no presentation; move \
                     the code to an adapter"
                ));
            }
        }
    }
    errors
}

fn inclusion_errors(packages: &[Package], root: &Path) -> std::io::Result<Vec<String>> {
    let mut errors = Vec::new();
    for package in packages {
        for source in rust_files(&package.dir)? {
            let text = std::fs::read_to_string(&source)?;
            for found in INCLUSION.captures_iter(&text) {
                let (Some(whole), Some(named)) = (found.get(0), found.get(1).or(found.get(2)))
                else {
                    continue;
                };
                let included = normalize(&source.parent().unwrap_or(root).join(named.as_str()));
                if !included.starts_with(&package.dir) || included == package.dir {
                    let line = text[..whole.start()].matches('\n').count() + 1;
                    errors.push(format!(
                        "{}:{line} compiles {}, outside {}; depend on the owning crate instead",
                        relative(&source, root),
                        relative(&included, root),
                        package.name
                    ));
                }
            }
        }
    }
    Ok(errors)
}

#[cfg(test)]
mod tests {
    use super::super::Dependency;
    use super::*;

    const LAYERS: Layers = Layers {
        permitted: &[("app", &["core"]), ("core", &[]), ("tui", &["app", "core"])],
        presentation: &["ratatui"],
        presentation_free: &["app", "core"],
    };

    fn package(root: &Path, name: &str, dependencies: &[(&str, &'static str)]) -> Package {
        Package {
            name: name.to_owned(),
            version: "0.1.0".to_owned(),
            dir: root.join("crates").join(name),
            features: std::collections::BTreeSet::new(),
            targets: Vec::new(),
            dependencies: dependencies
                .iter()
                .map(|(name, kind)| Dependency {
                    name: (*name).to_owned(),
                    kind,
                })
                .collect(),
        }
    }

    /// A workspace whose crates each have an empty `src/lib.rs`.
    fn workspace(packages: &[Package]) -> std::io::Result<()> {
        for package in packages {
            std::fs::create_dir_all(package.dir.join("src"))?;
            std::fs::write(package.dir.join("src/lib.rs"), "")?;
        }
        Ok(())
    }

    #[test]
    fn permitted_edges_pass() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let packages = [
            package(root.path(), "core", &[]),
            package(root.path(), "app", &[("core", "normal")]),
            package(
                root.path(),
                "tui",
                &[("app", "normal"), ("ratatui", "normal")],
            ),
        ];
        workspace(&packages)?;

        assert_eq!(
            check(&packages, &LAYERS, root.path())?,
            Vec::<String>::new()
        );
        Ok(())
    }

    #[test]
    fn forbidden_edges_and_presentation_in_the_core_fail() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let packages = [
            package(
                root.path(),
                "core",
                &[("app", "dev"), ("ratatui", "normal")],
            ),
            package(root.path(), "app", &[]),
            package(root.path(), "cli", &[]),
        ];
        workspace(&packages)?;

        assert_eq!(
            check(&packages, &LAYERS, root.path())?,
            [
                "core depends on app (dev), an edge the architecture forbids; remove it or \
                 justify it in PERMITTED",
                "core depends on ratatui (normal), but core owns no presentation; move the code \
                 to an adapter",
                "cli is a workspace crate with no entry in PERMITTED; add the edges the \
                 architecture allows it",
            ]
        );
        Ok(())
    }

    #[test]
    fn compiling_a_file_of_another_crate_fails_with_its_line() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        let packages = [
            package(root.path(), "core", &[]),
            package(root.path(), "app", &[]),
        ];
        workspace(&packages)?;
        std::fs::write(
            root.path().join("crates/core/src/lib.rs"),
            "#[cfg(test)]\n#[path = \"../../app/src/fixture.rs\"]\nmod fixture;\n\
             const OWN: &str = include_str!(\"own.txt\");\n",
        )?;
        std::fs::create_dir_all(root.path().join("crates/core/target"))?;
        std::fs::write(
            root.path().join("crates/core/target/built.rs"),
            "include!(\"../../../../elsewhere.rs\");",
        )?;

        assert_eq!(
            check(&packages, &LAYERS, root.path())?,
            [
                "crates/core/src/lib.rs:2 compiles crates/app/src/fixture.rs, outside core; depend \
              on the owning crate instead"
            ]
        );
        Ok(())
    }
}
