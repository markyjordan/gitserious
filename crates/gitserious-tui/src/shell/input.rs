use ratatui::crossterm::event::{
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

use super::navigation::Section;
use super::{Action, Capabilities, Root, SessionEffect};
use crate::pages::commit::CommitRequest;
use crate::pages::config::{ConfigRequest, ConfigView};

/// How the open page shares the keyboard with the root, which asks before routing a key.
/// The root's keys are tab and shift+tab, which switch pages, esc, which goes Home or quits
/// from Home, q, which quits, and /, which opens the palette.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InputMode {
    /// The root's keys come first, except esc when the page keeps it to close what it has
    /// open, and / when the page keeps it for its own search or palette.
    Browse { keeps_esc: bool, keeps_slash: bool },
    /// An editor takes every key but tab and shift+tab, which still switch pages.
    EditorAllowTabs,
    /// The page takes every key, as while a query is typed. Ctrl+c, tab clicks, and a
    /// too-small terminal stay the root's.
    Captured,
    /// The page's modal takes every event before the root sees it.
    Exclusive,
}

impl InputMode {
    /// Whether the root answers `code`, one of its own keys, before the page.
    fn root_first(self, code: KeyCode) -> bool {
        match self {
            Self::Browse {
                keeps_esc,
                keeps_slash,
            } => match code {
                KeyCode::Esc => !keeps_esc,
                KeyCode::Char('/') => !keeps_slash,
                _ => true,
            },
            Self::EditorAllowTabs => matches!(code, KeyCode::Tab | KeyCode::BackTab),
            Self::Captured | Self::Exclusive => false,
        }
    }
}

impl Root {
    /// How the open page shares the keyboard with the root.
    pub(super) fn input_mode(&self) -> InputMode {
        match self.section {
            Section::Home => self.home.input_mode(),
            Section::Help => self.help.input_mode(),
            Section::Commit => self.commit.input_mode(),
            Section::Config => self.config.input_mode(),
        }
    }

    /// Handles `event` and returns what only the session loop can do.
    pub(crate) fn session_event(
        &mut self,
        event: Event,
        capabilities: Capabilities<'_>,
    ) -> Option<SessionEffect> {
        match self.handle_event(event, capabilities)? {
            Action::Quit => {
                self.commit.persist(capabilities.commit, true);
                Some(SessionEffect::Quit)
            }
            Action::Commit(CommitRequest::Submit) => {
                self.commit.submit().map(SessionEffect::SubmitCommit)
            }
            Action::Commit(CommitRequest::EditPolicy) => Some(SessionEffect::EditPolicy),
            Action::Copy(text) => Some(SessionEffect::Copy(text)),
            Action::Select(_)
            | Action::Home(_)
            | Action::Commit(_)
            | Action::Config(_)
            | Action::Initialize => None,
        }
    }

    /// Routes `event` in order: key releases are dropped, then an open root overlay, an
    /// Exclusive page, tab clicks, ctrl+c, a too-small terminal, the root's keys that the
    /// page's input mode puts first, and finally the page take it.
    pub(super) fn handle_event(
        &mut self,
        event: Event,
        capabilities: Capabilities<'_>,
    ) -> Option<Action> {
        if matches!(&event, Event::Key(key) if key.kind == KeyEventKind::Release) {
            return None;
        }
        if matches!(event, Event::FocusGained) {
            self.reread(capabilities);
            return None;
        }
        if matches!(event, Event::FocusLost) {
            self.commit.persist(capabilities.commit, true);
            return None;
        }
        if self.overlay.is_some() {
            return self.handle_overlay(event, capabilities);
        }
        let mode = self.input_mode();
        if mode == InputMode::Exclusive {
            return self.page_event(event, mode, capabilities);
        }
        if let Event::Mouse(mouse) = &event
            && !self.too_small
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && let Some(section) = self.tabs.at(mouse.column, mouse.row)
        {
            return self.execute(Action::Select(section), capabilities);
        }
        if let Event::Key(key) = &event {
            let control = key.modifiers.contains(KeyModifiers::CONTROL);
            if control && key.code == KeyCode::Char('c') {
                if self.section == Section::Help
                    && !self.too_small
                    && let Some(text) = self.help.copy()
                {
                    return self.execute(Action::Copy(text), capabilities);
                }
                return self.execute(Action::Quit, capabilities);
            }
            if self.too_small {
                return if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                    self.execute(Action::Quit, capabilities)
                } else {
                    None
                };
            }
            if mode.root_first(key.code) {
                match key.code {
                    KeyCode::Tab | KeyCode::BackTab => {
                        return self.execute(
                            Action::Select(self.section.next(key.code == KeyCode::BackTab)),
                            capabilities,
                        );
                    }
                    KeyCode::Esc if self.section != Section::Home => {
                        return self.execute(Action::Select(Section::Home), capabilities);
                    }
                    KeyCode::Char('q') | KeyCode::Esc => {
                        return self.execute(Action::Quit, capabilities);
                    }
                    KeyCode::Char('/') => {
                        self.open_palette();
                        return None;
                    }
                    _ => {}
                }
            }
        }
        self.page_event(event, mode, capabilities)
    }

    /// Hands `event` to the open page, which takes it in `mode`.
    fn page_event(
        &mut self,
        event: Event,
        mode: InputMode,
        capabilities: Capabilities<'_>,
    ) -> Option<Action> {
        match (self.section, event) {
            (Section::Home, Event::Key(key)) => {
                let request = self.home.key(key, capabilities.project)?;
                self.execute(Action::Home(request), capabilities)
            }
            (Section::Help, Event::Key(key)) => {
                self.help.key(key);
                None
            }
            (Section::Help, Event::Mouse(mouse)) if !self.too_small => {
                self.help.mouse(mouse);
                None
            }
            (Section::Commit, event) if mode == InputMode::Exclusive => {
                self.commit.modal_event(&event);
                None
            }
            (Section::Commit, Event::Key(key)) if matches!(mode, InputMode::Browse { .. }) => {
                let request = self.commit.key(key)?;
                self.execute(Action::Commit(request), capabilities)
            }
            (Section::Commit, event) if !self.too_small => self.commit_event(event, capabilities),
            // Config draws its own modals, which a too-small terminal hides.
            (Section::Config, _) if mode == InputMode::Exclusive && self.too_small => None,
            (Section::Config, event) => self.config_event(event, capabilities),
            (Section::Home | Section::Help | Section::Commit, _) => None,
        }
    }

    fn commit_event(&mut self, event: Event, capabilities: Capabilities<'_>) -> Option<Action> {
        let request = self.commit.event(event);
        self.commit.persist(capabilities.commit, false);
        let request = request?;
        self.execute(Action::Commit(request), capabilities)
    }

    fn config_event(&mut self, event: Event, capabilities: Capabilities<'_>) -> Option<Action> {
        let request = self.config.handle_event(event, capabilities.config);
        self.config_request(request, capabilities)
    }

    /// Does what Config asked of the root after an event or a palette command.
    pub(super) fn config_request(
        &mut self,
        request: Option<ConfigRequest>,
        capabilities: Capabilities<'_>,
    ) -> Option<Action> {
        match request {
            Some(ConfigRequest::Quit) => return self.execute(Action::Quit, capabilities),
            Some(ConfigRequest::Initialize) => {
                self.home.refresh(capabilities.project);
                if self.home.can_initialize() {
                    return self.execute(Action::Initialize, capabilities);
                }
                self.config = ConfigView::new(capabilities.config, self.home_directory.clone());
            }
            None => {}
        }
        None
    }
}
