//! The repository's tree, drawn as eza draws it, without the folders nobody reads.

use std::path::{Path, PathBuf};

/// Folders shown but never opened when hidden files are, and ignored otherwise.
const COLLAPSED: [&str; 3] = [".git", ".gradle", ".idea"];

/// Build output and dependencies, ignored unless asked for.
const GENERATED: [&str; 7] = [
    "node_modules",
    "target",
    "build",
    "dist",
    "coverage",
    "out",
    "debug",
];

/// Which entries a tree shows.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct Rules {
    /// Whether names starting with `.` show.
    pub hidden: bool,
    /// Globs on names; a match is left out with everything under it.
    pub ignore: Vec<String>,
    /// Folder names shown without what they hold.
    pub collapse: Vec<String>,
}

impl Rules {
    /// The rules for `-a` (`hidden`) and `--no-ignore`, or `custom`'s `|`-separated globs in
    /// place of the default ignores.
    pub fn new(hidden: bool, no_ignore: bool, custom: Option<&str>) -> Self {
        let globs = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        let (ignore, collapse) = match custom {
            _ if no_ignore => (Vec::new(), Vec::new()),
            Some(custom) => (
                custom
                    .split('|')
                    .filter(|glob| !glob.is_empty())
                    .map(str::to_owned)
                    .collect(),
                Vec::new(),
            ),
            None if hidden => (globs(&GENERATED), globs(&COLLAPSED)),
            None => (
                globs(&[&COLLAPSED[..], &GENERATED[..]].concat()),
                Vec::new(),
            ),
        };
        Self {
            hidden,
            ignore,
            collapse,
        }
    }

    fn shows(&self, name: &str) -> bool {
        (self.hidden || !name.starts_with('.'))
            && !self
                .ignore
                .iter()
                .any(|glob| matches(glob.as_bytes(), name.as_bytes()))
    }
}

/// Whether `name` matches `glob`, where `*` stands for any run of characters and `?` for
/// one.
fn matches(glob: &[u8], name: &[u8]) -> bool {
    match (glob.split_first(), name.split_first()) {
        (None, _) => name.is_empty(),
        (Some((b'*', rest)), _) => {
            matches(rest, name)
                || name
                    .split_first()
                    .is_some_and(|(_, tail)| matches(glob, tail))
        }
        (Some((&wanted, rest)), Some((&found, tail))) if wanted == b'?' || wanted == found => {
            matches(rest, tail)
        }
        _ => false,
    }
}

/// eza's order, as a key: case-insensitive, with runs of digits compared as numbers.
fn natural(name: &str) -> String {
    let mut key = String::new();
    let mut digits = String::new();
    for character in name.to_lowercase().chars().chain(std::iter::once('\0')) {
        if character.is_ascii_digit() {
            digits.push(character);
            continue;
        }
        if !digits.is_empty() {
            key.extend(std::iter::repeat_n(
                '0',
                20usize.saturating_sub(digits.len()),
            ));
            key.push_str(&digits);
            digits.clear();
        }
        key.push(character);
    }
    key
}

/// Every folder under `root`, as find lists them, not following links.
fn folders(root: &Path, under: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root.join(under)) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let path = under.join(entry.file_name());
            folders(root, &path, found);
            found.push(path);
        }
    }
}

/// The path under `root` that `query` names: a path from `root`, else the one folder whose
/// name, or whose trailing folders, it is.
fn resolve(root: &Path, query: &str) -> Result<PathBuf, String> {
    let query = query.trim_matches(|quote| quote == '"' || quote == '\'');
    if query == "." || root.join(query).exists() {
        return Ok(PathBuf::from(query));
    }
    let wanted: Vec<&str> = query.split('/').filter(|part| !part.is_empty()).collect();
    let mut found = Vec::new();
    folders(root, Path::new(""), &mut found);
    let mut matches: Vec<String> = found
        .iter()
        .filter(|path| {
            let parts: Vec<_> = path.iter().filter_map(|part| part.to_str()).collect();
            !wanted.is_empty() && parts.ends_with(&wanted)
        })
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    matches.sort();
    match matches.as_slice() {
        [] => Err(format!("no such path `{query}`")),
        [only] => Ok(PathBuf::from(only)),
        many => Err(format!(
            "ambiguous path `{query}`\nhelp: choose one of these matches:\n{}",
            many.iter()
                .map(|path| format!(" - {path}"))
                .collect::<Vec<_>>()
                .join("\n")
        )),
    }
}

fn draw(folder: &Path, rules: &Rules, prefix: &str, out: &mut String) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .map_err(|error| format!("cannot list {}: {error}", folder.display()))?
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry))
        .filter(|(name, _)| rules.shows(name))
        .collect();
    entries.sort_by_cached_key(|(name, _)| natural(name));
    let last = entries.len().saturating_sub(1);
    for (index, (name, entry)) in entries.iter().enumerate() {
        let (branch, indent) = if index == last {
            ("└── ", "    ")
        } else {
            ("├── ", "│   ")
        };
        out.extend([prefix, branch, name, "\n"]);
        let opens = entry.file_type().is_ok_and(|kind| kind.is_dir())
            && !rules.collapse.iter().any(|collapsed| collapsed == name);
        if opens {
            draw(&entry.path(), rules, &format!("{prefix}{indent}"), out)?;
        }
    }
    Ok(())
}

