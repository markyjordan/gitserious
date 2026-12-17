//! `cargo xtask build`: files made from the repository.

pub mod man;

use std::ffi::OsStr;
use std::path::Path;

use crate::kit::cargo::Cargo;
use crate::kit::cmd::{Cmd, Exit};

use super::policy;

/// Builds every workspace member with the pinned toolchain.
pub fn bin(runner: &dyn Cmd, root: &Path, cargo_override: Option<&OsStr>) -> Result<Exit, String> {
    let toolchain = policy::toolchain(runner, root, cargo_override)?;
    Cargo::new(runner, &toolchain.cargo, root)
        .build_workspace()
        .map_err(|error| format!("cannot run {}: {error}", toolchain.cargo))
}

/// Runs the gitserious binary with `args` on this terminal, built with the pinned toolchain.
pub fn run(
    runner: &dyn Cmd,
    root: &Path,
    cargo_override: Option<&OsStr>,
    args: &[&OsStr],
) -> Result<Exit, String> {
    let toolchain = policy::toolchain(runner, root, cargo_override)?;
    Cargo::new(runner, &toolchain.cargo, root)
        .run_bin("gitserious", "gitserious", args)
        .map_err(|error| format!("cannot run {}: {error}", toolchain.cargo))
}

#[cfg(test)]
mod tests {
    use std::env::consts::EXE_SUFFIX;

    use crate::kit::cmd::{Fake, Output};
    use crate::kit::toolchain::PROGRAMS;

    use super::*;

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    /// A checkout pinning 9.8.7, and a fake rustup and Cargo that have it installed.
    fn pinned() -> std::io::Result<(tempfile::TempDir, Fake, String)> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"9.8.7\"\n",
        )?;
        let bin = root.path().join("toolchain");
        std::fs::create_dir(&bin)?;
        for program in PROGRAMS {
            std::fs::write(bin.join(format!("{program}{EXE_SUFFIX}")), "")?;
        }
        let cargo = bin.join(format!("cargo{EXE_SUFFIX}")).display().to_string();
        let rustc = bin.join(format!("rustc{EXE_SUFFIX}")).display().to_string();
        let runner = Fake::new(vec![
            ("rustup", says(&rustc)),
            (&cargo, says("cargo 9.8.7 (0123abc 2026-01-01)\n")),
        ]);
        Ok((root, runner, cargo))
    }

    #[test]
    fn bin_builds_the_workspace_with_the_pinned_cargo() -> std::io::Result<()> {
        let (root, runner, cargo) = pinned()?;

        assert_eq!(bin(&runner, root.path(), None), Ok(Exit { code: Some(0) }));
        assert_eq!(
            runner.calls().last(),
            Some(&format!(
                "{cargo} build --workspace --locked --manifest-path {}",
                root.path().join("Cargo.toml").display()
            ))
        );
        Ok(())
    }

    #[test]
    fn run_passes_every_argument_to_gitserious() -> std::io::Result<()> {
        let (root, runner, cargo) = pinned()?;

        let args = ["--version", "--", "-x"].map(OsStr::new);
        assert_eq!(
            run(&runner, root.path(), None, &args),
            Ok(Exit { code: Some(0) })
        );
        assert_eq!(
            runner.calls().last(),
            Some(&format!(
                "{cargo} run --package gitserious --bin gitserious --locked --manifest-path {} \
                 -- --version -- -x",
                root.path().join("Cargo.toml").display()
            ))
        );
        Ok(())
    }

    #[test]
    fn nothing_builds_without_the_pinned_toolchain() -> std::io::Result<()> {
        let (root, _, _) = pinned()?;
        let runner = Fake::new(Vec::new());

        assert_eq!(
            bin(&runner, root.path(), None),
            Err("install rustup and add it to PATH".to_owned())
        );
        assert_eq!(runner.calls(), vec!["rustup which --toolchain 9.8.7 rustc"]);
        Ok(())
    }
}
