mod input;
mod navigation;
mod overlay;
mod palette;
mod render;

use std::path::PathBuf;

use gitserious_app::{
    AuthoredCommit, CommitOutput, CommitWorkspace, ConfigurationWorkspace, ProjectWorkspace,
    SubmitError,
};
use gitserious_manpage::ManPage;

use crate::driver::host::HostContext;
use crate::pages::commit::{CommitRequest, CommitView};
use crate::pages::config::{ConfigCommand, ConfigView};
use crate::pages::help::HelpView;
use crate::pages::home::{HomeRequest, HomeView};
use crate::ui::components::confirmation_dialog::ConfirmationDialog;
pub(crate) use input::InputMode;
use navigation::{Section, Tabs};
use overlay::Overlay;
pub(crate) use palette::PaletteItem;

/// The page a unified session shows first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InitialPage {
    Home,
    Commit,
    Config,
    /// Help, on the page of the named command, or the overview for none.
    Help {
        command: Option<String>,
    },
}

/// The application capabilities the unified TUI uses.
#[derive(Clone, Copy)]
pub struct Capabilities<'a> {
    pub commit: &'a dyn CommitWorkspace,
    pub config: &'a dyn ConfigurationWorkspace,
    pub project: &'a dyn ProjectWorkspace,
}

/// What only the session loop can do after an event.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SessionEffect {
    /// Hand the approved commit to Git, which may need the terminal.
    SubmitCommit(AuthoredCommit),
    /// Open `gitserious.toml` in Git's editor, which takes the terminal.
    EditPolicy,
    /// Put the text on the clipboard.
    Copy(String),
    Quit,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Action {
    Select(Section),
    Home(HomeRequest),
    Commit(CommitRequest),
    Config(ConfigCommand),
    Initialize,
    Copy(String),
    Quit,
}

pub(crate) struct Root {
    section: Section,
    /// The home directory Config is rebuilt with.
    home_directory: Option<PathBuf>,
    config: ConfigView,
    commit: CommitView,
    home: HomeView,
    overlay: Option<Overlay>,
    quit_dialog: ConfirmationDialog,
    help: HelpView,
    tabs: Tabs,
    too_small: bool,
}

impl Root {
    pub(crate) fn new(
        entry: InitialPage,
        capabilities: Capabilities<'_>,
        pages: Vec<ManPage>,
        host: HostContext,
    ) -> Self {
        let (section, help) = match entry {
            InitialPage::Home => (Section::Home, HelpView::new(pages)),
            InitialPage::Commit => (Section::Commit, HelpView::new(pages)),
            InitialPage::Config => (Section::Config, HelpView::new(pages)),
            InitialPage::Help { command } => (Section::Help, HelpView::at(pages, command)),
        };
        let mut root = Self {
            section,
            config: ConfigView::new(capabilities.config, host.home.clone()),
            commit: CommitView::new(host.home.clone(), host.clock),
            home_directory: host.home,
            home: HomeView::new(capabilities.project),
            overlay: None,
            quit_dialog: ConfirmationDialog::default(),
            help,
            tabs: Tabs::default(),
            too_small: false,
        };
        if section == Section::Commit {
            root.commit.observe(&capabilities.project.overview());
            root.commit.launch(capabilities.commit);
        } else {
            root.enter(section, capabilities);
        }
        root
    }

    /// Rereads what the open page shows from Git and the project, keeping its notice, its
    /// selection, and any open editor, as when the terminal regains focus.
    fn reread(&mut self, capabilities: Capabilities<'_>) {
        match self.section {
            Section::Commit => {
                self.commit.refresh(capabilities.commit);
                self.commit.observe(&capabilities.project.overview());
            }
            Section::Home => self.home.refresh(capabilities.project),
            Section::Config | Section::Help => {}
        }
    }

    /// Arrives at `section` the same way a tab, a click, or the launch does.
    fn enter(&mut self, section: Section, capabilities: Capabilities<'_>) {
        if self.section == Section::Commit && section != Section::Commit {
            self.commit.persist(capabilities.commit, true);
        }
        self.section = section;
        match section {
            Section::Commit => {
                self.commit.refresh(capabilities.commit);
                self.commit.observe(&capabilities.project.overview());
            }
            Section::Home => self.home.enter(capabilities.project),
            Section::Help => self.help.enter(),
            Section::Config => {}
        }
    }

    fn execute(&mut self, action: Action, capabilities: Capabilities<'_>) -> Option<Action> {
        match action {
            Action::Select(section) => self.enter(section, capabilities),
            Action::Home(HomeRequest::GoToCommit) => self.enter(Section::Commit, capabilities),
            Action::Home(HomeRequest::Initialized) => {
                // Config loaded the project before it existed.
                self.config = ConfigView::new(capabilities.config, self.home_directory.clone());
                if self.home.take_return_to_commit() {
                    self.enter(Section::Commit, capabilities);
                }
            }
            Action::Commit(CommitRequest::Initialize) => {
                self.section = Section::Home;
                self.home
                    .initialize_for_commit(capabilities.project, capabilities.config);
            }
            Action::Home(HomeRequest::Initialize) | Action::Initialize => {
                self.section = Section::Home;
                self.home.offer_initialization(capabilities.config);
            }
            Action::Commit(request) => {
                let handed_back = self.commit.run(request, capabilities.commit);
                self.commit.observe(&capabilities.project.overview());
                return handed_back.map(Action::Commit);
            }
            Action::Config(command) => {
                let request = self.config.run(command, capabilities.config);
                return self.config_request(request, capabilities);
            }
            Action::Copy(text) => return Some(Action::Copy(text)),
            Action::Quit => {
                if self.commit.has_unsaved_work() {
                    self.overlay = Some(Overlay::QuitConfirm);
                } else {
                    return Some(Action::Quit);
                }
            }
        }
        None
    }

    /// Shows Commit Git's answer to the submitted commit.
    pub(crate) fn conclude_submission(
        &mut self,
        result: Result<CommitOutput, SubmitError>,
        capabilities: Capabilities<'_>,
    ) {
        self.commit.conclude_submission(capabilities.commit, result);
    }

    /// Shows Commit how Git's editor left `gitserious.toml`, then rereads what the project
    /// lacks.
    pub(crate) fn conclude_policy_edit(
        &mut self,
        edited: Result<(), String>,
        capabilities: Capabilities<'_>,
    ) {
        self.commit
            .conclude_policy_edit(capabilities.commit, edited);
        self.commit.observe(&capabilities.project.overview());
    }
}

#[cfg(test)]
mod tests;
