use super::*;
use crate::driver::clipboard::Clipboard;
use crate::driver::execute;
use crate::driver::terminal::Suspend;
use std::cell::Cell;
use std::io;
use std::ops::ControlFlow;
use std::rc::Rc;

/// A workspace ready to commit that records each call to Git that may prompt, and whether
/// the terminal was lent to it then.
#[derive(Default)]
struct Prompting {
    lent: Rc<Cell<bool>>,
    calls: RefCell<Vec<(&'static str, bool)>>,
}

impl ConfigurationWorkspace for Prompting {
    fn load_library(&self) -> Result<LibraryDraft, String> {
        Ready.load_library()
    }
    fn save_library(&self, library: &LibraryDraft) -> Result<LibraryDraft, String> {
        Ready.save_library(library)
    }
    fn load_project(&self) -> Result<ProjectSnapshot, String> {
        Ready.load_project()
    }
    fn library_taxonomies(&self) -> Result<Vec<gitserious_core::Taxonomy>, String> {
        Ready.library_taxonomies()
    }
    fn library_path(&self) -> std::path::PathBuf {
        Ready.library_path()
    }
}

impl ProjectWorkspace for Prompting {
    fn overview(&self) -> ProjectOverview {
        Ready.overview()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Ready.initialize(configuration)
    }
}

impl CommitWorkspace for Prompting {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        Ready.repository_status()
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        Ready.prepare_commit()
    }
    fn submit_commit(
        &self,
        authored: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        self.calls.borrow_mut().push(("submit", self.lent.get()));
        Ready.submit_commit(authored)
    }
    fn edit_policy(&self) -> Result<(), String> {
        self.calls.borrow_mut().push(("edit", self.lent.get()));
        Err("the editor exited with status 1".into())
    }
}

/// A terminal lent for as long as each operation runs, counting the loans.
struct Lender {
    lent: Rc<Cell<bool>>,
    loans: usize,
}

impl Suspend for Lender {
    fn suspended<T>(&mut self, operation: impl FnOnce() -> T) -> io::Result<T> {
        self.loans += 1;
        self.lent.set(true);
        let result = operation();
        self.lent.set(false);
        Ok(result)
    }
}

#[derive(Default)]
struct Copied(Vec<String>);

impl Clipboard for Copied {
    fn copy(&mut self, text: &str) -> io::Result<()> {
        self.0.push(text.to_owned());
        Ok(())
    }
}

fn lender(workspace: &Prompting) -> Lender {
    Lender {
        lent: Rc::clone(&workspace.lent),
        loans: 0,
    }
}

#[test]
fn git_has_the_terminal_while_it_takes_a_commit_and_commit_shows_its_answer()
-> Result<(), Box<dyn std::error::Error>> {
    let workspace = Prompting::default();
    let mut root = rejected_review_with(&workspace);
    root.session_event(key(KeyCode::Enter), of(&workspace));
    let effect = root
        .session_event(key(KeyCode::Enter), of(&workspace))
        .ok_or("approving the review submits")?;
    let mut terminal = lender(&workspace);
    let flow = execute(
        effect,
        &mut root,
        of(&workspace),
        &mut terminal,
        &mut Copied::default(),
    )?;
    assert_eq!(flow, ControlFlow::Continue(()));
    assert_eq!(*workspace.calls.borrow(), [("submit", true)]);
    assert_eq!(terminal.loans, 1);
    assert!(
        root.commit
            .notice()
            .starts_with("Commit failed: test submit unavailable"),
        "{}",
        root.commit.notice()
    );
    assert!(root.commit.has_pending_review(), "the review is kept");
    Ok(())
}

#[test]
fn gits_editor_has_the_terminal_and_commit_shows_how_it_exited() -> io::Result<()> {
    let workspace = Prompting::default();
    let mut root = on_commit_page(&workspace);
    let mut terminal = lender(&workspace);
    let flow = execute(
        SessionEffect::EditPolicy,
        &mut root,
        of(&workspace),
        &mut terminal,
        &mut Copied::default(),
    )?;
    assert_eq!(flow, ControlFlow::Continue(()));
    assert_eq!(*workspace.calls.borrow(), [("edit", true)]);
    assert_eq!(terminal.loans, 1);
    assert_eq!(root.commit.notice(), "the editor exited with status 1");
    Ok(())
}

#[test]
fn a_copy_goes_to_the_clipboard_and_a_quit_ends_the_session_without_lending_the_terminal()
-> io::Result<()> {
    let workspace = Prompting::default();
    let mut root = on_commit_page(&workspace);
    let mut terminal = lender(&workspace);
    let mut clipboard = Copied::default();
    let mut run = |effect| {
        execute(
            effect,
            &mut root,
            of(&workspace),
            &mut terminal,
            &mut clipboard,
        )
    };
    assert_eq!(
        run(SessionEffect::Copy("line 1\nline 2".into()))?,
        ControlFlow::Continue(())
    );
    assert_eq!(run(SessionEffect::Quit)?, ControlFlow::Break(()));
    assert_eq!(clipboard.0, ["line 1\nline 2"]);
    assert_eq!(terminal.loans, 0);
    assert!(workspace.calls.borrow().is_empty());
    Ok(())
}
