use super::*;
use gitserious_app::StatusEntry;
use std::path::PathBuf;

/// A Commit workspace whose index the staging keys write, recording each write.
struct Staging {
    entries: RefCell<Vec<StatusEntry>>,
    writes: RefCell<Vec<String>>,
    writable: bool,
}

impl Staging {
    fn new(entries: Vec<StatusEntry>) -> Self {
        Self {
            entries: RefCell::new(entries),
            writes: RefCell::new(Vec::new()),
            writable: true,
        }
    }

    fn writes(&self) -> Vec<String> {
        self.writes.borrow().clone()
    }

    fn record(&self, write: &str, paths: &[PathBuf]) {
        let paths: Vec<_> = paths.iter().map(|path| path.to_string_lossy()).collect();
        self.writes
            .borrow_mut()
            .push(format!("{write} {}", paths.join(" ")).trim_end().to_owned());
    }
}

fn entry(path: &str, index: char, worktree: char) -> StatusEntry {
    StatusEntry {
        path: path.into(),
        original_path: None,
        index,
        worktree,
        untracked: index == '?',
        conflicted: index == 'U',
        submodule: "N...".into(),
    }
}

impl ConfigurationWorkspace for Staging {
    fn load_library(&self) -> Result<LibraryDraft, String> {
        Services.load_library()
    }
    fn save_library(&self, library: &LibraryDraft) -> Result<LibraryDraft, String> {
        Services.save_library(library)
    }
    fn load_project(&self) -> Result<ProjectSnapshot, String> {
        Services.load_project()
    }
    fn library_taxonomies(&self) -> Result<Vec<gitserious_core::Taxonomy>, String> {
        Services.library_taxonomies()
    }
    fn library_path(&self) -> std::path::PathBuf {
        Services.library_path()
    }
}

impl ProjectWorkspace for Staging {
    fn overview(&self) -> ProjectOverview {
        Services.overview()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Services.initialize(configuration)
    }
}

impl CommitWorkspace for Staging {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        Ok(RepositoryStatus {
            entries: self.entries.borrow().clone(),
            ..Services.repository_status()?
        })
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        commit::built_in_context()
    }
    fn submit_commit(
        &self,
        authored: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        Services.submit_commit(authored)
    }
    fn can_stage(&self) -> bool {
        self.writable
    }
    fn stage_tracked(&self) -> Result<(), String> {
        self.record("stage tracked", &[]);
        for entry in self.entries.borrow_mut().iter_mut() {
            if !entry.untracked && entry.worktree != '.' {
                entry.index = entry.worktree;
                entry.worktree = '.';
            }
        }
        Ok(())
    }
    fn stage(&self, paths: &[PathBuf]) -> Result<(), String> {
        self.record("stage", paths);
        for entry in self.entries.borrow_mut().iter_mut() {
            if paths.contains(&entry.path) {
                entry.index = if entry.untracked { 'A' } else { entry.worktree };
                entry.worktree = '.';
                entry.untracked = false;
            }
        }
        Ok(())
    }
    fn unstage(&self, paths: &[PathBuf]) -> Result<(), String> {
        self.record("unstage", paths);
        Ok(())
    }
}

/// The page's footer keys, as the root draws them.
fn hinted(root: &Root) -> Vec<&'static str> {
    root.commit
        .footer_state()
        .page_hints
        .into_iter()
        .map(|hint| hint.key)
        .collect()
}

fn press(root: &mut Root, workspace: &Staging, code: KeyCode) -> Option<Action> {
    root.handle_event(key(code), of(workspace))
}

