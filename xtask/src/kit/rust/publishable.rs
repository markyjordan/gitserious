//! The order a workspace's crates can be published in.

use std::collections::{BTreeMap, BTreeSet};

use cargo_metadata::{Metadata, PackageId};

/// Each publishable workspace crate's name and version, every crate after the ones it
/// depends on, and unrelated crates by name. A crate is publishable unless it comes from a
/// registry or sets `publish = false`.
pub fn order(metadata: &Metadata) -> Result<Vec<(String, String)>, String> {
    let members: BTreeSet<&PackageId> = metadata.workspace_members.iter().collect();
    let crates: BTreeMap<&PackageId, (&str, String)> = metadata
        .packages
        .iter()
        .filter(|package| members.contains(&package.id) && package.source.is_none())
        .filter(|package| {
            package
                .publish
                .as_ref()
                .is_none_or(|registries| !registries.is_empty())
        })
        .map(|package| {
            (
                &package.id,
                (package.name.as_str(), package.version.to_string()),
            )
        })
        .collect();
    let mut dependencies: BTreeMap<&PackageId, BTreeSet<&PackageId>> =
        crates.keys().map(|id| (*id, BTreeSet::new())).collect();
    for node in metadata.resolve.iter().flat_map(|resolve| &resolve.nodes) {
        let Some(edges) = dependencies.get_mut(&node.id) else {
            continue;
        };
        let named = node
            .dependencies
            .iter()
            .chain(node.deps.iter().map(|dep| &dep.pkg));
        edges.extend(named.filter(|id| crates.contains_key(id)));
    }

    let by_name = |ids: &mut Vec<&PackageId>| ids.sort_by_key(|id| crates[id].0);
    let mut roots: Vec<&PackageId> = crates.keys().copied().collect();
    by_name(&mut roots);
    let mut ordered = Vec::new();
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    for id in roots {
        visit(
            id,
            &dependencies,
            &by_name,
            &mut visiting,
            &mut done,
            &mut ordered,
        )?;
    }
    Ok(ordered
        .into_iter()
        .map(|id| {
            let (name, version) = &crates[id];
            ((*name).to_owned(), version.clone())
        })
        .collect())
}

