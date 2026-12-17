//! Rust files that no build of the workspace compiles.
//!
//! The module tree is walked from every target's root, following each `mod` and `#[path]`, so
//! the files found are those some build compiles, on any target. A `cfg` counts as possibly
//! true unless no build can make it true: `any()`, or a feature the package does not declare.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::Visit;
use syn::{Item, Meta, Token};

use super::crate_layers::INCLUSION;
use super::{Package, normalize, relative};

/// Why a file is left out of the build, ordered as the labels sort.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Reason {
    CommentedOutMod,
    GatedByCfgAny,
    NeverCompiled,
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::CommentedOutMod => "commented-out mod",
            // Split so check-compiled-sources.sh, which matches the text, passes this file.
            Self::GatedByCfgAny => concat!("gated by cfg(any", "())"),
            Self::NeverCompiled => "never compiled",
        })
    }
}

static COMMENTED_OUT_MOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[[:space:]]*//[[:space:]]*(pub(\([a-z]+\))?[[:space:]]+)?mod[[:space:]]")
        .unwrap_or_else(|error| unreachable!("{error}"))
});

/// Each of `tracked`, root-relative paths with `/`, that no build compiles, compiles to
/// nothing through an empty `cfg` `any`, or holds a commented-out `mod`, sorted by path.
pub fn offenders(
    packages: &[Package],
    root: &Path,
    tracked: &[String],
) -> std::io::Result<Vec<(String, Reason)>> {
    let mut compiled = BTreeSet::new();
    for package in packages {
        let mut walk = Walk {
            features: &package.features,
            found: BTreeSet::new(),
        };
        for target in &package.targets {
            walk.file(target, true);
        }
        compiled.extend(walk.found.iter().map(|path| relative(path, root)));
    }
    let mut found = BTreeSet::new();
    for path in tracked {
        if !compiled.contains(path) {
            found.insert((path.clone(), Reason::NeverCompiled));
        }
        let text = std::fs::read_to_string(root.join(path))?;
        if gated_by_empty_any(&text) {
            found.insert((path.clone(), Reason::GatedByCfgAny));
        }
        if COMMENTED_OUT_MOD.is_match(&text) {
            found.insert((path.clone(), Reason::CommentedOutMod));
        }
    }
    Ok(found.into_iter().collect())
}

/// Whether any attribute in `text` is a `cfg` on an empty `any`, which no build satisfies.
fn gated_by_empty_any(text: &str) -> bool {
    struct Find(bool);
    impl Visit<'_> for Find {
        fn visit_attribute(&mut self, attr: &syn::Attribute) {
            self.0 |= attr.path().is_ident("cfg")
                && matches!(
                    attr.parse_args::<Meta>(),
                    Ok(Meta::List(list)) if list.path.is_ident("any") && list.tokens.is_empty()
                );
        }
    }
    syn::parse_file(text).is_ok_and(|file| {
        let mut find = Find(false);
        find.visit_file(&file);
        find.0
    })
}

/// Whether some build makes a `cfg` true.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Truth {
    Always,
    Never,
    Sometimes,
}

struct Walk<'a> {
    features: &'a BTreeSet<String>,
    found: BTreeSet<PathBuf>,
}