#[test]
fn each_row_takes_space_exactly_when_its_footer_hints_it() {
    let rows = [
        (None, "Staged (2)"),
        (Some("unstage a.rs"), "a.rs"),
        (None, "conflicted d.rs under Staged"),
        (None, "Unstaged (2)"),
        (Some("stage b.rs"), "b.rs"),
        (None, "conflicted d.rs under Unstaged"),
        (None, "Untracked (1)"),
        (Some("stage c.txt"), "c.txt"),
    ];
    for (row, (write, name)) in rows.into_iter().enumerate() {
        let workspace = Staging::new(vec![
            entry("a.rs", 'M', '.'),
            entry("b.rs", '.', 'M'),
            entry("c.txt", '?', '?'),
            entry("d.rs", 'U', 'U'),
        ]);
        let mut root = on_commit_page(&workspace);
        for _ in 0..row {
            press(&mut root, &workspace, KeyCode::Down);
        }

        assert_eq!(hinted(&root).contains(&"space"), write.is_some(), "{name}");
        assert_eq!(press(&mut root, &workspace, KeyCode::Char(' ')), None);
        assert_eq!(
            workspace.writes(),
            write.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            "{name}"
        );
    }
}

#[test]
fn space_stages_an_untracked_file_alone_and_the_page_refreshes() {
    let workspace = Staging::new(vec![entry("c.txt", '?', '?'), entry("e.txt", '?', '?')]);
    let mut root = on_commit_page(&workspace);
    for _ in 0..3 {
        press(&mut root, &workspace, KeyCode::Down);
    }

    press(&mut root, &workspace, KeyCode::Char(' '));

    assert_eq!(workspace.writes(), ["stage c.txt"]);
    let snapshot = root.commit.snapshot().cloned().unwrap_or_else(|| {
        unreachable!("the page read status");
    });
    assert!(snapshot.has_staged_changes(), "the page re-read status");
    assert_eq!(
        snapshot
            .entries
            .iter()
            .filter(|entry| entry.untracked)
            .count(),
        1
    );
}

#[test]
fn space_unstages_both_sides_of_a_staged_rename() {
    let workspace = Staging::new(vec![StatusEntry {
        original_path: Some("old.rs".into()),
        ..entry("new.rs", 'R', '.')
    }]);
    let mut root = on_commit_page(&workspace);
    press(&mut root, &workspace, KeyCode::Down);

    press(&mut root, &workspace, KeyCode::Char(' '));

    assert_eq!(workspace.writes(), ["unstage new.rs old.rs"]);
}

#[test]
fn a_stages_tracked_changes_only_when_some_exist() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = Staging::new(vec![entry("b.rs", '.', 'M'), entry("c.txt", '?', '?')]);
    let mut root = on_commit_page(&workspace);
    let page = rendered(&{
        let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
        terminal.draw(|frame| root.render(frame))?;
        terminal
    });
    assert!(page.contains("a stage all tracked changes"), "{page}");
    assert!(!page.contains("enter start commit"), "{page}");
    assert!(hinted(&root).contains(&"a"));

    press(&mut root, &workspace, KeyCode::Char('a'));
    assert_eq!(workspace.writes(), ["stage tracked"]);

    assert!(
        !hinted(&root).contains(&"a"),
        "only an untracked file is left"
    );
    press(&mut root, &workspace, KeyCode::Char('a'));
    assert_eq!(workspace.writes(), ["stage tracked"]);
    Ok(())
}

#[test]
fn a_page_that_cannot_write_the_index_offers_no_staging_keys() {
    let workspace = Staging {
        writable: false,
        ..Staging::new(vec![entry("b.rs", '.', 'M'), entry("c.txt", '?', '?')])
    };
    let mut root = on_commit_page(&workspace);
    for _ in 0..4 {
        press(&mut root, &workspace, KeyCode::Down);
    }

    assert!(!hinted(&root).contains(&"space"));
    assert!(!hinted(&root).contains(&"a"));
    press(&mut root, &workspace, KeyCode::Char(' '));
    press(&mut root, &workspace, KeyCode::Char('a'));
    assert!(workspace.writes().is_empty());
}

