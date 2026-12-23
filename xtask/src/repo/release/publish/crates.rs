//! Publishing workspace crates to crates.io and verifying indexed crate identity.

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::kit::archive;
use crate::kit::cmd::{self, Cmd};

use super::Steps;

/// How many times, and how long apart, to look for a just-published crate in the index.
const INDEX_TRIES: usize = 30;
const INDEX_WAIT: Duration = Duration::from_secs(10);

/// Crates to publish and their versions, in the order to publish them.
pub type Packages = Vec<(String, String)>;

/// What a stable publication needs besides a candidate's.
pub struct Crates<'a> {
    pub has_registry_token: bool,
    pub has_curl: bool,
    /// The folder Cargo runs in, under whose `target/package` it packages crates.
    pub folder: &'a Path,
}

/// Publishes every crate in `packages` to crates.io in order, verifying indexed identity.
pub(super) fn publish_all(
    runner: &dyn Cmd,
    cargo: &str,
    folder: &Path,
    packages: &Packages,
    steps: &mut Steps<'_>,
) -> Result<(), String> {
    let registry = Registry {
        runner,
        cargo,
        folder,
    };
    for (package, version) in packages {
        if registry.indexed(package, version) {
            (steps.say)(registry.verify_indexed(package, version)?);
            (steps.say)(format!(
                "{package} {version} is already indexed and identical; skipping upload."
            ));
            continue;
        }
        (steps.say)(format!("Dry-running {package} {version}."));
        registry.publish(package, true)?;
        (steps.say)(format!("Publishing {package} {version}."));
        registry.publish(package, false)?;
        registry.wait_for(package, version, steps.wait)?;
        (steps.say)(registry.verify_indexed(package, version)?);
    }
    Ok(())
}

/// crates.io, through the pinned Cargo and curl.
struct Registry<'a> {
    runner: &'a dyn Cmd,
    cargo: &'a str,
    folder: &'a Path,
}

impl Registry<'_> {
    fn indexed(&self, package: &str, version: &str) -> bool {
        let spec = format!("{package}@{version}");
        self.runner
            .run(self.cargo, &["info", spec.as_str()].map(OsStr::new))
            .is_ok_and(|output| output.success)
    }

    fn publish(&self, package: &str, dry_run: bool) -> Result<(), String> {
        let mut args = vec!["publish", "--locked"];
        if dry_run {
            args.push("--dry-run");
        }
        args.extend(["-p", package]);
        cmd::succeed(
            self.runner,
            self.cargo,
            &args.iter().map(OsStr::new).collect::<Vec<_>>(),
        )
    }

    /// Waits for a just-published crate to appear in the index.
    fn wait_for(
        &self,
        package: &str,
        version: &str,
        wait: &mut dyn FnMut(Duration),
    ) -> Result<(), String> {
        for _ in 0..INDEX_TRIES {
            if self.indexed(package, version) {
                return Ok(());
            }
            wait(INDEX_WAIT);
        }
        Err(format!(
            "{package} {version} did not appear in the crates.io index in time."
        ))
    }

    /// Checks the indexed crate is byte for byte the one Cargo packages here.
    fn verify_indexed(&self, package: &str, version: &str) -> Result<String, String> {
        let args = ["package", "--locked", "--no-verify", "-p", package].map(OsStr::new);
        let packaged = self
            .runner
            .read(self.cargo, &args)
            .map_err(|error| format!("cannot run {}: {error}", self.cargo))?;
        if !packaged.success {
            return Err(format!("`{}` failed", cmd::command_line(self.cargo, &args)));
        }
        let crate_file = format!("target/package/{package}-{version}.crate");
        if !self.folder.join(&crate_file).is_file() {
            return Err(format!("Expected packaged crate at {crate_file}."));
        }
        let local = archive::sha256_file(&self.folder.join(&crate_file))
            .map_err(|error| format!("cannot read {crate_file}: {error}"))?;
        let url = format!("https://crates.io/api/v1/crates/{package}/{version}");
        let fetched = self
            .runner
            .read(
                "curl",
                &["-fsSL", "--retry", "5", "--retry-all-errors", url.as_str()].map(OsStr::new),
            )
            .map_err(|error| format!("cannot run curl: {error}"))?;
        if !fetched.success {
            return Err(format!("cannot fetch {url}"));
        }
        let registry = serde_json::from_str::<Value>(&fetched.stdout)
            .ok()
            .and_then(|record| {
                record
                    .pointer("/version/checksum")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        if registry.is_empty() || registry != local {
            let shown = if registry.is_empty() {
                "<missing>"
            } else {
                registry.as_str()
            };
            return Err(format!(
                "Indexed {package} {version} does not match the local package archive.\n\
                 Local checksum: {local}\nRegistry checksum: {shown}"
            ));
        }
        Ok(format!(
            "Verified indexed identity for {package} {version}."
        ))
    }
}
