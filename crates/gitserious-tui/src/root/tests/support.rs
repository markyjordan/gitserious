use super::*;

pub(super) fn of<T>(services: &T) -> Capabilities<'_>
where
    T: CommitWorkspace + ConfigurationWorkspace + ProjectWorkspace,
{
    Capabilities {
        commit: services,
        config: services,
        project: services,
    }
}

/// A root opened at `entry` on a host with no home directory.
pub(super) fn new_root(
    entry: InitialPage,
    capabilities: Capabilities<'_>,
    pages: Vec<ManPage>,
) -> Root {
    Root::new(entry, capabilities, pages, HostContext::default())
}

pub(super) struct Services;
impl ConfigurationWorkspace for Services {
    fn load_library(&self) -> Result<LibraryDraft, String> {
        Ok(LibraryDraft::from_configuration(
            GlobalConfiguration::default(),
        ))
    }
    fn save_library(&self, _: &LibraryDraft) -> Result<LibraryDraft, String> {
        Err("test save unavailable".into())
    }
    fn load_project(&self) -> Result<ProjectSnapshot, String> {
        Ok(ProjectSnapshot::new(
            RepositoryRoot::new(std::env::temp_dir()).map_err(|error| error.to_string())?,
            None,
        ))
    }
    fn library_taxonomies(&self) -> Result<Vec<gitserious_core::Taxonomy>, String> {
        Ok(Vec::new())
    }
    fn library_path(&self) -> std::path::PathBuf {
        "/home/tester/.config/gitserious/config.toml".into()
    }
}
impl ProjectWorkspace for Services {
    fn overview(&self) -> ProjectOverview {
        ProjectOverview::Uninitialized { root: fresh_root() }
    }
    fn initialize(&self, _: &ProjectConfiguration) -> Result<(), String> {
        Err("test initialize unavailable".into())
    }
}

impl CommitWorkspace for Services {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        Ok(RepositoryStatus {
            root: RepositoryRoot::new(std::env::temp_dir()).map_err(|error| error.to_string())?,
            branch: BranchState::Unborn("main".into()),
            entries: Vec::new(),
            operation: None,
        })
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        commit::built_in_context()
    }
    fn submit_commit(
        &self,
        _: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        Err(SubmitError::Failed("test submit unavailable".into()))
    }
}

pub(super) struct Unavailable;

impl ConfigurationWorkspace for Unavailable {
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

impl ProjectWorkspace for Unavailable {
    fn overview(&self) -> ProjectOverview {
        ProjectOverview::Unavailable {
            directory: fresh_root().as_path().to_path_buf(),
            error: "repository unavailable".into(),
            missing: None,
        }
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Services.initialize(configuration)
    }
}

impl CommitWorkspace for Unavailable {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        Err("repository unavailable".into())
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        Err("repository unavailable".into())
    }
    fn submit_commit(
        &self,
        authored: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        CommitWorkspace::submit_commit(&Services, authored)
    }
}

pub(super) fn fresh_root() -> RepositoryRoot {
    let filesystem_root = std::env::temp_dir()
        .ancestors()
        .last()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    RepositoryRoot::new(filesystem_root.join("fresh"))
        .unwrap_or_else(|error| unreachable!("the filesystem root is absolute: {error}"))
}

/// A workspace whose Home state follows initialization.
pub(super) struct HomeWorkspace {
    pub(super) state: RefCell<ProjectOverview>,
    pub(super) created: RefCell<Option<ProjectConfiguration>>,
    pub(super) failure: Option<&'static str>,
    pub(super) library: Result<Vec<gitserious_core::Taxonomy>, String>,
}

impl HomeWorkspace {
    pub(super) fn new(state: ProjectOverview) -> Self {
        Self {
            state: RefCell::new(state),
            created: RefCell::new(None),
            failure: None,
            library: Ok(Vec::new()),
        }
    }
}

