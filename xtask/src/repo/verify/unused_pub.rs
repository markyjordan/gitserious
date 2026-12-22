//! Unused public item scan (`cargo xtask verify unused-pub`).

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::kit::cmd::{self, Cmd};
use crate::kit::rust::unused_pub;

use crate::repo::policy;

/// The files `git` sees in the working tree: tracked, and untracked but not ignored.
pub(super) fn working_tree(runner: &dyn Cmd) -> Result<Vec<String>, String> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ]
    .map(OsStr::new);
    let listed = runner
        .run("git", &args)
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !listed.success {
        return Err(format!(
            "`{}` failed: {}",
            cmd::command_line("git", &args),
            listed.stderr.trim()
        ));
    }
    Ok(listed
        .stdout
        .split('\0')
        .filter(|path| !path.is_empty() && Path::new(path).is_file())
        .map(str::to_owned)
        .collect())
}

/// The unused public items of the library crates policy names.
pub(super) fn items(
    runner: &dyn Cmd,
    cargo: &str,
    files: &[String],
) -> Result<BTreeSet<unused_pub::Unused>, String> {
    let root = std::env::current_dir()
        .map_err(|error| format!("cannot read the current folder: {error}"))?;
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target/unused-pub"), PathBuf::from);
    unused_pub::scan(
        runner,
        cargo,
        &root,
        files,
        &policy::UNUSED_PUB_CRATES,
        &target_dir,
    )
}

/// Lists each public item of the scanned library crates that no workspace target uses.
pub(super) fn run(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let files = working_tree(runner)?;
    Ok(items(runner, cargo, &files)?
        .iter()
        .map(|(path, item)| format!("{path}\t{item}"))
        .collect::<Vec<_>>()
        .join("\n"))
}
