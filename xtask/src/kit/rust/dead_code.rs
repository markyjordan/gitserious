//! Dead code a project hides or holds, against the entries it accepts.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::unused_pub::Unused;

static SUPPRESSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[[:space:]]*#!?\[allow\((dead_code|unused[a-z_]*)")
        .unwrap_or_else(|error| unreachable!("{error}"))
});

/// A known offender: the root-relative file and the item, as the check reports them.
pub struct Allowed {
    pub path: &'static str,
    pub item: &'static str,
}

/// Each `#[allow(dead_code)]` or `#[allow(unused...)]` in `files`, root-relative, as the file
/// and `allow(<lint>) <the item it covers>`.
pub fn suppressions(root: &Path, files: &[String]) -> std::io::Result<BTreeSet<Unused>> {
    let mut found = BTreeSet::new();
    for file in files {
        let text = std::fs::read_to_string(root.join(file))?;
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            let Some(lint) = SUPPRESSION.captures(line).and_then(|found| found.get(1)) else {
                continue;
            };
            let covered = lines[index + 1..]
                .iter()
                .map(|next| next.trim_start())
                .find(|next| !next.starts_with('#'))
                .map(|next| {
                    let next = next.trim_end();
                    next.strip_suffix('{').unwrap_or(next).trim_end()
                })
                .unwrap_or_default();
            found.insert((file.clone(), format!("allow({}) {covered}", lint.as_str())));
        }
    }
    Ok(found)
}

/// One error per offender not in `allowed`, and per entry of `allowed` that no longer offends,
/// naming `allowlist`, the place the entries live.
pub fn compare(found: &BTreeSet<Unused>, allowed: &[Allowed], allowlist: &str) -> Vec<String> {
    let listed: BTreeSet<Unused> = allowed
        .iter()
        .map(|entry| (entry.path.to_owned(), entry.item.to_owned()))
        .collect();
    let new = found.difference(&listed).map(|(path, item)| {
        if item.starts_with("allow(") {
            format!(
                "{path} suppresses a dead-code warning ({item}); delete the dead code or list it \
                 in {allowlist}"
            )
        } else {
            format!(
                "{path} declares {item}, which no workspace target uses; delete it or list it in \
                 {allowlist}"
            )
        }
    });
    let stale = listed.difference(found).map(|(path, item)| {
        format!("{allowlist} lists {item} in {path}, which no longer offends; remove the entry")
    });
    new.chain(stale).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suppression_names_the_item_after_its_attributes() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("lib.rs"),
            "#[allow(dead_code)]\n#[derive(Debug)]\n    struct Hidden {\n}\n#![allow(unused_imports)]\nuse a::b;\n",
        )?;

        assert_eq!(
            suppressions(root.path(), &["lib.rs".to_owned()])?,
            [
                (
                    "lib.rs".to_owned(),
                    "allow(dead_code) struct Hidden".to_owned()
                ),
                (
                    "lib.rs".to_owned(),
                    "allow(unused_imports) use a::b;".to_owned()
                ),
            ]
            .into()
        );
        Ok(())
    }

    #[test]
    fn new_offenders_and_stale_entries_both_fail() {
        let found: BTreeSet<Unused> = [
            ("a.rs".to_owned(), "Kept".to_owned()),
            (
                "a.rs".to_owned(),
                "allow(dead_code) fn hidden() {}".to_owned(),
            ),
            ("b.rs".to_owned(), "unreached".to_owned()),
        ]
        .into();
        let allowed = [
            Allowed {
                path: "a.rs",
                item: "Kept",
            },
            Allowed {
                path: "c.rs",
                item: "Gone",
            },
        ];

        assert_eq!(
            compare(&found, &allowed, "LIST"),
            [
                "a.rs suppresses a dead-code warning (allow(dead_code) fn hidden() {}); delete the \
                 dead code or list it in LIST",
                "b.rs declares unreached, which no workspace target uses; delete it or list it in \
                 LIST",
                "LIST lists Gone in c.rs, which no longer offends; remove the entry",
            ]
        );
    }
}
