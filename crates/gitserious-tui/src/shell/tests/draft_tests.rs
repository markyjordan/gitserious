use super::*;
use crate::driver::clock::FakeClock;
use gitserious_app::SavedDraft;
use std::time::Duration;

/// A workspace with staged changes whose draft store is one slot, recording each write.
#[derive(Default)]
struct Drafts {
    slot: RefCell<Option<SavedDraft>>,
    writes: RefCell<Vec<&'static str>>,
}

impl ConfigurationWorkspace for Drafts {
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

impl ProjectWorkspace for Drafts {
    fn overview(&self) -> ProjectOverview {
        Ready.overview()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Services.initialize(configuration)
    }
}

impl CommitWorkspace for Drafts {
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
        Ready.submit_commit(authored)
    }
    fn keeps_drafts(&self) -> bool {
        true
    }
    fn saved_draft(&self) -> Option<SavedDraft> {
        self.slot.borrow().clone()
    }
    fn save_draft(&self, draft: &SavedDraft) -> Result<(), String> {
        self.writes.borrow_mut().push("save");
        *self.slot.borrow_mut() = Some(draft.clone());
        Ok(())
    }
    fn discard_draft(&self) -> Result<(), String> {
        self.writes.borrow_mut().push("discard");
        *self.slot.borrow_mut() = None;
        Ok(())
    }
}

fn send(root: &mut Root, drafts: &Drafts, events: impl IntoIterator<Item = Event>) {
    for event in events {
        root.session_event(event, of(drafts));
    }
}

/// Launches Commit, which opens the picker on the staged changes, and writes a feat draft.
fn written(drafts: &Drafts) -> Root {
    let mut root = new_root(InitialPage::Commit, of(drafts), Vec::new());
    send(
        &mut root,
        drafts,
        [
            key(KeyCode::Enter),
            Event::Paste("(tui): keep drafts".into()),
            key(KeyCode::Down),
            Event::Paste("Leaving should not lose a message.".into()),
        ],
    );
    root
}

#[test]
fn quitting_mid_draft_keeps_it_and_the_next_commit_offers_it_back_intact()
-> Result<(), Box<dyn std::error::Error>> {
    let drafts = Drafts::default();
    let mut root = written(&drafts);
    let quit = root.session_event(
        modified(KeyCode::Char('c'), KeyModifiers::CONTROL),
        of(&drafts),
    );
    assert_eq!(quit, Some(SessionEffect::Quit), "no discard question");
    let saved = drafts.slot.borrow().clone().ok_or("the draft was saved")?;
    assert_eq!(saved.subject, "(tui): keep drafts");
    assert_eq!(
        saved.properties[0].text,
        "Leaving should not lose a message."
    );

    let mut next = new_root(InitialPage::Commit, of(&drafts), Vec::new());
    assert!(
        !next.commit.editing(),
        "the offer waits instead of the picker"
    );
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| next.render(frame))?;
    let page = rendered(&terminal);
    assert!(
        page.contains("enter resume draft  c start new commit"),
        "{page}"
    );
    assert!(
        page.contains("Saved draft: feat(tui): keep drafts"),
        "{page}"
    );

    send(&mut next, &drafts, [key(KeyCode::Enter)]);
    terminal.draw(|frame| next.render(frame))?;
    let composer = rendered(&terminal);
    assert!(composer.contains("feat(tui): keep drafts"), "{composer}");
    assert!(
        composer.contains("Leaving should not lose a message."),
        "{composer}"
    );

    send(
        &mut next,
        &drafts,
        [key(KeyCode::Esc), key(KeyCode::Char('y'))],
    );
    assert!(
        next.commit.editing(),
        "the picker opens to choose another type"
    );
    assert!(
        drafts.slot.borrow().is_none(),
        "discarding a resumed draft deletes it: {:?}",
        drafts.writes.borrow()
    );
    Ok(())
}

