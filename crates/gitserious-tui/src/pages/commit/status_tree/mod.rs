//! The Commit page's status tree: staged, unstaged, and untracked entries
//! grouped by directory, which directories are closed, the selected row, and
//! where each row was last drawn, which clicks hit.

mod render;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gitserious_app::{RepositoryStatus, StatusEntry};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use super::visible;

#[derive(Clone)]
enum RowKind {
    Heading {
        name: &'static str,
        count: usize,
    },
    Directory {
        key: (usize, PathBuf),
        closed: bool,
        name: String,
    },
    File {
        file: TreeFile,
        status: char,
        name: String,
    },
}

#[derive(Clone)]
struct TreeRow {
    kind: RowKind,
    depth: usize,
    detail: String,
}

pub(super) struct PanelHeader {
    pub(super) worktree: String,
    pub(super) branch: String,
}

/// A file row, which `space` stages or unstages as a whole.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TreeFile {
    /// Whether the row sits under Staged, so `space` unstages it.
    pub(super) staged: bool,
    /// The path, then a rename's original path, which unstaging names too.
    pub(super) paths: Vec<PathBuf>,
    /// Git resolves a conflict on `git add`, so staging leaves conflicted files to Git.
    pub(super) conflicted: bool,
}

#[derive(Default)]
struct Node<'a> {
    children: BTreeMap<OsString, Node<'a>>,
    entry: Option<&'a StatusEntry>,
}

#[derive(Default)]
pub(super) struct StatusTree {
    collapsed: BTreeSet<(usize, PathBuf)>,
    rows: Vec<TreeRow>,
    selected: usize,
    line_offset: usize,
    drawn: Vec<(usize, Rect)>,
}

impl StatusTree {
    /// Up and Down move the selection. Left and Right close and open the
    /// selected directory, rebuilding the rows from `snapshot`.
    pub(super) fn key(&mut self, code: KeyCode, snapshot: Option<&RepositoryStatus>) {
        match code {
            KeyCode::Up | KeyCode::Down => self.move_selection(code == KeyCode::Down),
            KeyCode::Left | KeyCode::Right => self.directory(code == KeyCode::Right, snapshot),
            _ => {}
        }
    }

    /// The selected row when it is a file.
    pub(super) fn selected_file(&self) -> Option<&TreeFile> {
        match &self.rows.get(self.selected)?.kind {
            RowKind::File { file, .. } => Some(file),
            RowKind::Heading { .. } | RowKind::Directory { .. } => None,
        }
    }

    /// The selected row's path, which the status line shows.
    pub(super) fn detail(&self) -> Option<&str> {
        self.rows.get(self.selected).map(|row| row.detail.as_str())
    }

