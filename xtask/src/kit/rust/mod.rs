//! Static checks of a Cargo workspace's Rust sources.

pub mod compiled_sources;
pub mod constant;
pub mod crate_layers;
pub mod dead_code;
pub mod publishable;
pub mod unused_pub;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use cargo_metadata::{DependencyKind, MetadataCommand};

use super::cmd::Cmd;

/// The workspace members, as `cargo metadata` describes them.
pub struct Workspace {
    pub root: PathBuf,
    pub packages: Vec<Package>,
}

pub struct Package {
    pub name: String,
    pub version: String,
    /// The folder holding the package's `Cargo.toml`.
    pub dir: PathBuf,
    pub features: BTreeSet<String>,
    /// Each target's root source file.
    pub targets: Vec<PathBuf>,
    pub dependencies: Vec<Dependency>,
}

pub struct Dependency {
    pub name: String,
    /// `normal`, `dev`, or `build`.
    pub kind: &'static str,
}

/// Reads the workspace members with `cargo metadata`, which also fails when `Cargo.lock` is
/// out of date.
pub fn workspace(runner: &dyn Cmd, cargo: &str) -> Result<Workspace, String> {
    let args = ["metadata", "--locked", "--no-deps", "--format-version", "1"].map(OsStr::new);
    let output = runner
        .read(cargo, &args)
        .map_err(|error| format!("cannot run {cargo}: {error}"))?;
    if !output.success {
        return Err(format!(
            "`{}` failed",
            super::cmd::command_line(cargo, &args)
        ));
    }
    let metadata = MetadataCommand::parse(&output.stdout)
        .map_err(|error| format!("cannot read cargo metadata: {error}"))?;
    let packages = metadata
        .workspace_packages()
        .into_iter()
        .map(|package| Package {
            name: package.name.to_string(),
            version: package.version.to_string(),
            dir: package
                .manifest_path
                .parent()
                .map_or_else(PathBuf::new, |dir| dir.as_std_path().to_path_buf()),
            features: package.features.keys().cloned().collect(),
            targets: package
                .targets
                .iter()
                .map(|target| target.src_path.as_std_path().to_path_buf())
                .collect(),
            dependencies: package
                .dependencies
                .iter()
                .map(|dependency| Dependency {
                    name: dependency.name.clone(),
                    kind: match dependency.kind {
                        DependencyKind::Development => "dev",
                        DependencyKind::Build => "build",
                        _ => "normal",
                    },
                })
                .collect(),
        })
        .collect();
    Ok(Workspace {
        root: metadata.workspace_root.into_std_path_buf(),
        packages,
    })
}

/// `path` with every `.` and `..` resolved by name, without reading the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut kept = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                kept.pop();
            }
            other => kept.push(other),
        }
    }
    kept
}

/// `path` relative to `root`, with `/` between components and `..` where it leaves `root`.
fn relative(path: &Path, root: &Path) -> String {
    let path: Vec<_> = path.components().collect();
    let root: Vec<_> = root.components().collect();
    let shared = path.iter().zip(&root).take_while(|(a, b)| a == b).count();
    std::iter::repeat_n("..".to_owned(), root.len() - shared)
        .chain(
            path[shared..]
                .iter()
                .map(|part| part.as_os_str().to_string_lossy().into_owned()),
        )
        .collect::<Vec<_>>()
        .join("/")
}

/// Every `.rs` file under `folder`, sorted, skipping any `target` folder.
fn rust_files(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name() != Some(OsStr::new("target")) {
                found.extend(rust_files(&path)?);
            }
        } else if path.extension() == Some(OsStr::new("rs")) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_normalize_by_name() {
        assert_eq!(
            normalize(Path::new("/r/crates/a/src/../tests/./unit/mod.rs")),
            PathBuf::from("/r/crates/a/tests/unit/mod.rs")
        );
    }

    #[test]
    fn relative_paths_climb_out_of_the_root_with_dot_dot() {
        assert_eq!(
            relative(Path::new("/r/crates/a/x.rs"), Path::new("/r")),
            "crates/a/x.rs"
        );
        assert_eq!(
            relative(Path::new("/elsewhere/x.rs"), Path::new("/r")),
            "../elsewhere/x.rs"
        );
    }
}
