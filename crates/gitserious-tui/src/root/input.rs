use ratatui::crossterm::event::{
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

use super::navigation::Section;
use super::{Action, Capabilities, Root, SessionEffect};
use crate::commit::CommitRequest;
use crate::config::{ConfigRequest, ConfigView, RootKeys};

/// How the open page shares the keyboard with the root, which asks before routing a key.
/// The root's keys are tab and shift+tab, which switch pages, esc, which goes Home or quits
/// from Home, q, which quits, and /, which opens the palette.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InputMode {
    /// The root's keys come first, except esc when the page keeps it to close what it has
    /// open, and / when the page keeps it to search.
    Browse { keeps_esc: bool, keeps_slash: bool },
    /// An editor takes every key but tab and shift+tab, which still switch pages.
    EditorAllowTabs,
    /// The page takes every key, as while a query is typed. Ctrl+c, tab clicks, and a
    /// too-small terminal stay the root's.
    Captured,
    /// The page's modal takes every event before the root sees it.
    Exclusive,
}

impl Root {
    /// How the open page shares the keyboard with the root.
    fn input_mode(&self) -> InputMode {
        match self.section {
            Section::Home => self.home.input_mode(),
            Section::Help => self.help.input_mode(),
            Section::Commit => self.commit.input_mode(),
            Section::Config => InputMode::Browse {
                keeps_esc: false,
                keeps_slash: false,
            },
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
            Action::Select(_) | Action::Home(_) | Action::Commit(_) | Action::Initialize => None,
        }
    }

    /// Routes `event` in order: key releases are dropped, then an open root overlay,
    /// an open page modal, a too-small terminal, tab clicks, the root's keys, and
    /// finally the page take it. The open page's input mode decides which of the root's
    /// keys come before it.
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
            self.commit.modal_event(&event);
            return None;
        }
        if self.too_small && self.section == Section::Config && self.config.modal() {
            return None;
        }
        if self.section == Section::Config && self.config.modal() {
            return self.config_event(event, capabilities);
        }
        if let Event::Mouse(mouse) = &event
            && !self.too_small
        {
            if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some(section) = self.tabs.at(mouse.column, mouse.row)
            {
                return self.execute(Action::Select(section), capabilities);
            }
            if self.section == Section::Help {
                self.help.mouse(*mouse);
            }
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
            if self.section == Section::Config {
                match (self.config.root_keys(), key.code) {
                    (RootKeys::Navigation, KeyCode::Tab | KeyCode::BackTab) => {
                        return self.execute(
                            Action::Select(self.section.next(key.code == KeyCode::BackTab)),
                            capabilities,
                        );
                    }
                    (RootKeys::Navigation, KeyCode::Esc) => {
                        return self.execute(Action::Select(Section::Home), capabilities);
                    }
                    (RootKeys::Navigation, KeyCode::Char('q')) => {
                        return self.execute(Action::Quit, capabilities);
                    }
                    _ => {}
                }
            } else {
                match (mode, key.code) {
                    (
                        InputMode::Browse { .. } | InputMode::EditorAllowTabs,
                        KeyCode::Tab | KeyCode::BackTab,
                    ) => {
                        return self.execute(
                            Action::Select(self.section.next(key.code == KeyCode::BackTab)),
                            capabilities,
                        );
                    }
                    (
                        InputMode::Browse {
                            keeps_esc: false, ..
                        },
                        KeyCode::Esc,
                    ) if self.section != Section::Home => {
                        return self.execute(Action::Select(Section::Home), capabilities);
                    }
                    (
                        InputMode::Browse {
                            keeps_esc: false, ..
                        },
                        KeyCode::Esc,
                    )
                    | (InputMode::Browse { .. }, KeyCode::Char('q')) => {
                        return self.execute(Action::Quit, capabilities);
                    }
                    (
                        InputMode::Browse {
                            keeps_slash: false, ..
                        },
                        KeyCode::Char('/'),
                    ) => {
                        self.open_palette();
                        return None;
                    }
                    _ => {}
                }
                match self.section {
                    Section::Home => {
                        let request = self.home.key(*key, capabilities.project)?;
                        return self.execute(Action::Home(request), capabilities);
                    }
                    Section::Commit if mode == InputMode::EditorAllowTabs => {
                        return self.commit_event(event, capabilities);
                    }
                    Section::Commit => {
                        let request = self.commit.key(*key)?;
                        return self.execute(Action::Commit(request), capabilities);
                    }
                    Section::Help => self.help.key(*key),
                    Section::Config => {}
                }
            }
        }
        match self.section {
            Section::Config => self.config_event(event, capabilities),
            Section::Commit if !self.too_small => self.commit_event(event, capabilities),
            Section::Home | Section::Commit | Section::Help => None,
        }
    }

    fn commit_event(&mut self, event: Event, capabilities: Capabilities<'_>) -> Option<Action> {
        let request = self.commit.event(event);
        self.commit.persist(capabilities.commit, false);
        let request = request?;
        self.execute(Action::Commit(request), capabilities)
    }

    fn config_event(&mut self, event: Event, capabilities: Capabilities<'_>) -> Option<Action> {
        match self.config.handle_event(event, capabilities.config) {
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