#[test]
fn a_confirmed_discard_or_a_commit_deletes_the_draft() {
    let drafts = Drafts::default();
    let mut root = written(&drafts);
    send(&mut root, &drafts, [Event::FocusLost]);
    assert!(drafts.slot.borrow().is_some());

    send(
        &mut root,
        &drafts,
        [key(KeyCode::Esc), key(KeyCode::Char('y'))],
    );
    assert!(
        drafts.slot.borrow().is_none(),
        "{:?}",
        drafts.writes.borrow()
    );

    let mut root = written(&drafts);
    send(&mut root, &drafts, [Event::FocusLost]);
    root.commit.conclude_submission(
        &drafts,
        Ok(CommitOutput::new(b"created\n".to_vec(), Vec::new())),
    );
    assert!(drafts.slot.borrow().is_none(), "a commit ends the draft");
}

#[test]
fn a_message_kept_for_staging_is_saved_on_tab_focus_loss_and_quit() {
    for (leave, answer) in [
        (key(KeyCode::Tab), None),
        (Event::FocusLost, None),
        (key(KeyCode::Char('q')), Some(SessionEffect::Quit)),
    ] {
        let drafts = Drafts::default();
        let mut root = written(&drafts);
        send(&mut root, &drafts, [control_g()]);
        assert!(!root.commit.editing());

        assert_eq!(root.session_event(leave.clone(), of(&drafts)), answer);
        let saved = drafts.slot.borrow().clone();
        assert!(
            saved.is_some_and(|saved| saved.subject == "(tui): keep drafts"
                && saved.properties[0].text == "Leaving should not lose a message."),
            "{leave:?}: {:?}",
            drafts.writes.borrow()
        );
    }
}

#[test]
fn enter_leaves_a_saved_draft_alone_while_a_new_message_is_kept()
-> Result<(), Box<dyn std::error::Error>> {
    let drafts = Drafts::default();
    let mut root = written(&drafts);
    root.session_event(Event::FocusLost, of(&drafts));
    let mut next = new_root(InitialPage::Commit, of(&drafts), Vec::new());
    send(
        &mut next,
        &drafts,
        [key(KeyCode::Char('c')), key(KeyCode::Down), control_g()],
    );
    let terminal = draw(&mut next)?;
    let page = rendered(&terminal);
    assert!(shows_staging(&terminal), "{page}");
    assert!(!page.contains("Saved draft"), "{page}");

    send(&mut next, &drafts, [key(KeyCode::Enter)]);
    assert!(!next.commit.editing(), "enter resumed the saved draft");
    send(&mut next, &drafts, [control_g(), key(KeyCode::Enter)]);
    assert!(
        rendered(&draw(&mut next)?).contains("fix(scope): description"),
        "the kept picker chose fix"
    );
    Ok(())
}

#[test]
fn a_changing_draft_is_written_at_most_once_every_500ms() {
    let drafts = Drafts::default();
    let clock = FakeClock::default();
    let host = HostContext {
        clock: Box::new(clock.clone()),
        ..HostContext::default()
    };
    let mut root = Root::new(InitialPage::Commit, of(&drafts), Vec::new(), host);
    let subject = || {
        drafts
            .slot
            .borrow()
            .as_ref()
            .map(|saved| saved.subject.clone())
    };
    send(
        &mut root,
        &drafts,
        [key(KeyCode::Enter), Event::Paste("a".into())],
    );
    assert_eq!(*drafts.writes.borrow(), ["save"]);
    assert_eq!(subject().as_deref(), Some("a"));

    clock.advance(Duration::from_millis(499));
    send(&mut root, &drafts, [Event::Paste("b".into())]);
    assert_eq!(
        *drafts.writes.borrow(),
        ["save"],
        "499ms after the last write"
    );

    clock.advance(Duration::from_millis(1));
    send(&mut root, &drafts, [Event::Paste("c".into())]);
    assert_eq!(*drafts.writes.borrow(), ["save", "save"], "500ms after it");
    assert_eq!(subject().as_deref(), Some("abc"));

    send(&mut root, &drafts, [Event::Paste("d".into())]);
    assert_eq!(drafts.writes.borrow().len(), 2, "the wait starts again");
    send(&mut root, &drafts, [Event::FocusLost]);
    assert_eq!(drafts.writes.borrow().len(), 3, "leaving writes at once");
    assert_eq!(subject().as_deref(), Some("abcd"));
}