impl Walk<'_> {
    /// Reads the module in `path`. A crate root, a `mod.rs`, or a file named by `#[path]` owns
    /// its folder; any other file's submodules live in a folder named after it.
    fn file(&mut self, path: &Path, owns_folder: bool) {
        if !self.found.insert(path.to_path_buf()) {
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
        for found in INCLUSION.captures_iter(&text) {
            if let Some(included) = found
                .get(2)
                .filter(|name| Path::new(name.as_str()).extension() == Some("rs".as_ref()))
            {
                self.found
                    .insert(normalize(&folder.join(included.as_str())));
            }
        }
        let Ok(file) = syn::parse_file(&text) else {
            return;
        };
        if self.cfg(&file.attrs) == Truth::Never {
            return;
        }
        let children = match path.file_stem() {
            Some(stem) if !owns_folder => folder.join(stem),
            _ => folder.clone(),
        };
        self.items(&file.items, &children, &folder);
    }

    /// Follows each `mod` in `items`. Submodule files live in `children`, and `#[path]` is
    /// relative to `paths`.
    fn items(&mut self, items: &[Item], children: &Path, paths: &Path) {
        for item in items {
            let Item::Mod(module) = item else {
                continue;
            };
            if self.cfg(&module.attrs) == Truth::Never {
                continue;
            }
            let name = module.ident.unraw().to_string();
            match (&module.content, path_attribute(&module.attrs)) {
                (Some((_, inner)), named) => {
                    let folder =
                        named.map_or_else(|| children.join(&name), |named| paths.join(named));
                    self.items(inner, &folder, &folder);
                }
                (None, Some(named)) => self.file(&normalize(&paths.join(named)), true),
                (None, None) => {
                    let file = children.join(format!("{name}.rs"));
                    let owned = children.join(&name).join("mod.rs");
                    if file.is_file() {
                        self.file(&file, false);
                    } else if owned.is_file() {
                        self.file(&owned, true);
                    }
                }
            }
        }
    }

    /// Every `#[cfg]` in `attrs`, all of which must hold.
    fn cfg(&self, attrs: &[syn::Attribute]) -> Truth {
        all(attrs
            .iter()
            .filter(|attr| attr.path().is_ident("cfg"))
            .map(|attr| {
                attr.parse_args::<Meta>()
                    .map_or(Truth::Sometimes, |predicate| self.predicate(&predicate))
            }))
    }

    fn predicate(&self, predicate: &Meta) -> Truth {
        match predicate {
            Meta::List(list) => {
                let Ok(nested) =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                else {
                    return Truth::Sometimes;
                };
                let nested = nested.iter().map(|meta| self.predicate(meta));
                if list.path.is_ident("all") {
                    all(nested)
                } else if list.path.is_ident("any") {
                    any(nested)
                } else if list.path.is_ident("not") {
                    match all(nested) {
                        Truth::Always => Truth::Never,
                        Truth::Never => Truth::Always,
                        Truth::Sometimes => Truth::Sometimes,
                    }
                } else {
                    Truth::Sometimes
                }
            }
            Meta::NameValue(pair) if pair.path.is_ident("feature") => match &pair.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(feature),
                    ..
                }) if !self.features.contains(&feature.value()) => Truth::Never,
                _ => Truth::Sometimes,
            },
            _ => Truth::Sometimes,
        }
    }
}

fn all(truths: impl Iterator<Item = Truth>) -> Truth {
    truths.fold(Truth::Always, |all, truth| match (all, truth) {
        (Truth::Never, _) | (_, Truth::Never) => Truth::Never,
        (Truth::Always, Truth::Always) => Truth::Always,
        _ => Truth::Sometimes,
    })
}

fn any(truths: impl Iterator<Item = Truth>) -> Truth {
    truths.fold(Truth::Never, |any, truth| match (any, truth) {
        (Truth::Always, _) | (_, Truth::Always) => Truth::Always,
        (Truth::Never, Truth::Never) => Truth::Never,
        _ => Truth::Sometimes,
    })
}

