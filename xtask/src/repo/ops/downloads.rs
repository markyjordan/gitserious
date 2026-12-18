//! The install count the README's downloads badge shows, published on the `status` branch.

use std::ffi::OsStr;
use std::path::Path;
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

const BRANCH: &str = "status";

/// Hands git `GH_TOKEN` when it asks, so the token never enters argv or a credential file.
const TOKEN_HELPER: &str = "credential.helper=!f() { test \"$1\" = get && \
    printf \"username=x-access-token\\npassword=%s\\n\" \"$GH_TOKEN\"; }; f";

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
fn metric(n: u64) -> String {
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
fn badge(releases: &Value, krate: &Value) -> Result<(String, String), String> {
    let message = metric(release_downloads(releases)? + crate_downloads(krate)?);
    let badge = format!(
        "{{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"{message}\",\
         \"labelColor\":\"b13b89\",\"color\":\"ffffff\"}}\n"
    );
    Ok((badge, message))
}

/// Where the count is read from and published to, as the workflow step gives it.
pub struct Status<'a> {
    /// `owner/name`.
    pub repository: &'a str,
    /// `https://github.com`, or another server holding the repository.
    pub server_url: &'a str,
    /// Whether `GH_TOKEN` is set, which gh and the push read themselves.
    pub has_token: bool,
    /// An empty folder to clone the status branch into.
    pub work: &'a Path,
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

/// Runs git in `checkout` alone, failing unless it succeeds. The explicit folders outrank a
/// caller's `GIT_DIR` and `GIT_WORK_TREE`.
fn git(runner: &dyn Cmd, checkout: &Path, args: &[&str]) -> Result<String, String> {
    let git_dir = format!("--git-dir={}", checkout.join(".git").display());
    let work_tree = format!("--work-tree={}", checkout.display());
    let mut all = vec![
        OsStr::new("-C"),
        checkout.as_os_str(),
        OsStr::new(&git_dir),
        OsStr::new(&work_tree),
        OsStr::new("-c"),
        OsStr::new("credential.helper="),
        OsStr::new("-c"),
        OsStr::new(TOKEN_HELPER),
    ];
    all.extend(args.iter().map(OsStr::new));
    let output = runner
        .run("git", &all)
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.success {
        return Err(format!(
            "`git {}` failed: {}",
            args.join(" "),
            output.stderr.trim()
        ));
    }
    Ok(output.stdout)
}

/// Counts gitserious's installs and commits the badge to the `status` branch when the count
/// changed. Says what it did.
pub fn publish(runner: &dyn Cmd, status: &Status<'_>) -> Result<String, String> {
    let Status {
        repository,
        server_url,
        has_token,
        work,
    } = *status;
    if !has_token {
        return Err("GH_TOKEN must hold a token that can push the status branch".to_owned());
    }
    if repository.is_empty() {
        return Err("GITHUB_REPOSITORY must name the OWNER/REPO to count".to_owned());
    }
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
    let (badge, message) = badge(&releases, &krate)?;

    let remote = format!("{server_url}/{repository}.git");
    let checkout = work.join(BRANCH);
    std::fs::create_dir_all(&checkout)
        .map_err(|error| format!("cannot make {}: {error}", checkout.display()))?;
    let git = |args: &[&str]| git(runner, &checkout, args);
    git(&["init", "-q", "-b", BRANCH])?;
    let mut said = Vec::new();
    let branch_ref = format!("refs/heads/{BRANCH}");
    if git(&["ls-remote", "--heads", &remote, &branch_ref])?.is_empty() {
        said.push(format!("Creating the {BRANCH} branch."));
    } else {
        git(&["fetch", "-q", &remote, &branch_ref])?;
        git(&["reset", "-q", "--hard", "FETCH_HEAD"])?;
    }

    let file = checkout.join("downloads.json");
    std::fs::write(&file, badge)
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    git(&["add", "downloads.json"])?;
    if git(&["diff", "--cached", "--name-only"])?.is_empty() {
        return Ok(format!(
            "Downloads unchanged at {message}; nothing to publish."
        ));
    }
    git(&[
        "-c",
        "user.name=github-actions[bot]",
        "-c",
        "user.email=41898282+github-actions[bot]@users.noreply.github.com",
        "commit",
        "-q",
        "-m",
        &format!("Update downloads to {message}"),
    ])?;
    git(&["push", "-q", &remote, &format!("HEAD:{branch_ref}")])?;
    said.push(format!("Published downloads {message} to {BRANCH}."));
    Ok(said.join("\n"))
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;
    use std::process::Command;

    use serde_json::json;

    use super::*;
    use crate::kit::cmd::{Fake, Output, RealGit};

    fn crate_with(downloads: u64) -> Value {
        json!({"crate": {"name": "gitserious", "downloads": downloads}, "versions": []})
    }

    /// One release holding one asset, so each name's effect on the total is isolated.
    fn single_asset(name: &str, downloads: u64) -> Value {
        json!([[{"tag_name": "v0", "assets": [{"name": name, "download_count": downloads}]}]])
    }

    fn message(releases: &Value, krate: &Value) -> Result<String, String> {
        badge(releases, krate).map(|(_, message)| message)
    }

    #[test]
    fn only_native_archives_count_as_installs() {
        for asset in [
            "gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz",
            "gitserious-0.2.0-x86_64-apple-darwin.tar.gz",
            "gitserious-0.2.0-aarch64-apple-darwin.tar.gz",
            "gitserious-0.2.0-x86_64-pc-windows-msvc.zip",
            "gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz",
            "gitserious-0.1.0-rc12-x86_64-pc-windows-msvc.zip",
            "gitserious-10.20.30-aarch64-unknown-linux-musl.tar.gz",
        ] {
            let counted = message(&single_asset(asset, 7), &crate_with(0));
            assert_eq!(counted, Ok("7".to_owned()), "{asset}");
        }
        for asset in [
            "gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256",
            "gitserious-0.2.0-x86_64-pc-windows-msvc.zip.sha256",
            "gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz.sha256",
            "SHA256SUMS",
            "install.sh",
            "release-manifest.json",
            "release-notes.md",
            "CHANGELOG.md",
            "package-files.txt",
            "gitserious-0.2.0-source.tar.gz",
            "gitserious-0.1.0-rc1-source.tar.gz",
            "gitserious-v0.2.0-tar.gz",
            "gitserious-0.2.0-x86_64-apple-darwin.tar.gz.bak",
            "other-0.2.0-x86_64-apple-darwin.tar.gz",
        ] {
            let counted = message(&single_asset(asset, 7), &crate_with(0));
            assert_eq!(counted, Ok("0".to_owned()), "{asset}");
        }
    }

    #[test]
    fn archives_across_pages_and_releases_add_to_the_crate() {
        let asset = |name: &str, downloads: u64| json!({"name": name, "download_count": downloads});
        let releases = json!([
            [{"tag_name": "v0.2.0", "assets": [
                asset("gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz", 10),
                asset("gitserious-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256", 1000),
                asset("gitserious-0.2.0-x86_64-apple-darwin.tar.gz", 20),
                asset("gitserious-0.2.0-aarch64-apple-darwin.tar.gz", 30),
                asset("gitserious-0.2.0-x86_64-pc-windows-msvc.zip", 40),
                asset("SHA256SUMS", 1000),
                asset("install.sh", 1000),
                asset("gitserious-0.2.0-source.tar.gz", 1000),
            ]}],
            [
                {"tag_name": "v0.1.0-rc1", "assets": [
                    asset("gitserious-0.1.0-rc1-x86_64-unknown-linux-gnu.tar.gz", 1),
                    asset("gitserious-0.1.0-rc1-x86_64-apple-darwin.tar.gz", 2),
                    asset("gitserious-0.1.0-rc1-aarch64-apple-darwin.tar.gz", 3),
                    asset("gitserious-0.1.0-rc1-x86_64-pc-windows-msvc.zip", 4),
                    asset("gitserious-0.1.0-rc1-source.tar.gz", 1000),
                ]},
                {"tag_name": "v0.0.9", "assets": []},
            ],
        ]);

        assert_eq!(message(&releases, &crate_with(200)), Ok("310".to_owned()));
        assert_eq!(message(&json!([]), &crate_with(5)), Ok("5".to_owned()));
        assert_eq!(message(&json!([[]]), &crate_with(5)), Ok("5".to_owned()));
        assert_eq!(
            badge(&json!([[]]), &crate_with(1234)).map(|(badge, _)| badge),
            Ok(
                "{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"1.2k\",\
                \"labelColor\":\"b13b89\",\"color\":\"ffffff\"}\n"
                    .to_owned()
            )
        );
    }

    #[test]
    fn counts_read_as_shields_io_shows_them() {
        for (n, shown) in [
            (0, "0"),
            (999, "999"),
            (1000, "1k"),
            (1049, "1k"),
            (1050, "1.1k"),
            (1234, "1.2k"),
            (9949, "9.9k"),
            (9950, "10k"),
            (12345, "12k"),
            (999_499, "999k"),
            (999_500, "1M"),
            (3_400_000, "3.4M"),
            (1_000_000_000, "1G"),
            (999_500_000_000, "1000G"),
        ] {
            assert_eq!(metric(n), shown, "{n}");
        }
    }

    #[test]
    fn malformed_documents_are_refused_by_name() {
        let releases_cases = [
            (
                json!({"message": "Bad credentials", "status": "401"}),
                "releases JSON is not a list of pages",
            ),
            (
                json!([{"tag_name": "v0", "assets": []}]),
                "releases page is not a list",
            ),
            (json!([["v0"]]), "release has no assets list"),
            (json!([[{"tag_name": "v0"}]]), "release has no assets list"),
            (
                json!([[{"tag_name": "v0", "assets": {}}]]),
                "release has no assets list",
            ),
            (
                json!([[{"tag_name": "v0", "assets": ["x"]}]]),
                "release asset has no name",
            ),
            (
                json!([[{"tag_name": "v0", "assets": [{"download_count": 1}]}]]),
                "release asset has no name",
            ),
        ];
        for (releases, refusal) in releases_cases {
            assert_eq!(
                message(&releases, &crate_with(5)),
                Err(refusal.to_owned()),
                "{releases}"
            );
        }
        for (count, shown) in [
            (None, "None"),
            (Some(json!(null)), "None"),
            (Some(json!("3")), "'3'"),
            (Some(json!(-1)), "-1"),
            (Some(json!(1.5)), "1.5"),
            (Some(json!(true)), "True"),
        ] {
            let mut asset = json!({"name": "install.sh"});
            if let Some(count) = count {
                asset["download_count"] = count;
            }
            assert_eq!(
                message(&json!([[{"assets": [asset]}]]), &crate_with(5)),
                Err(format!("install.sh is not a download count: {shown}"))
            );
        }
        for (krate, refusal) in [
            (
                json!({"errors": [{"detail": "Not Found"}]}),
                "crate JSON does not describe the gitserious crate",
            ),
            (
                json!({"crate": {"name": "gitserious-core", "downloads": 5}}),
                "crate JSON does not describe the gitserious crate",
            ),
            (
                json!([{"crate": {"name": "gitserious", "downloads": 5}}]),
                "crate JSON does not describe the gitserious crate",
            ),
            (
                json!({"crate": {"name": "gitserious"}}),
                "gitserious crate downloads is not a download count: None",
            ),
            (
                json!({"crate": {"name": "gitserious", "downloads": "5"}}),
                "gitserious crate downloads is not a download count: '5'",
            ),
            (
                json!({"crate": {"name": "gitserious", "downloads": -5}}),
                "gitserious crate downloads is not a download count: -5",
            ),
        ] {
            assert_eq!(
                message(&json!([[]]), &krate),
                Err(refusal.to_owned()),
                "{krate}"
            );
        }
    }

    fn says(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    fn fails(stderr: &str) -> Output {
        Output {
            success: false,
            stdout: String::new(),
            stderr: stderr.to_owned(),
        }
    }

    /// Runs git in `folder` as a seed identity, without the caller's repository.
    fn git_in(folder: &Path, args: &[&str]) -> io::Result<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args([
                "-c",
                "user.name=Seed",
                "-c",
                "user.email=seed@example.invalid",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "git {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned())
    }

    /// A server holding `markyjordan/gitserious` with a dev branch, and a fresh work folder.
    struct Server {
        folder: tempfile::TempDir,
    }

    impl Server {
        fn new() -> io::Result<Self> {
            let server = Self {
                folder: tempfile::tempdir()?,
            };
            let seed = server.folder.path().join("seed");
            std::fs::create_dir(&seed)?;
            git_in(&seed, &["init", "-q", "-b", "dev"])?;
            git_in(&seed, &["commit", "-q", "--allow-empty", "-m", "seed"])?;
            git_in(
                server.folder.path(),
                &[
                    "init",
                    "-q",
                    "--bare",
                    &server.remote().display().to_string(),
                ],
            )?;
            git_in(
                &seed,
                &["push", "-q", &server.remote().display().to_string(), "dev"],
            )?;
            Ok(server)
        }

        fn remote(&self) -> PathBuf {
            self.folder.path().join("markyjordan/gitserious.git")
        }

        /// The server as a `file:` URL, with `/` separators on Windows too.
        fn url(&self) -> String {
            let path = self.folder.path().display().to_string().replace('\\', "/");
            format!("file:///{}", path.trim_start_matches('/'))
        }

        fn remote_git(&self, args: &[&str]) -> io::Result<String> {
            git_in(&self.remote(), args)
        }

        /// Publishes with gh and curl answering as given, from a fresh work folder.
        fn publish(
            &self,
            gh: Output,
            curl: Output,
            has_token: bool,
        ) -> io::Result<(RealGit, Result<String, String>)> {
            let work = tempfile::tempdir()?;
            let runner = RealGit(Fake::new(vec![("gh", gh), ("curl", curl)]));
            let published = publish(
                &runner,
                &Status {
                    repository: "markyjordan/gitserious",
                    server_url: &self.url(),
                    has_token,
                    work: work.path(),
                },
            );
            Ok((runner, published))
        }
    }

    fn releases() -> Output {
        says(&single_asset("gitserious-0.2.0-aarch64-apple-darwin.tar.gz", 10).to_string())
    }

    fn krate(downloads: u64) -> Output {
        says(&crate_with(downloads).to_string())
    }

    fn badge_for(count: &str) -> String {
        format!(
            "{{\"schemaVersion\":1,\"label\":\"downloads\",\"message\":\"{count}\",\
             \"labelColor\":\"b13b89\",\"color\":\"ffffff\"}}"
        )
    }

    #[test]
    fn the_count_is_committed_to_the_status_branch_only_when_it_changes() -> io::Result<()> {
        let server = Server::new()?;
        let dev = server.remote_git(&["rev-parse", "dev"])?;

        let (runner, published) = server.publish(releases(), krate(200), true)?;
        assert_eq!(
            published,
            Ok("Creating the status branch.\nPublished downloads 210 to status.".to_owned())
        );
        let outside_git: Vec<String> = runner
            .0
            .calls()
            .into_iter()
            .filter(|call| !call.starts_with("git"))
            .collect();
        assert_eq!(
            outside_git,
            [
                "gh api --paginate --slurp repos/markyjordan/gitserious/releases?per_page=100",
                "curl -fsS --proto =https --retry 3 --user-agent gitserious-status \
                 (https://github.com/markyjordan/gitserious) \
                 https://crates.io/api/v1/crates/gitserious",
            ]
        );
        assert_eq!(
            server.remote_git(&["show", "status:downloads.json"])?,
            badge_for("210")
        );
        assert_eq!(server.remote_git(&["rev-list", "--count", "status"])?, "1");
        assert_eq!(
            server.remote_git(&["ls-tree", "--name-only", "status"])?,
            "downloads.json"
        );
        assert_eq!(
            server.remote_git(&["log", "-1", "--format=%an <%ae>|%cn <%ce>|%s", "status"])?,
            "github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>|\
             github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>|\
             Update downloads to 210"
        );
        let first = server.remote_git(&["rev-parse", "status"])?;

        let (_, published) = server.publish(releases(), krate(200), true)?;
        assert_eq!(
            published,
            Ok("Downloads unchanged at 210; nothing to publish.".to_owned())
        );
        assert_eq!(server.remote_git(&["rev-parse", "status"])?, first);

        let (_, published) = server.publish(releases(), krate(290), true)?;
        assert_eq!(
            published,
            Ok("Published downloads 300 to status.".to_owned())
        );
        assert_eq!(
            server.remote_git(&["show", "status:downloads.json"])?,
            badge_for("300")
        );
        assert_eq!(server.remote_git(&["rev-parse", "status^"])?, first);
        assert_eq!(server.remote_git(&["rev-parse", "dev"])?, dev);
        Ok(())
    }

    #[test]
    fn a_publication_that_cannot_count_leaves_the_server_alone() -> io::Result<()> {
        let server = Server::new()?;
        let refs = server.remote_git(&["for-each-ref"])?;

        let (runner, published) = server.publish(releases(), krate(200), false)?;
        assert_eq!(
            published,
            Err("GH_TOKEN must hold a token that can push the status branch".to_owned())
        );
        assert_eq!(runner.0.calls(), Vec::<String>::new());

        let (_, published) =
            server.publish(fails("HTTP 401: Bad credentials"), krate(200), true)?;
        assert_eq!(
            published,
            Err(
                "`gh api --paginate --slurp repos/markyjordan/gitserious/releases?per_page=100` \
                 failed: HTTP 401: Bad credentials"
                    .to_owned()
            )
        );
        let (_, published) = server.publish(releases(), fails("curl: (22) 404"), true)?;
        assert!(
            published
                .as_ref()
                .is_err_and(|error| error.ends_with("failed: curl: (22) 404")),
            "{published:?}"
        );
        let (_, published) =
            server.publish(says(r#"{"message":"Bad credentials"}"#), krate(200), true)?;
        assert_eq!(
            published,
            Err("releases JSON is not a list of pages".to_owned())
        );
        let (_, published) = server.publish(releases(), says(r#"{"errors":[]}"#), true)?;
        assert_eq!(
            published,
            Err("crate JSON does not describe the gitserious crate".to_owned())
        );
        assert_eq!(server.remote_git(&["for-each-ref"])?, refs);
        Ok(())
    }

    #[test]
    fn a_publication_without_a_repository_asks_for_one() -> io::Result<()> {
        let work = tempfile::tempdir()?;
        let runner = Fake::new(Vec::new());
        assert_eq!(
            publish(
                &runner,
                &Status {
                    repository: "",
                    server_url: "https://github.com",
                    has_token: true,
                    work: work.path(),
                },
            ),
            Err("GITHUB_REPOSITORY must name the OWNER/REPO to count".to_owned())
        );
        assert_eq!(runner.calls(), Vec::<String>::new());
        Ok(())
    }
}