fn visit<'a>(
    id: &'a PackageId,
    dependencies: &BTreeMap<&'a PackageId, BTreeSet<&'a PackageId>>,
    by_name: &dyn Fn(&mut Vec<&'a PackageId>),
    visiting: &mut BTreeSet<&'a PackageId>,
    done: &mut BTreeSet<&'a PackageId>,
    ordered: &mut Vec<&'a PackageId>,
) -> Result<(), String> {
    if done.contains(id) {
        return Ok(());
    }
    if !visiting.insert(id) {
        return Err("dependency cycle in publishable workspace packages".to_owned());
    }
    let mut next: Vec<&PackageId> = dependencies[id].iter().copied().collect();
    by_name(&mut next);
    for dependency in next {
        visit(dependency, dependencies, by_name, visiting, done, ordered)?;
    }
    visiting.remove(id);
    done.insert(id);
    ordered.push(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use cargo_metadata::MetadataCommand;

    use super::*;

    /// A crate as (id, name, source, publish, dependencies, deps only). source is None for
    /// a path crate; publish is None for unset, or the registries.
    type Crate<'a> = (
        &'a str,
        &'a str,
        Option<&'a str>,
        Option<&'a [&'a str]>,
        &'a [&'a str],
        bool,
    );

    fn metadata(crates: &[Crate<'_>]) -> Result<Metadata, String> {
        let mut packages = Vec::new();
        let mut members = Vec::new();
        let mut nodes = Vec::new();
        for (id, name, source, publish, dependencies, deps_only) in crates {
            if source.is_none() {
                members.push(format!("{id:?}"));
            }
            let source = source.map_or("null".to_owned(), |source| format!("{source:?}"));
            let publish = publish.map_or("null".to_owned(), |registries| format!("{registries:?}"));
            packages.push(format!(
                r#"{{"name":"{name}","version":"0.1.0","id":"{id}","source":{source},"publish":{publish},"dependencies":[],"targets":[],"features":{{}},"manifest_path":"/r/{name}/Cargo.toml"}}"#
            ));
            let listed: Vec<String> = dependencies.iter().map(|id| format!("{id:?}")).collect();
            let deps: Vec<String> = dependencies
                .iter()
                .map(|id| format!(r#"{{"name":"{id}","pkg":"{id}","dep_kinds":[]}}"#))
                .collect();
            nodes.push(format!(
                r#"{{"id":"{id}","dependencies":[{}],"deps":[{}],"features":[]}}"#,
                if *deps_only {
                    String::new()
                } else {
                    listed.join(",")
                },
                deps.join(",")
            ));
        }
        let json = format!(
            r#"{{"packages":[{}],"workspace_members":[{}],"resolve":{{"nodes":[{}],"root":null}},"workspace_root":"/r","target_directory":"/r/target","version":1}}"#,
            packages.join(","),
            members.join(","),
            nodes.join(",")
        );
        MetadataCommand::parse(json).map_err(|error| error.to_string())
    }

    fn names(crates: &[Crate<'_>]) -> Result<Vec<String>, String> {
        order(&metadata(crates)?).map(|crates| crates.into_iter().map(|(name, _)| name).collect())
    }

    #[test]
    fn dependencies_come_first() -> Result<(), String> {
        let diamond: &[Crate<'_>] = &[
            ("cli", "gitserious", None, None, &["app", "core"], false),
            ("app", "gitserious-app", None, None, &["core"], false),
            ("core", "gitserious-core", None, None, &[], false),
        ];
        assert_eq!(
            order(&metadata(diamond)?),
            Ok(vec![
                ("gitserious-core".to_owned(), "0.1.0".to_owned()),
                ("gitserious-app".to_owned(), "0.1.0".to_owned()),
                ("gitserious".to_owned(), "0.1.0".to_owned()),
            ])
        );
        Ok(())
    }

    #[test]
    fn unrelated_crates_come_by_name() {
        let unrelated: &[Crate<'_>] = &[
            ("z", "zeta", None, None, &[], false),
            ("a", "alpha", None, None, &[], false),
            ("m", "mu", None, None, &[], false),
        ];
        assert_eq!(
            names(unrelated),
            Ok(vec!["alpha".into(), "mu".into(), "zeta".into()])
        );
    }

    #[test]
    fn an_edge_listed_only_in_deps_still_orders() {
        let deps_only: &[Crate<'_>] = &[
            ("cli", "gitserious", None, None, &["core"], true),
            ("core", "gitserious-core", None, None, &[], false),
        ];
        assert_eq!(
            names(deps_only),
            Ok(vec!["gitserious-core".into(), "gitserious".into()])
        );
    }

    #[test]
    fn unpublishable_and_registry_crates_are_left_out() {
        let mixed: &[Crate<'_>] = &[
            ("cli", "gitserious", None, None, &["xtask", "serde"], false),
            ("xtask", "xtask", None, Some(&[]), &[], false),
            (
                "serde",
                "serde",
                Some("registry+https://github.com/rust-lang/crates.io-index"),
                None,
                &[],
                false,
            ),
            (
                "core",
                "gitserious-core",
                None,
                Some(&["crates-io"]),
                &[],
                false,
            ),
        ];
        assert_eq!(
            names(mixed),
            Ok(vec!["gitserious".into(), "gitserious-core".into()])
        );
    }

    #[test]
    fn an_empty_workspace_publishes_nothing() {
        assert_eq!(names(&[]), Ok(Vec::new()));
    }

    #[test]
    fn a_cycle_is_refused() {
        let cycle: &[Crate<'_>] = &[
            ("a", "alpha", None, None, &["b"], false),
            ("b", "beta", None, None, &["a"], false),
        ];
        assert_eq!(
            names(cycle),
            Err("dependency cycle in publishable workspace packages".to_owned())
        );
    }
}
