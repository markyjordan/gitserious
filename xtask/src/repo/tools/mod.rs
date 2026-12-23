//! Local developer-experience utilities (`cargo xtask tools`).

pub mod cli;
pub mod tree;

use std::path::Path;

pub use cli::Task;

/// The variable `name`, unless unset or empty.
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Runs `task` against the workspace `root`.
pub fn run(root: &Path, task: Task) -> Result<(), String> {
    match task {
        Task::Tree {
            all,
            no_ignore,
            path,
        } => {
            let no_ignore =
                no_ignore || matches!(env("TREE_NO_IGNORE").as_deref(), Some("1" | "true"));
            let rules = tree::Rules::new(all, no_ignore, env("TREE_IGNORE_GLOB").as_deref());
            print!("{}", tree::tree(root, path.as_deref(), &rules)?);
        }
    }
    Ok(())
}