    /// Rebuilds the rows from `snapshot`, keeping the selection in range.
    pub(super) fn rebuild(&mut self, snapshot: Option<&RepositoryStatus>) {
        self.rows.clear();
        if let Some(snapshot) = snapshot {
            for group in 0..3 {
                self.rows
                    .extend(group_rows(snapshot, group, &self.collapsed));
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
    }

    fn move_selection(&mut self, down: bool) {
        self.selected = if down {
            (self.selected + 1).min(self.rows.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
    }

    fn directory(&mut self, expand: bool, snapshot: Option<&RepositoryStatus>) {
        if let Some(RowKind::Directory { key, .. }) =
            self.rows.get(self.selected).map(|row| &row.kind)
        {
            let key = key.clone();
            if expand {
                self.collapsed.remove(&key);
            } else {
                self.collapsed.insert(key);
            }
            self.rebuild(snapshot);
        }
    }

    /// Selects the row drawn under a click in the last frame.
    pub(super) fn click(&mut self, x: u16, y: u16) {
        if let Some((index, _)) = self
            .drawn
            .iter()
            .find(|(_, row)| row.contains((x, y).into()))
        {
            self.selected = *index;
        }
    }
}

/// One group of the tree: 0 staged, 1 unstaged, 2 untracked, under its heading.
fn group_rows(
    snapshot: &RepositoryStatus,
    group: usize,
    collapsed: &BTreeSet<(usize, PathBuf)>,
) -> Vec<TreeRow> {
    let entries: Vec<_> = snapshot
        .entries
        .iter()
        .filter(|entry| in_group(entry, group))
        .collect();
    let name = ["Staged", "Unstaged", "Untracked"][group];
    let mut rows = vec![TreeRow {
        kind: RowKind::Heading {
            name,
            count: entries.len(),
        },
        depth: 0,
        detail: String::new(),
    }];
    let mut root = Node::default();
    for entry in entries {
        let mut node = &mut root;
        for component in entry.path.components() {
            node = node
                .children
                .entry(component.as_os_str().to_os_string())
                .or_default();
        }
        node.entry = Some(entry);
    }
    append_rows(&root, Path::new(""), group, 1, collapsed, &mut rows);
    rows
}

fn in_group(entry: &StatusEntry, group: usize) -> bool {
    match group {
        0 => !entry.untracked && entry.index != '.',
        1 => !entry.untracked && entry.worktree != '.',
        _ => entry.untracked,
    }
}

fn append_rows(
    node: &Node<'_>,
    parent: &Path,
    group: usize,
    depth: usize,
    collapsed: &BTreeSet<(usize, PathBuf)>,
    rows: &mut Vec<TreeRow>,
) {
    for (name, child) in &node.children {
        let path = parent.join(name);
        let name = visible(&name.to_string_lossy());
        if let Some(entry) = child.entry {
            let status = if entry.conflicted {
                '!'
            } else if entry.untracked {
                '?'
            } else if group == 0 {
                entry.index
            } else {
                entry.worktree
            };
            let renamed = entry
                .original_path
                .as_ref()
                .map_or_else(String::new, |original| {
                    format!(" ← {}", visible(&original.to_string_lossy()))
                });
            let submodule = if entry.submodule == "N..." {
                String::new()
            } else {
                format!("  submodule {}", entry.submodule)
            };
            rows.push(TreeRow {
                kind: RowKind::File {
                    file: TreeFile {
                        staged: group == 0,
                        paths: std::iter::once(entry.path.clone())
                            .chain(entry.original_path.clone())
                            .collect(),
                        conflicted: entry.conflicted,
                    },
                    status,
                    name: format!("{name}{renamed}{submodule}"),
                },
                depth,
                detail: visible(&path.to_string_lossy()),
            });
        }
        if !child.children.is_empty() {
            let key = (group, path.clone());
            let closed = collapsed.contains(&key);
            rows.push(TreeRow {
                kind: RowKind::Directory { key, closed, name },
                depth,
                detail: visible(&path.to_string_lossy()),
            });
            if !closed {
                append_rows(child, &path, group, depth + 1, collapsed, rows);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gitserious_app::{BranchState, RepositoryRoot};

    #[test]
    fn partial_staging_appears_in_both_groups_and_directories_collapse()
    -> Result<(), Box<dyn std::error::Error>> {
        let snapshot = RepositoryStatus {
            root: RepositoryRoot::new(std::env::temp_dir())?,
            branch: BranchState::Named("main".into()),
            entries: vec![StatusEntry {
                path: "src/nested/file.rs".into(),
                original_path: None,
                index: 'M',
                worktree: 'M',
                untracked: false,
                conflicted: false,
                submodule: "N...".into(),
            }],
            operation: None,
        };
        let mut tree = StatusTree::default();
        tree.rebuild(Some(&snapshot));
        assert_eq!(
            tree.rows
                .iter()
                .filter(|row| matches!(&row.kind, RowKind::File { name, .. } if name == "file.rs"))
                .count(),
            2
        );
        tree.selected = 1;
        tree.directory(false, Some(&snapshot));
        assert_eq!(
            tree.rows
                .iter()
                .filter(|row| matches!(&row.kind, RowKind::File { name, .. } if name == "file.rs"))
                .count(),
            1
        );
        tree.directory(true, Some(&snapshot));
        assert_eq!(
            tree.rows
                .iter()
                .filter(|row| matches!(&row.kind, RowKind::File { name, .. } if name == "file.rs"))
                .count(),
            2
        );
        Ok(())
    }
}
