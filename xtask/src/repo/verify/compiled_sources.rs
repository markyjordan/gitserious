//! Compiled-sources check (`cargo xtask verify compiled-sources`).

use std::ffi::OsStr;

use crate::kit::cmd::{self, Cmd};
use crate::kit::rust::{self, compiled_sources};

use crate::repo::policy;

/// Checks that some build compiles every tracked Rust file under `crates/` and `xtask/`.
pub(super) fn run(runner: &dyn Cmd, cargo: &str) -> Result<String, String> {
    let workspace = rust::workspace(runner, cargo)?;
    let mut args = vec![OsStr::new("ls-files"), OsStr::new("--")];
    args.extend(policy::SOURCES.map(OsStr::new));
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
    let tracked: Vec<String> = listed.stdout.lines().map(str::to_owned).collect();
    let offenders = compiled_sources::offenders(&workspace.packages, &workspace.root, &tracked)
        .map_err(|error| format!("cannot read the sources: {error}"))?;
    if offenders.is_empty() {
        return Ok("Every Rust source under crates/ and xtask/ is compiled.".to_owned());
    }
    Err(offenders
        .iter()
        .map(|(path, reason)| {
            format!("{path} is left out of the build ({reason}); compile it or delete it")
        })
        .collect::<Vec<_>>()
        .join("\nerror: "))
}