/// The tree under the path `query` names in `root`, or under `root`, as `rules` show it.
pub fn tree(root: &Path, query: Option<&str>, rules: &Rules) -> Result<String, String> {
    let start = resolve(root, query.unwrap_or("."))?;
    let mut out = format!("{}\n", start.display());
    let path = root.join(&start);
    if path.is_dir() {
        draw(&path, rules, "", &mut out)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    /// A repository of docs, sources, hidden and generated folders, and names eza orders
    /// by number and without case.
    fn repository() -> io::Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for path in [
            "docs/eng/a.md",
            "docs/product/b.md",
            "apps/eng/c.md",
            "crates/ui/src/view.rs",
            "src/main.rs",
            "Notes.md",
            "10.txt",
            "9.txt",
            ".env",
            ".git/HEAD",
            ".git/refs/heads/dev",
            ".idea/workspace.xml",
            ".github/workflows/ci.yml",
            "target/debug/gitserious",
            "node_modules/m/index.js",
            "build/out.txt",
        ] {
            let path = root.path().join(path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, "")?;
        }
        Ok(root)
    }

    fn drawn(root: &Path, query: Option<&str>, rules: &Rules) -> Result<String, String> {
        tree(root, query, rules)
    }

    #[test]
    fn the_default_tree_hides_dotfiles_and_generated_folders() -> io::Result<()> {
        let root = repository()?;
        assert_eq!(
            drawn(root.path(), None, &Rules::new(false, false, None)),
            Ok(".
├── 9.txt
├── 10.txt
├── apps
│   └── eng
│       └── c.md
├── crates
│   └── ui
│       └── src
│           └── view.rs
├── docs
│   ├── eng
│   │   └── a.md
│   └── product
│       └── b.md
├── Notes.md
└── src
    └── main.rs
"
            .to_owned())
        );
        Ok(())
    }

    #[test]
    fn hidden_files_show_with_dot_folders_collapsed() -> io::Result<()> {
        let root = repository()?;
        let all =
            drawn(root.path(), None, &Rules::new(true, false, None)).map_err(io::Error::other)?;
        assert!(
            all.starts_with(
                ".
├── .env
├── .git
├── .github
│   └── workflows
│       └── ci.yml
├── .idea
├── 9.txt
"
            ),
            "{all}"
        );
        assert!(!all.contains("target") && !all.contains("HEAD"), "{all}");
        Ok(())
    }

    #[test]
    fn no_ignore_opens_everything_and_custom_globs_replace_the_ignores() -> io::Result<()> {
        let root = repository()?;
        let everything =
            drawn(root.path(), None, &Rules::new(true, true, None)).map_err(io::Error::other)?;
        for shown in ["HEAD", "workspace.xml", "gitserious", "index.js", "out.txt"] {
            assert!(everything.contains(shown), "{shown} in {everything}");
        }
        let custom = Rules::new(false, false, Some("*.md|t?rget"));
        assert_eq!(
            custom,
            Rules {
                hidden: false,
                ignore: vec!["*.md".to_owned(), "t?rget".to_owned()],
                collapse: Vec::new(),
            }
        );
        let drawn = drawn(root.path(), None, &custom).map_err(io::Error::other)?;
        assert!(
            !drawn.contains(".md") && !drawn.contains("target"),
            "{drawn}"
        );
        assert!(
            drawn.contains("node_modules") && drawn.contains("view.rs"),
            "{drawn}"
        );
        assert_eq!(Rules::new(false, true, Some("*.md")), Rules::default());
        Ok(())
    }

    #[test]
    fn a_path_is_found_from_the_root_or_by_its_trailing_folders() -> io::Result<()> {
        let root = repository()?;
        let rules = Rules::new(false, false, None);
        let tree = |query| drawn(root.path(), Some(query), &rules);

        assert_eq!(tree("docs/eng"), Ok("docs/eng\n└── a.md\n".to_owned()));
        assert_eq!(tree("src/main.rs"), Ok("src/main.rs\n".to_owned()));
        assert_eq!(tree("product"), Ok("docs/product\n└── b.md\n".to_owned()));
        assert_eq!(tree("'product'"), Ok("docs/product\n└── b.md\n".to_owned()));
        assert_eq!(
            tree("\"ui/src\""),
            Ok("crates/ui/src\n└── view.rs\n".to_owned())
        );
        assert_eq!(tree("missing"), Err("no such path `missing`".to_owned()));
        assert_eq!(
            tree("eng"),
            Err("ambiguous path `eng`\nhelp: choose one of these matches:\n - apps/eng\n - docs/eng"
                .to_owned())
        );
        Ok(())
    }
}