impl ConfigurationWorkspace for HomeWorkspace {
    fn load_library(&self) -> Result<LibraryDraft, String> {
        Services.load_library()
    }
    fn save_library(&self, _: &LibraryDraft) -> Result<LibraryDraft, String> {
        Err("Project preview must never save.".into())
    }
    fn load_project(&self) -> Result<ProjectSnapshot, String> {
        let state = self.state.borrow();
        let root = match &*state {
            ProjectOverview::Uninitialized { root } | ProjectOverview::Initialized { root, .. } => {
                root.clone()
            }
            _ => return Err("No Git repository.".into()),
        };
        Ok(ProjectSnapshot::new(root, self.created.borrow().clone()))
    }
    fn library_taxonomies(&self) -> Result<Vec<gitserious_core::Taxonomy>, String> {
        self.library.clone()
    }
    fn library_path(&self) -> std::path::PathBuf {
        Services.library_path()
    }
}

/// Commit follows the project state: no status without a repository, no authoring without a
/// project.
impl CommitWorkspace for HomeWorkspace {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        match &*self.state.borrow() {
            ProjectOverview::NoRepository { .. } => Err("not a git repository".into()),
            ProjectOverview::Unavailable { error, .. } => Err(error.clone()),
            _ => Services.repository_status(),
        }
    }
    fn prepare_commit(&self) -> Result<CommitAuthoringContext, String> {
        match &*self.state.borrow() {
            ProjectOverview::Initialized { .. } => Services.prepare_commit(),
            _ => Err("gitserious is not initialized".into()),
        }
    }
    fn submit_commit(
        &self,
        authored: &gitserious_app::AuthoredCommit,
    ) -> Result<CommitOutput, SubmitError> {
        Services.submit_commit(authored)
    }
}
impl ProjectWorkspace for HomeWorkspace {
    fn overview(&self) -> ProjectOverview {
        self.state.borrow().clone()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        if let Some(failure) = self.failure {
            return Err(failure.into());
        }
        *self.state.borrow_mut() = ProjectOverview::Initialized {
            root: fresh_root(),
            default: configuration.default_taxonomy().clone(),
            version: Some(TaxonomyVersion::V1),
            policy_untracked: true,
        };
        *self.created.borrow_mut() = Some(configuration.clone());
        Ok(())
    }
}

pub(super) fn home_screen(
    workspace: &HomeWorkspace,
    width: u16,
    height: u16,
) -> Result<(Root, Terminal<TestBackend>), Box<dyn std::error::Error>> {
    let mut root = new_root(InitialPage::Home, of(workspace), Vec::new());
    let mut terminal = Terminal::new(TestBackend::new(width, height))?;
    terminal.draw(|frame| root.render(frame))?;
    Ok((root, terminal))
}

pub(super) fn row_of(text: &str, needle: &str) -> Option<usize> {
    text.lines().position(|row| row.contains(needle))
}

pub(super) fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
/// Opens the Library and creates a taxonomy with Enter on its `+ new taxonomy` row, which
/// follows the built-ins.
pub(super) fn new_taxonomy_keys() -> Vec<Event> {
    std::iter::once(key(KeyCode::Char('2')))
        .chain(
            std::iter::repeat_with(|| key(KeyCode::Down))
                .take(gitserious_core::built_in_taxonomies().len()),
        )
        .chain([key(KeyCode::Enter)])
        .collect()
}

/// A page on `topic` whose one section, LINES, lists `count` numbered lines, under a header
/// that names its page.
pub(super) fn numbered(topic: Option<&str>, count: usize) -> man::ManPage {
    man::ManPage {
        topic: topic.map(str::to_owned),
        frame: frame(topic),
        sections: vec![man::Section {
            heading: "LINES".into(),
            body: man::Body::Lines((1..=count).map(|number| format!("line {number}")).collect()),
        }],
    }
}

/// The column and row where `needle` first appears on screen.
pub(super) fn position(terminal: &Terminal<TestBackend>, needle: &str) -> Option<(u16, u16)> {
    rendered(terminal).lines().enumerate().find_map(|(y, row)| {
        let x = row.find(needle)?;
        Some((
            u16::try_from(row[..x].chars().count()).ok()?,
            u16::try_from(y).ok()?,
        ))
    })
}