#[test]
fn a_kept_message_offers_only_ctrl_g_and_survives_esc_and_tab()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Staging::new(vec![entry("a.rs", 'M', '.'), entry("b.rs", '.', 'M')]);
    let mut root = on_commit_page(&workspace);
    assert_eq!(root.handle_event(control_g(), of(&workspace)), None);
    assert!(!root.commit.editing(), "nothing is kept to go back to");
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(": keep me".into()),
        control_g(),
    ] {
        assert_eq!(root.handle_event(event, of(&workspace)), None);
    }
    assert!(shows_staging(&draw(&mut root)?));
    assert_eq!(hinted(&root), ["a", "↑/↓", "←/→", "r", "ctrl+g"]);
    assert_eq!(
        palette(&root),
        listing(&["Refresh repository", "Stage all tracked changes"])
    );

    for code in [KeyCode::Char('c'), KeyCode::Enter, KeyCode::Char('g')] {
        assert_eq!(press(&mut root, &workspace, code), None);
        assert!(!root.commit.editing(), "{code:?} opened the editor");
    }
    press(&mut root, &workspace, KeyCode::Esc);
    assert_eq!(root.section, Section::Home);
    press(&mut root, &workspace, KeyCode::Tab);
    assert_eq!(root.section, Section::Commit);
    assert!(shows_staging(&draw(&mut root)?));

    assert_eq!(root.handle_event(control_g(), of(&workspace)), None);
    assert!(root.commit.editing());
    assert_eq!(
        root.commit
            .footer_state()
            .page_hints
            .iter()
            .map(|hint| (hint.key, hint.action))
            .collect::<Vec<_>>(),
        [
            ("ctrl+s", "review"),
            ("ctrl+t", "type"),
            ("↑/↓", "move"),
            ("ctrl+g", "stage"),
            ("esc", "back"),
        ]
    );
    Ok(())
}

#[test]
fn the_staging_view_starts_under_a_blank_row_and_its_footer_follows_the_cursor()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Staging::new(vec![entry("a.rs", 'M', '.'), entry("b.rs", '.', 'M')]);
    let mut root = on_commit_page(&workspace);
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(": keep me".into()),
        control_g(),
    ] {
        root.handle_event(event, of(&workspace));
    }
    let right = "tab nav bar  / commands  q quit";
    let terminal = draw(&mut root)?;
    let page = rendered(&terminal);
    let rows: Vec<_> = page.lines().collect();
    assert_eq!(rows[3].trim(), "", "{page}");
    assert!(rows[4].starts_with("   worktree "), "{page}");
    assert!(
        rows[4].ends_with("branch main (no commits yet)   "),
        "{page}"
    );
    assert_eq!(rows[5], format!(" {} ", "▁".repeat(98)), "{page}");
    assert!(rows[6].trim().is_empty(), "{page}");
    assert_eq!(rows[7].trim(), "Staged  1", "{page}");
    assert_eq!(
        footer(&terminal).trim_end(),
        format!(
            "  STAGE   a stage tracked  ←/→ tree  r refresh  ctrl+g back{}{right}",
            " ".repeat(9)
        ),
        "q and / work here, so the one-row footer keeps them and drops the arrows first"
    );

    for (downs, space, path) in [(1, "space unstage", "a.rs"), (2, "space stage", "b.rs")] {
        for _ in 0..downs {
            press(&mut root, &workspace, KeyCode::Down);
        }
        let terminal = draw(&mut root)?;
        let footer = footer(&terminal);
        assert!(
            footer.starts_with(&format!(
                "  STAGE   {space}  a stage tracked  r refresh  ctrl+g back  "
            )),
            "{footer:?}"
        );
        assert!(footer.trim_end().ends_with(right), "{footer:?}");
        let status = last_body_row(30) - 1;
        let text = rendered(&terminal);
        let status_row = text.lines().nth(usize::from(status)).unwrap_or_default();
        assert!(
            status_row.starts_with(&format!("   {path} "))
                && status_row.ends_with(" ctrl+g back to message   "),
            "{text}"
        );
        let cell = &terminal.backend().buffer()[(3, status)];
        assert_eq!(
            (cell.symbol(), cell.fg),
            (&path[..1], crate::ui::theme::theme().dim),
            "the status row shows the cursor's path in dim"
        );
    }
    Ok(())
}

