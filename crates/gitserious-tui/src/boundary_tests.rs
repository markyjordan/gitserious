//! The adapter alone holds the terminal, the environment, and the clock. Pages get what they
//! need from it, so they can be driven and drawn in tests without a real terminal.

use std::path::{Path, PathBuf};

const PAGES: [&str; 5] = [
    "shell",
    "pages/home",
    "pages/commit",
    "pages/config",
    "pages/help",
];

const ADAPTER_ONLY: [&str; 4] = [
    "DefaultTerminal",
    "crate::driver::terminal",
    "std::env",
    "Instant::now",
];

/// The module in `file` and each module it declares outside `#[cfg(test)]`, each cut at
/// its first inline test module. Clippy's `items_after_test_module` keeps production code
/// above that cut.
fn production_sources(file: &Path, found: &mut Vec<(PathBuf, String)>) -> std::io::Result<()> {
    let text = std::fs::read_to_string(file)?;
    let children = if file.ends_with("mod.rs") {
        file.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        file.with_extension("")
    };
    let mut production = String::new();
    let mut test_only = false;
    for line in text.lines() {
        let item = line.trim();
        if test_only && item.starts_with("mod ") && item.ends_with('{') {
            break;
        }
        let declared = item
            .strip_suffix(';')
            .and_then(|item| item.rsplit_once("mod "))
            .filter(|(visibility, _)| visibility.is_empty() || visibility.starts_with("pub"));
        if let Some((_, name)) = declared
            && !test_only
        {
            let flat = children.join(format!("{name}.rs"));
            let nested = children.join(name).join("mod.rs");
            production_sources(if flat.exists() { &flat } else { &nested }, found)?;
        }
        test_only = item == "#[cfg(test)]";
        production.push_str(line);
        production.push('\n');
    }
    found.push((file.to_path_buf(), production));
    Ok(())
}

#[test]
fn no_page_reaches_the_terminal_runtime_the_environment_or_the_clock()
-> Result<(), Box<dyn std::error::Error>> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for page in PAGES {
        production_sources(&source.join(page).join("mod.rs"), &mut found)?;
    }
    let files: Vec<&Path> = found.iter().map(|(file, _)| file.as_path()).collect();
    assert!(
        files.contains(&source.join("pages/commit/author/state.rs").as_path()),
        "{files:?}"
    );
    assert!(
        !files
            .iter()
            .any(|file| file.starts_with(source.join("shell/tests"))),
        "{files:?}"
    );
    for (file, production) in &found {
        for name in ADAPTER_ONLY {
            assert!(
                !production.contains(name),
                "{} names `{name}`; have the adapter pass the page what it needs instead",
                file.display()
            );
        }
    }
    Ok(())
}