pub(super) fn rendered(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(usize::from(terminal.size().map_or(60, |size| size.width)))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The four root pages, with `overview` numbered lines on the first.
pub(super) fn pages(overview: usize) -> Vec<man::ManPage> {
    vec![
        numbered(None, overview),
        numbered(Some("init"), 1),
        numbered(Some("config"), 1),
        numbered(Some("commit"), 1),
    ]
}

/// The header and footer of the page on `topic`.
pub(super) fn frame(topic: Option<&str>) -> man::Frame {
    man::Frame {
        page: man::Reference {
            name: topic.map_or_else(
                || "gitserious".to_owned(),
                |topic| format!("gitserious-{topic}"),
            ),
            section: 1,
        },
        manual: "Gitserious Manual".into(),
        source: "gitserious 0.1.0".into(),
        date: "2026-12-03".into(),
    }
}

/// The title a `numbered` page's header opens with: `GITSERIOUS(1)`, or `GITSERIOUS-INIT(1)`.
pub(super) fn title(topic: Option<&str>) -> String {
    let page = topic.map_or_else(
        || "gitserious".to_owned(),
        |topic| format!("gitserious-{topic}"),
    );
    format!("{}(1)", page.to_uppercase())
}

/// How many rows a `numbered` page is scrolled, from the first numbered line on screen. Its
/// header, the blank row under it, and its heading come before `line 1`.
pub(super) fn page_scroll(terminal: &Terminal<TestBackend>) -> Option<usize> {
    rendered(terminal)
        .lines()
        .skip(4)
        .enumerate()
        .find_map(|(row, content)| {
            let line = content.split('│').nth(1)?.trim().strip_prefix("line ")?;
            (line.parse::<usize>().ok()? + 2).checked_sub(row)
        })
}

/// The first content row, right of the sidebar's rule.
/// The first word of the page's top row, which names a `numbered` page.
pub(super) fn top(terminal: &Terminal<TestBackend>) -> Option<String> {
    rendered(terminal)
        .lines()
        .nth(4)
        .and_then(|row| row.split('│').nth(1))
        .and_then(|content| content.split_whitespace().next())
        .map(str::to_owned)
}

/// The last row of the body the shell frame gives a page on a terminal `height` rows tall,
/// above the blank row, the footer, and the margin.
pub(super) const fn last_body_row(height: u16) -> u16 {
    height - 4
}

/// The last row that shows anything, which is the footer.
pub(super) fn footer(terminal: &Terminal<TestBackend>) -> String {
    rendered(terminal)
        .lines()
        .rfind(|row| !row.trim().is_empty())
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn click(area: Rect) -> Event {
    Event::Mouse(event::MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x + 1,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    })
}

/// A workspace whose staged changes are ready to author.
pub(super) struct Ready;

impl ConfigurationWorkspace for Ready {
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

impl ProjectWorkspace for Ready {
    fn overview(&self) -> ProjectOverview {
        Services.overview()
    }
    fn initialize(&self, configuration: &ProjectConfiguration) -> Result<(), String> {
        Services.initialize(configuration)
    }
}

impl CommitWorkspace for Ready {
    fn repository_status(&self) -> Result<RepositoryStatus, String> {
        let change = |path: &str, index, worktree| gitserious_app::StatusEntry {
            path: path.into(),
            original_path: None,
            index,
            worktree,
            untracked: false,
            conflicted: false,
            submodule: "N...".into(),
        };
        Ok(RepositoryStatus {
            entries: vec![
                change("src/net/retry.rs", 'M', '.'),
                change("tests/retry.rs", 'A', '.'),
                change("README.md", '.', 'M'),
            ],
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
}

pub(super) const OPEN: [&str; 4] = ["Open Home", "Open Commit", "Open Config", "Open Help"];

pub(super) fn palette(root: &Root) -> Vec<String> {
    root.palette_items()
        .into_iter()
        .map(|item| item.label)
        .collect()
}

pub(super) fn listing(extra: &[&str]) -> Vec<String> {
    OPEN.iter()
        .chain(extra)
        .chain(&["Quit"])
        .map(|label| (*label).to_owned())
        .collect()
}

/// Runs the palette command whose label contains `query`.
pub(super) fn run(
    root: &mut Root,
    workspace: &(impl CommitWorkspace + ConfigurationWorkspace + ProjectWorkspace),
    query: &str,
) -> Option<Action> {
    root.handle_event(key(KeyCode::Char('/')), of(workspace));
    root.handle_event(Event::Paste(query.into()), of(workspace));
    root.handle_event(key(KeyCode::Enter), of(workspace))
}

pub(super) fn modified(code: KeyCode, modifiers: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

pub(super) fn draw(root: &mut Root) -> Result<Terminal<TestBackend>, Box<dyn std::error::Error>> {
    let mut terminal = Terminal::new(TestBackend::new(100, 30))?;
    terminal.draw(|frame| root.render(frame))?;
    Ok(terminal)
}

pub(super) fn control_g() -> Event {
    modified(KeyCode::Char('g'), KeyModifiers::CONTROL)
}

/// Whether a row of the body, past the frame's two-column margin, reads `text`.
pub(super) fn shows_row(terminal: &Terminal<TestBackend>, text: &str) -> bool {
    rendered(terminal)
        .lines()
        .any(|row| row.trim_end().strip_prefix("  ") == Some(text))
}

pub(super) fn shows_staging(terminal: &Terminal<TestBackend>) -> bool {
    let page = rendered(terminal);
    page.lines().any(|row| row.starts_with("   STAGE  "))
        && page.contains("  ctrl+g back")
        && !page.contains("Repository:")
        && !page.contains('[')
}

/// Writes a feat commit on the Commit page the way a user does, from the overview to
/// its review.
pub(super) fn review_a_commit(root: &mut Root) {
    let events = [
        key(KeyCode::Enter),
        key(KeyCode::Enter),
        Event::Paste(": open the commit page".into()),
        key(KeyCode::Down),
        Event::Paste("reviewed intent".into()),
        key(KeyCode::Down),
        Event::Paste("reviewed decision".into()),
        modified(KeyCode::Char('s'), KeyModifiers::CONTROL),
    ];
    for event in events {
        assert_eq!(root.handle_event(event, of(&Ready)), None);
    }
}

/// Reviews a feat commit and approves it, returning what the review's enter asks of the
/// root.
pub(super) fn approve_a_commit(root: &mut Root) -> Option<Action> {
    review_a_commit(root);
    root.handle_event(key(KeyCode::Enter), of(&Ready))
}

/// A root on the Commit page, reached from Home so the launch never opens the editor.
pub(super) fn on_commit_page(
    workspace: &(impl CommitWorkspace + ConfigurationWorkspace + ProjectWorkspace),
) -> Root {
    let mut root = new_root(InitialPage::Home, of(workspace), Vec::new());
    root.execute(Action::Select(Section::Commit), of(workspace));
    root
}

/// A root on Commit that retains a rejected review, with `workspace` behind it.
pub(super) fn rejected_review_with(
    workspace: &(impl CommitWorkspace + ConfigurationWorkspace + ProjectWorkspace),
) -> Root {
    let mut root = on_commit_page(workspace);
    assert_eq!(
        approve_a_commit(&mut root),
        Some(Action::Commit(CommitRequest::Submit))
    );
    root.commit
        .conclude_submission(workspace, Err(SubmitError::Failed("hook rejected".into())));
    root
}

/// A root on `section` that retains a reviewed commit Git rejected.
pub(super) fn rejected_review_on(section: Section) -> Root {
    let mut root = rejected_review_with(&Services);
    root.execute(Action::Select(section), of(&Services));
    assert_eq!(root.section, section);
    root
}

pub(super) fn commit_page(root: &Root) -> (Option<String>, Option<RepositoryStatus>) {
    (
        root.commit.blocker().map(str::to_owned),
        root.commit.snapshot().cloned(),
    )
}

/// Opens a search, types `query` and searches with enter.
pub(super) fn search(root: &mut Root, query: &str) {
    let services = Services;
    root.handle_event(key(KeyCode::Char('/')), of(&services));
    for character in query.chars() {
        root.handle_event(key(KeyCode::Char(character)), of(&services));
    }
    root.handle_event(key(KeyCode::Enter), of(&services));
}