#[test]
fn a_file_staged_from_review_clears_nothing_is_staged_on_return()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Staging::new(vec![entry("b.rs", '.', 'M')]);
    let mut root = on_commit_page(&workspace);
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(": stage from review".into()),
        key(KeyCode::Down),
        Event::Paste("reviewed intent".into()),
        key(KeyCode::Down),
        Event::Paste("reviewed decision".into()),
        modified(KeyCode::Char('s'), KeyModifiers::CONTROL),
    ] {
        root.handle_event(event, of(&workspace));
    }
    assert!(rendered(&draw(&mut root)?).contains("Nothing is staged."));
    assert!(
        !hinted(&root).contains(&"s"),
        "ctrl+g is the one way to staging"
    );

    root.handle_event(control_g(), of(&workspace));
    assert!(!root.commit.editing());
    assert!(!root.commit.has_pending_review());
    for _ in 0..2 {
        press(&mut root, &workspace, KeyCode::Down);
    }
    press(&mut root, &workspace, KeyCode::Char(' '));
    assert_eq!(workspace.writes(), ["stage b.rs"]);

    root.handle_event(control_g(), of(&workspace));
    assert!(root.commit.editing());
    let review = rendered(&draw(&mut root)?);
    assert!(!review.contains("Nothing is staged."), "{review}");
    assert!(review.contains("reviewed decision"), "{review}");
    assert_eq!(
        press(&mut root, &workspace, KeyCode::Enter),
        Some(Action::Commit(CommitRequest::Submit))
    );
    assert!(root.commit.approved().is_some_and(|authored| {
        authored
            .reviewed_message()
            .as_str()
            .starts_with("feat: stage from review")
    }));
    Ok(())
}

#[test]
fn returning_to_a_kept_review_rereads_an_index_staged_elsewhere()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Staging::new(vec![entry("b.rs", '.', 'M')]);
    let mut root = on_commit_page(&workspace);
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(": staged in a shell".into()),
        key(KeyCode::Down),
        Event::Paste("intent".into()),
        key(KeyCode::Down),
        Event::Paste("decision".into()),
        modified(KeyCode::Char('s'), KeyModifiers::CONTROL),
        control_g(),
    ] {
        root.handle_event(event, of(&workspace));
    }
    workspace.entries.borrow_mut()[0] = entry("b.rs", 'M', '.');

    root.handle_event(control_g(), of(&workspace));

    let review = rendered(&draw(&mut root)?);
    assert!(review.contains("staged in a shell"), "{review}");
    assert!(!review.contains("Nothing is staged."), "{review}");
    Ok(())
}

#[test]
fn regaining_focus_rereads_status_and_keeps_the_notice_and_the_editor() {
    let workspace = Staging::new(vec![entry("b.rs", '.', 'M')]);
    let mut root = on_commit_page(&workspace);
    root.commit
        .notice_mut()
        .push_str("Committed 1a2b3c4 earlier");
    workspace
        .entries
        .borrow_mut()
        .push(entry("staged.rs", 'A', '.'));

    root.handle_event(Event::FocusGained, of(&workspace));

    assert!(
        root.commit
            .snapshot()
            .is_some_and(RepositoryStatus::has_staged_changes),
        "the page reread status"
    );
    assert_eq!(root.commit.notice(), "Committed 1a2b3c4 earlier");

    press(&mut root, &workspace, KeyCode::Enter);
    workspace.entries.borrow_mut().clear();
    root.handle_event(Event::FocusGained, of(&workspace));
    assert!(root.commit.editing(), "the editor stays open");
    assert!(
        root.commit
            .snapshot()
            .is_some_and(|snapshot| snapshot.entries.is_empty())
    );
}
