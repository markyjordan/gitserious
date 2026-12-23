//! Fetching release and crates.io download telemetry and formatting the shields.io badge.

use std::ffi::OsStr;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::kit::cmd::{self, Cmd};

/// A curl install also fetches install.sh and the archive's .sha256, and every release
/// carries a source archive, so only a native archive is one install.
static BINARY_ARCHIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^gitserious-\d+\.\d+\.\d+(?:-rc\d+)?-[a-z0-9_]+(?:-[a-z0-9_]+){2,3}\.(?:tar\.gz|zip)$",
    )
    .unwrap_or_else(|error| unreachable!("{error}"))
});

/// shields.io's metric prefixes, for thousands, millions, and billions.
const METRIC_PREFIXES: [&str; 3] = ["k", "M", "G"];

/// `value` as Python's repr shows it, as the badge's refusals always have.
fn repr(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_owned(),
        Some(Value::Bool(true)) => "True".to_owned(),
        Some(Value::Bool(false)) => "False".to_owned(),
        Some(Value::String(text)) => format!("'{text}'"),
        Some(other) => other.to_string(),
    }
}

fn download_count(value: Option<&Value>, whose: &str) -> Result<u64, String> {
    value
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{whose} is not a download count: {}", repr(value)))
}

/// Downloads of native archives across every page `gh api --paginate --slurp` returns.
fn release_downloads(pages: &Value) -> Result<u64, String> {
    let pages = pages
        .as_array()
        .ok_or("releases JSON is not a list of pages")?;
    let mut total = 0;
    for page in pages {
        for release in page.as_array().ok_or("releases page is not a list")? {
            let assets = release
                .get("assets")
                .and_then(Value::as_array)
                .ok_or("release has no assets list")?;
            for asset in assets {
                let name = asset
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("release asset has no name")?;
                let downloads = download_count(asset.get("download_count"), name)?;
                if BINARY_ARCHIVE.is_match(name) {
                    total += downloads;
                }
            }
        }
    }
    Ok(total)
}

/// cargo install fetches every internal crate too, so only the binary crate's count is one
/// install.
fn crate_downloads(document: &Value) -> Result<u64, String> {
    let krate = document
        .get("crate")
        .filter(|krate| krate.get("name").and_then(Value::as_str) == Some("gitserious"))
        .ok_or("crate JSON does not describe the gitserious crate")?;
    download_count(krate.get("downloads"), "gitserious crate downloads")
}

/// `n` as shields.io's `metric()` shows it, so the badge reads like other shields.
pub(super) fn metric(n: u64) -> String {
    let mut power = 1000_u64.pow(3);
    for (index, prefix) in METRIC_PREFIXES.iter().enumerate().rev() {
        if n >= power {
            let tenths = (n * 10 + power / 2) / power;
            if tenths < 100 && !tenths.is_multiple_of(10) {
                return format!("{}.{}{prefix}", tenths / 10, tenths % 10);
            }
            let whole = (n + power / 2) / power;
            return match METRIC_PREFIXES.get(index + 1) {
                Some(next) if whole >= 1000 => format!("1{next}"),
                _ => format!("{whole}{prefix}"),
            };
        }
        power /= 1000;
    }
    n.to_string()
}

/// The shields.io endpoint badge for the `releases` pages and the gitserious `krate`
/// document, and the count it shows.
pub(super) fn badge(releases: &Value, krate: &Value) -> Result<(String, String), String> {
    let message = metric(release_downloads(releases)? + crate_downloads(krate)?);
    let badge = format!(
        "{{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"{message}\",\
         \"labelColor\":\"b13b89\",\"color\":\"ffffff\"}}\n"
    );
    Ok((badge, message))
}

/// What `program args` printed, as JSON.
fn fetched(runner: &dyn Cmd, program: &str, args: &[&str]) -> Result<Value, String> {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    let line = cmd::command_line(program, &args);
    let output = runner
        .run(program, &args)
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if !output.success {
        return Err(format!("`{line}` failed: {}", output.stderr.trim()));
    }
    serde_json::from_str(&output.stdout).map_err(|error| format!("cannot read {line}: {error}"))
}

/// Fetches release and crate counts for `repository` and formats the shields.io badge JSON.
pub(super) fn fetch_badge(runner: &dyn Cmd, repository: &str) -> Result<(String, String), String> {
    let releases = fetched(
        runner,
        "gh",
        &[
            "api",
            "--paginate",
            "--slurp",
            &format!("repos/{repository}/releases?per_page=100"),
        ],
    )?;
    let krate = fetched(
        runner,
        "curl",
        &[
            "-fsS",
            "--proto",
            "=https",
            "--retry",
            "3",
            "--user-agent",
            &format!("gitserious-status (https://github.com/{repository})"),
            "https://crates.io/api/v1/crates/gitserious",
        ],
    )?;
    badge(&releases, &krate)
}