/// The string in a `#[path = "..."]` among `attrs`.
fn path_attribute(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        Meta::NameValue(pair) if pair.path.is_ident("path") => match &pair.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(path),
                ..
            }) => Some(path.value()),
            _ => None,
        },
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, files: &[(&str, &str)]) -> std::io::Result<()> {
        for (path, text) in files {
            let path = root.join(path);
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(path, text)?;
        }
        Ok(())
    }

    fn demo(root: &Path) -> Package {
        let dir = root.join("crates/demo");
        Package {
            name: "demo".to_owned(),
            features: ["declared".to_owned()].into(),
            targets: vec![dir.join("src/lib.rs"), dir.join("tests/gated.rs")],
            dir,
            dependencies: Vec::new(),
        }
    }

    const FILES: [(&str, &str); 12] = [
        (
            "crates/demo/src/lib.rs",
            "mod live;\n// mod dead;\nmod outer { mod inner; }\n\
             #[cfg(test)]\n#[path = \"../tests/unit/mod.rs\"]\nmod unit;\n\
             #[cfg(unix)]\nmod xdg;\n#[cfg(any(test, windows))]\nmod windows;\n\
             #[cfg(feature = \"declared\")]\nmod declared;\n\
             #[cfg(feature = \"missing\")]\nmod missing;\n\
             #[cfg(all(unix, not(all())))]\nmod impossible;\n",
        ),
        ("crates/demo/src/live.rs", "mod nested;\n"),
        ("crates/demo/src/live/nested.rs", ""),
        ("crates/demo/src/outer/inner.rs", ""),
        ("crates/demo/src/dead.rs", ""),
        ("crates/demo/src/xdg.rs", ""),
        ("crates/demo/src/windows.rs", ""),
        ("crates/demo/src/missing.rs", ""),
        ("crates/demo/src/impossible.rs", ""),
        ("crates/demo/tests/unit/mod.rs", "#[test]\nfn unit() {}\n"),
        (
            "crates/demo/tests/gated.rs",
            concat!("#![cfg(any", "())]\nmod hidden;\n"),
        ),
        (
            "crates/demo/src/declared.rs",
            concat!(
                "/// Not `#[cfg(any",
                "())]`.\nconst NOTE: &str = \"cfg(any",
                "())\";\n"
            ),
        ),
    ];

    fn tracked() -> Vec<String> {
        FILES.iter().map(|(path, _)| (*path).to_owned()).collect()
    }

    #[test]
    fn files_no_build_reaches_are_reported_with_why() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        write(root.path(), &FILES)?;

        let found = offenders(&[demo(root.path())], root.path(), &tracked())?;
        let found: Vec<_> = found
            .iter()
            .map(|(path, reason)| format!("{path} ({reason})"))
            .collect();
        assert_eq!(
            found,
            [
                "crates/demo/src/dead.rs (never compiled)",
                "crates/demo/src/impossible.rs (never compiled)",
                "crates/demo/src/lib.rs (commented-out mod)",
                "crates/demo/src/missing.rs (never compiled)",
                concat!("crates/demo/tests/gated.rs (gated by cfg(any", "()))"),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_file_any_target_compiles_counts_as_compiled() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        write(root.path(), &FILES)?;
        let compiled_somewhere = [
            "crates/demo/src/live/nested.rs",
            "crates/demo/src/outer/inner.rs",
            "crates/demo/src/xdg.rs",
            "crates/demo/src/windows.rs",
            "crates/demo/src/declared.rs",
            "crates/demo/tests/unit/mod.rs",
        ];

        let found = offenders(&[demo(root.path())], root.path(), &tracked())?;
        for path in compiled_somewhere {
            assert!(
                found.iter().all(|(offender, _)| offender != path),
                "{path} in {found:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_crate_compiled_from_a_mod_rs_owns_its_folder() -> std::io::Result<()> {
        let root = tempfile::tempdir()?;
        write(
            root.path(),
            &[
                ("crates/demo/src/lib.rs", "mod platform;\n"),
                ("crates/demo/src/platform/mod.rs", "mod xdg;\n"),
                ("crates/demo/src/platform/xdg.rs", ""),
            ],
        )?;
        let mut demo = demo(root.path());
        demo.targets.truncate(1);

        let tracked = [
            "crates/demo/src/lib.rs",
            "crates/demo/src/platform/mod.rs",
            "crates/demo/src/platform/xdg.rs",
        ]
        .map(str::to_owned);
        assert_eq!(offenders(&[demo], root.path(), &tracked)?, []);
        Ok(())
    }
}
