use std::path::PathBuf;

use crate::ui::components::confirmation_dialog::{
    self, Answer, Confirmation, ConfirmationDialog, REMOVE,
};
use gitserious_app::{
    ConfigurationWorkspace, DraftEdit, LibraryDraft, NodeId, NodeRef, ProjectSnapshot,
    RepositoryRoot,
};
#[cfg(test)]
use gitserious_core::{Taxonomy, TaxonomyId};
use ratatui::Frame;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::layout::{Constraint, Layout, Margin, Rect, Size};
#[cfg(test)]
use ratatui::style::Color;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap,
};

use crate::shell::{InputMode, PaletteItem};
use crate::ui::chrome::frame::{FooterState, Hint, ROOT_HINTS};
use crate::ui::layout::centered_rect;
use crate::ui::theme::{
    MINIMUM_HEIGHT, MINIMUM_WIDTH, MUTED, block_title, focus_frame_style, frame_style,
    section_heading_style, selected_style, theme,
};

#[cfg(test)]
mod alert_tests;
#[cfg(test)]
mod copy_tests;
#[cfg(test)]
mod direct_tests;
#[cfg(test)]
mod library_edit_tests;
mod library_header;
#[cfg(test)]
mod library_keys_tests;
#[cfg(test)]
mod library_lookup;
#[cfg(test)]
mod library_policy_tests;
#[cfg(test)]
mod library_rows_tests;
#[cfg(test)]
mod library_type_tests;
#[cfg(test)]
mod model_check;
mod naming;
mod project_overview;
#[cfg(test)]
mod project_preview_tests;
mod taxonomies;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
use naming::sentence;
use taxonomies::{LibraryAction, Nav, TaxonomiesView};

/// Configuration content hosted by the root in the unified terminal session.
pub(crate) struct ConfigView {
    state: State,
}

impl ConfigView {
    pub(crate) fn new(workspace: &dyn ConfigurationWorkspace, home: Option<PathBuf>) -> Self {
        Self {
            state: State {
                home,
                ..State::new(workspace)
            },
        }
    }

    /// Draws the menu, its rule, and the chosen pane in `area`.
    pub(crate) fn render(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.state.render_at(frame, area);
    }

    /// What the footer says, fitted to `width` columns.
    pub(crate) fn footer_state(&self, width: u16) -> FooterState {
        self.state.footer_state(width)
    }

    /// Routes requests requiring the root's application services.
    pub(crate) fn handle_event(
        &mut self,
        event: Event,
        workspace: &dyn ConfigurationWorkspace,
    ) -> Option<ConfigRequest> {
        if self.state.handle_event(event, workspace) {
            Some(ConfigRequest::Quit)
        } else {
            self.state.root_request.take()
        }
    }

    /// Config's edit form takes every event, and choosing where to copy or confirming a removal
    /// takes every key. Otherwise the root's keys come first.
    pub(crate) fn input_mode(&self) -> InputMode {
        if self.modal() {
            InputMode::Exclusive
        } else if matches!(self.state.screen, Screen::Home)
            && (self.state.editor().is_none() || self.state.editor_view().navigating())
        {
            InputMode::Browse {
                keeps_esc: false,
                keeps_slash: false,
            }
        } else {
            InputMode::Captured
        }
    }

    pub(crate) fn modal(&self) -> bool {
        self.state.editor_view().editing()
    }

    /// The popup the shell frames over Config, if a confirmation or the copy picker is open.
    pub(crate) fn modal_size(&self) -> Option<Size> {
        self.state.modal_size()
    }

    /// Draws the open popup in `inner`, the area inside the shell's frame.
    pub(crate) fn render_modal(&mut self, frame: &mut Frame<'_>, inner: Rect) {
        self.state.render_modal(frame, inner);
    }

    /// Config's palette commands: the selected outline row's offers, each beside the key its
    /// footer hint names, between the page's own commands.
    pub(crate) fn palette_items(&self) -> Vec<PaletteItem<ConfigCommand>> {
        self.state.palette_items()
    }

    /// Runs a palette command and routes what it asks of the root.
    pub(crate) fn run(
        &mut self,
        command: ConfigCommand,
        workspace: &dyn ConfigurationWorkspace,
    ) -> Option<ConfigRequest> {
        if self.state.run(command, workspace) {
            Some(ConfigRequest::Quit)
        } else {
            self.state.root_request.take()
        }
    }
}

/// A command Config lists in the root's palette.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ConfigCommand(Command);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Command {
    /// Presses the key, as the footer hint beside the command names it.
    Press(KeyEvent),
    /// Starts a new Library taxonomy from any row, as enter does on the new taxonomy row.
    NewTaxonomy,
}

impl ConfigCommand {
    fn press(code: KeyCode, modifiers: KeyModifiers) -> Self {
        Self(Command::Press(KeyEvent::new(code, modifiers)))
    }

    const fn new_taxonomy() -> Self {
        Self(Command::NewTaxonomy)
    }
}

/// Actions the unified configuration view delegates to the root.
pub(crate) enum ConfigRequest {
    Initialize,
    Quit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Category {
    Project,
    Taxonomies,
}

impl Category {
    const ALL: [Self; 2] = [Self::Project, Self::Taxonomies];

    const fn index(self) -> usize {
        match self {
            Self::Project => 0,
            Self::Taxonomies => 1,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::Taxonomies => "Library",
        }
    }

    /// The digit that selects the category, its place on the rail.
    const fn digit(self) -> char {
        match self {
            Self::Project => '1',
            Self::Taxonomies => '2',
        }
    }

    const fn next(self) -> Self {
        match self {
            Self::Project => Self::Taxonomies,
            Self::Taxonomies => Self::Project,
        }
    }

    /// The text shown in the sidebar rail before horizontal padding.
    fn rail_label(self) -> String {
        let digits = Self::ALL.len().to_string().len();
        format!("{:>digits$} {}", self.index() + 1, self.label())
    }

    /// The rail width: the widest category label plus two columns of padding on each side.
    fn rail_width() -> u16 {
        let labels: Vec<String> = Self::ALL.into_iter().map(Self::rail_label).collect();
        sidebar_width(labels.iter().map(String::as_str))
    }

    /// The rail row: the location underlined, or the filled cursor while the rail has focus.
    fn rail_row(self, here: bool, focused: bool) -> Paragraph<'static> {
        let pad = " ".repeat(SIDEBAR_PADDING);
        let label = self.rail_label();
        let line = match (here, focused) {
            (true, false) => Line::from(vec![
                Span::raw(pad),
                Span::styled(
                    label,
                    Style::new()
                        .fg(theme().text)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                ),
            ]),
            _ => Line::from(format!("{pad}{label}")),
        };
        Paragraph::new(line).style(match (here, focused) {
            (true, true) => Style::new()
                .fg(theme().ground)
                .bg(theme().cursor)
                .add_modifier(Modifier::BOLD),
            (true, false) => Style::new(),
            (false, _) => Style::new().fg(theme().dim),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HomeFocus {
    Menu,
    Content,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ProjectSection {
    Commit,
    Taxonomies,
    Files,
}

impl ProjectSection {
    const ALL: [Self; 3] = [Self::Commit, Self::Taxonomies, Self::Files];

    const fn index(self) -> usize {
        match self {
            Self::Commit => 0,
            Self::Taxonomies => 1,
            Self::Files => 2,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Commit => "Commit",
            Self::Taxonomies => "Taxonomies",
            Self::Files => "Files",
        }
    }
}

/// Which draft the taxonomy outline edits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Editor {
    Library,
    Project,
}

#[derive(Clone, Copy, Debug)]
enum PendingAction {
    Library(LibraryAction),
    Delete,
}

enum Notice {
    Error(String),
}

impl Notice {
    fn error(message: String) -> Self {
        Self::Error(sentence(&message))
    }
}

#[derive(Clone, Debug)]
enum Screen {
    Home,
    /// Asks before a taxonomy, type, or property leaves the Library.
    ConfirmRemove(NodeId),
}

/// Columns of padding on each side of the widest sidebar label.
const SIDEBAR_PADDING: usize = 2;
/// Outer horizontal padding around the Config content body; each pane adds one column of internal
/// gutter, placing visible content two columns from the sidebar rule and body right edge.
const CONTENT_OUTER_PADDING: u16 = 1;

/// The width of a sidebar padded by `SIDEBAR_PADDING` columns on each side of its widest label.
fn sidebar_width<'a>(labels: impl IntoIterator<Item = &'a str>) -> u16 {
    let widest = labels
        .into_iter()
        .map(|label| Span::raw(label).width())
        .max();
    u16::try_from(widest.unwrap_or(0) + 2 * SIDEBAR_PADDING).unwrap_or(u16::MAX)
}

/// The Config rail's width for its current categories, before the rule that ends it.
#[cfg(test)]
const RAIL_WIDTH: u16 = 13;
/// Where the shell frame puts the body's first column and row.
#[cfg(test)]
const BODY: (u16, u16) = (1, 3);
/// Where the padded body starts on screen, right of the rail, its rule, and one outer padding
/// column; each pane adds one column of internal gutter so content sits two columns from the rule.
#[cfg(test)]
const CONTENT_X: u16 = BODY.0 + RAIL_WIDTH + 1 + 1;

struct State {
    /// The working Library; it holds the configuration it was loaded from.
    global: Option<LibraryDraft>,
    global_error: String,
    project: Option<ProjectSnapshot>,
    /// The project's taxonomies as a draft the read-only outline browses.
    project_outline: Option<LibraryDraft>,
    project_error: String,
    category: Category,
    home_focus: HomeFocus,
    taxonomies: TaxonomiesView,
    /// The read-only outline over the project's installed taxonomies.
    project_taxonomies: TaxonomiesView,
    project_section: ProjectSection,
    screen: Screen,
    status: Option<Notice>,
    dialog: ConfirmationDialog,
    too_small: bool,
    root_request: Option<ConfigRequest>,
    project_area: Rect,
    tab_areas: [Rect; 2],
    library_path: PathBuf,
    /// The directory the Library header shortens to `~`.
    home: Option<PathBuf>,
}

impl State {
    fn new(workspace: &dyn ConfigurationWorkspace) -> Self {
        let (global, global_error) = split_result(workspace.load_library());
        let (project, project_error) = split_result(workspace.load_project());
        Self {
            global,
            global_error,
            project_outline: outline(project.as_ref()),
            project,
            project_error,
            category: Category::Project,
            home_focus: HomeFocus::Menu,
            taxonomies: TaxonomiesView::default(),
            project_taxonomies: TaxonomiesView::read_only(),
            project_section: ProjectSection::Commit,
            screen: Screen::Home,
            status: None,
            dialog: ConfirmationDialog::default(),
            too_small: false,
            root_request: None,
            project_area: Rect::default(),
            tab_areas: [Rect::default(); 2],
            library_path: workspace.library_path(),
            home: None,
        }
    }

    /// The question the current screen asks, if it is a confirmation. Its choices drive the
    /// dialog's keys and buttons and the footer's hints.
    fn confirmation(&self) -> Option<Confirmation<'static>> {
        let (title, message, choices) = match &self.screen {
            Screen::ConfirmRemove(node) => {
                let library = self.editor_draft()?;
                match library.node(node)? {
                    NodeRef::Taxonomy(taxonomy) => (
                        "Delete Taxonomy",
                        format!("Delete taxonomy \"{}\" from the Library?", taxonomy.name()),
                        REMOVE,
                    ),
                    NodeRef::Type { commit_type, .. } => (
                        "Remove Type",
                        format!("Remove type \"{}\" from this taxonomy?", commit_type.name()),
                        REMOVE,
                    ),
                    NodeRef::Property {
                        commit_type,
                        property,
                        ..
                    } => (
                        "Remove Property",
                        format!(
                            "Remove property \"{}\" from type \"{}\"?",
                            property.name(),
                            commit_type.name()
                        ),
                        REMOVE,
                    ),
                }
            }
            Screen::Home => return None,
        };
        Some(Confirmation {
            title,
            message,
            choices,
        })
    }

    fn handle_confirmation_event(
        &mut self,
        choices: &[confirmation_dialog::Choice],
        event: &Event,
    ) -> bool {
        let Some(answer) = self.dialog.handle_event(choices, event) else {
            return false;
        };
        self.dialog.invalidate();
        match (self.screen.clone(), answer) {
            (Screen::ConfirmRemove(node), Answer::Confirm) => self.remove(&node),
            _ => self.screen = Screen::Home,
        }
        false
    }

    /// The active outline: Library, or the root's installed project preview.
    fn editor(&self) -> Option<Editor> {
        match self.category {
            Category::Taxonomies => Some(Editor::Library),
            Category::Project if self.project_outline.is_some() => Some(Editor::Project),
            Category::Project => None,
        }
    }

    fn editor_view(&self) -> &TaxonomiesView {
        match self.editor() {
            Some(Editor::Project) => &self.project_taxonomies,
            _ => &self.taxonomies,
        }
    }

    fn editor_draft(&self) -> Option<&LibraryDraft> {
        match self.editor()? {
            Editor::Library => self.library(),
            Editor::Project => self.project_outline.as_ref(),
        }
    }

    fn editor_parts_mut(&mut self) -> Option<(&mut TaxonomiesView, &mut LibraryDraft)> {
        match self.editor()? {
            Editor::Library => Some((&mut self.taxonomies, self.global.as_mut()?)),
            Editor::Project => Some((&mut self.project_taxonomies, self.project_outline.as_mut()?)),
        }
    }

    fn save_editor_edit(&mut self, editor: Editor, workspace: &dyn ConfigurationWorkspace) {
        if editor == Editor::Project {
            self.project_taxonomies.finish_edit();
            self.status = None;
            return;
        }
        let Some(library) = self.global.as_ref() else {
            return;
        };
        let result = if library.is_changed() {
            workspace.save_library(library).map(Some)
        } else {
            library.saved().map(Some).map_err(|problems| {
                problems
                    .iter()
                    .map(|problem| naming::problem_sentence(library, problem))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        };
        match result {
            Ok(candidate) => {
                if let Some(candidate) = candidate
                    && let Some(library) = self.global.as_mut()
                {
                    *library = candidate;
                }
                self.taxonomies.finish_edit();
                self.status = None;
                self.reload_project(workspace);
            }
            Err(error) => self.status = Some(Notice::error(error)),
        }
    }

    fn handle_event(&mut self, event: Event, workspace: &dyn ConfigurationWorkspace) -> bool {
        if self.too_small && self.editor_view().editing() {
            return false;
        }
        let before_global = self.global.clone();
        let before_view = self.taxonomies.clone();
        let before_screen = self.screen.clone();
        let quit = self.handle_event_inner(event, workspace);
        let immediate_change =
            !before_view.editing() && !self.taxonomies.editing() && self.library_dirty();
        if immediate_change && let Some(library) = self.global.as_ref() {
            let candidate = library.saved().ok();
            let result = if library.is_changed() {
                workspace.save_library(library).map(Some)
            } else {
                Ok(candidate)
            };
            match result {
                Ok(candidate) => {
                    if let Some(candidate) = candidate
                        && let Some(library) = self.global.as_mut()
                    {
                        *library = candidate;
                    }
                    self.status = None;
                    self.reload_project(workspace);
                }
                Err(error) => {
                    self.global = before_global;
                    self.taxonomies = before_view;
                    self.screen = before_screen;
                    self.status = Some(Notice::error(error));
                    return false;
                }
            }
        }
        quit
    }

    fn handle_event_inner(&mut self, event: Event, workspace: &dyn ConfigurationWorkspace) -> bool {
        if matches!(&event, Event::Key(key) if key.kind == KeyEventKind::Release) {
            return false;
        }
        if let Some(question) = self.confirmation() {
            return self.handle_confirmation_event(question.choices, &event);
        }
        if matches!(event, Event::Resize(_, _)) {
            self.dialog.invalidate();
        }
        if matches!(
            &event,
            Event::Key(_)
                | Event::Paste(_)
                | Event::Mouse(ratatui::crossterm::event::MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    ..
                })
        ) {
            self.status = None;
        }
        if let Event::Paste(text) = &event {
            if matches!(self.screen, Screen::Home)
                && let Some((view, library)) = self.editor_parts_mut()
                && let Err(error) = view.paste(text, library)
            {
                self.status = Some(Notice::error(error));
            }
            return false;
        }
        if let Event::Mouse(mouse) = event {
            if self.too_small
                || self.editor_view().picker_hints().is_some()
                || self.editor_view().editing()
            {
                return false;
            }
            if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                if matches!(self.screen, Screen::Home)
                    && let Some(category) = Category::ALL.into_iter().find(|category| {
                        contains(self.tab_areas[category.index()], mouse.column, mouse.row)
                    })
                {
                    self.home_focus = HomeFocus::Menu;
                    if self.category != category {
                        self.category = category;
                        self.status = None;
                    }
                } else if matches!(self.screen, Screen::Home)
                    && self.category == Category::Project
                    && self.editor().is_none()
                    && contains(self.project_area, mouse.column, mouse.row)
                {
                    if self.empty_project_overview() {
                        self.home_focus = HomeFocus::Content;
                        self.root_request = Some(ConfigRequest::Initialize);
                        return false;
                    }
                    let index = usize::from(mouse.row.saturating_sub(self.project_area.y));
                    if let Some(section) = ProjectSection::ALL.get(index) {
                        self.home_focus = HomeFocus::Content;
                        self.project_section = *section;
                    }
                } else if matches!(self.screen, Screen::Home)
                    && let Some((view, library)) = self.editor_parts_mut()
                    && view.click(mouse.column, mouse.row, library)
                {
                    self.home_focus = HomeFocus::Content;
                }
            }
            return false;
        }
        let Event::Key(key) = event else {
            return false;
        };
        if self.too_small && !matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
            return false;
        }
        match self.screen.clone() {
            Screen::Home => self.home_key(key, workspace),
            Screen::ConfirmRemove(_) => {
                // The node is gone, so there is nothing left to confirm.
                self.screen = Screen::Home;
                false
            }
        }
    }

    fn home_key(&mut self, key: KeyEvent, workspace: &dyn ConfigurationWorkspace) -> bool {
        if self.empty_project_overview()
            && matches!(key.code, KeyCode::Enter | KeyCode::Char('i'))
            && key.modifiers.is_empty()
        {
            self.root_request = Some(ConfigRequest::Initialize);
            return false;
        }
        if self.category == Category::Project && key.code == KeyCode::Enter {
            self.home_focus = HomeFocus::Content;
        }
        if self.category == Category::Project
            && (matches!(key.code, KeyCode::Char('i' | 'l' | 'e' | 'f' | 'd' | 'c'))
                || (key.code == KeyCode::Char('s')
                    && key.modifiers.contains(KeyModifiers::CONTROL)))
        {
            return false;
        }
        let editor = self.editor();
        if let Some(editor) = editor
            && self.editor_view().editing()
        {
            if let Some((view, library)) = self.editor_parts_mut() {
                match view.edit_key(key, library) {
                    Ok(taxonomies::EditOutcome::SaveRequested) => {
                        self.save_editor_edit(editor, workspace)
                    }
                    Ok(taxonomies::EditOutcome::Cancelled) => self.status = None,
                    Ok(taxonomies::EditOutcome::Continue) => {}
                    Err(error) => self.status = Some(Notice::error(error)),
                }
            }
            return false;
        }
        if let Some(editor) = editor
            && self.home_focus == HomeFocus::Content
            && let Some((view, library)) = self.editor_parts_mut()
        {
            match view.key(key, library) {
                Nav::Handled => return false,
                Nav::Sidebar => {
                    self.home_focus = HomeFocus::Menu;
                    return false;
                }
                Nav::Act(action) => {
                    self.request_editor_action(editor, PendingAction::Library(action));
                    return false;
                }
                Nav::Delete => {
                    self.request_editor_action(editor, PendingAction::Delete);
                    return false;
                }
                Nav::Unhandled => {}
            }
        }
        match key.code {
            KeyCode::Char(digit @ ('1' | '2')) if key.modifiers.is_empty() => {
                let category = if digit == '1' {
                    Category::Project
                } else {
                    Category::Taxonomies
                };
                if self.category != category {
                    self.category = category;
                    self.status = None;
                }
                self.home_focus = HomeFocus::Content;
            }
            KeyCode::Up | KeyCode::Down if self.home_focus == HomeFocus::Menu => {
                let category = if key.code == KeyCode::Up {
                    Category::Project
                } else {
                    Category::Taxonomies
                };
                if self.category != category {
                    self.category = category;
                    self.status = None;
                }
            }
            KeyCode::Right if self.home_focus == HomeFocus::Menu => {
                self.home_focus = HomeFocus::Content;
            }
            KeyCode::Left
                if self.home_focus == HomeFocus::Menu || self.category == Category::Project =>
            {
                self.home_focus = HomeFocus::Menu;
            }
            KeyCode::Char(letter @ ('e' | 'f' | 'd')) if key.modifiers.is_empty() => {
                if let Some(editor) = editor
                    && let Some(library) = self.editor_draft()
                {
                    match self.editor_view().letter(letter, library) {
                        Nav::Act(action) => {
                            self.request_editor_action(editor, PendingAction::Library(action));
                        }
                        Nav::Delete => self.request_editor_action(editor, PendingAction::Delete),
                        Nav::Handled | Nav::Sidebar | Nav::Unhandled => {}
                    }
                }
            }
            KeyCode::Esc | KeyCode::Char('q') => return true,
            _ => {}
        }
        false
    }

    /// Runs a palette command. An offer does what its key does with the content focused.
    fn run(&mut self, command: ConfigCommand, workspace: &dyn ConfigurationWorkspace) -> bool {
        match command.0 {
            Command::Press(key) => {
                self.home_focus = HomeFocus::Content;
                self.handle_event(Event::Key(key), workspace)
            }
            Command::NewTaxonomy => {
                self.request_global_action(PendingAction::Library(LibraryAction::Create));
                false
            }
        }
    }

    /// The palette's commands: initializing an empty project, the outline's, then switching
    /// to the other category. Each offer sits beside its footer key.
    fn palette_items(&self) -> Vec<PaletteItem<ConfigCommand>> {
        let mut items = Vec::new();
        if self.empty_project_overview() {
            items.push(
                PaletteItem::new(
                    "Initialize project",
                    ConfigCommand::press(KeyCode::Enter, KeyModifiers::NONE),
                )
                .with_key("enter"),
            );
        }
        if self.editor().is_some() {
            items.extend(self.editor_view().palette_items(self.editor_draft()));
        }
        let other = self.category.next();
        items.push(PaletteItem::new(
            format!("Switch to {}", other.label()),
            ConfigCommand::press(KeyCode::Char(other.digit()), KeyModifiers::NONE),
        ));
        items
    }

    /// Removes `node` after its dialog confirmed it and lands on its neighbor.
    fn remove(&mut self, node: &NodeId) {
        self.screen = Screen::Home;
        let Some((view, library)) = self.editor_parts_mut() else {
            return;
        };
        match library.edit(node, DraftEdit::Remove) {
            Ok(landing) => {
                view.select(landing);
            }
            Err(refusal) => {
                self.status = Some(Notice::error(naming::refusal_sentence(refusal, None)));
            }
        }
    }

    /// Reads the project again, since a Library save can follow another process's init.
    fn reload_project(&mut self, workspace: &dyn ConfigurationWorkspace) {
        let (project, error) = split_result(workspace.load_project());
        self.project_outline = outline(project.as_ref());
        self.project = project;
        self.project_error = error;
    }

    /// Routes an outline action to the Library. The project preview takes none.
    fn request_editor_action(&mut self, editor: Editor, action: PendingAction) {
        match editor {
            Editor::Library => self.request_global_action(action),
            Editor::Project => {}
        }
    }

    fn request_global_action(&mut self, action: PendingAction) {
        if self.global.is_none() {
            self.status = Some(Notice::error(self.library_error()));
            return;
        }
        if matches!(action, PendingAction::Delete)
            && let Some(blocker) = self.library().and_then(|library| {
                library.removal_blocker(self.taxonomies.selected(library)?.id())
            })
        {
            self.status = Some(Notice::error(blocker.to_string()));
            return;
        }
        self.status = None;
        self.perform_pending_action(action);
    }

    fn perform_pending_action(&mut self, action: PendingAction) {
        self.screen = Screen::Home;
        match action {
            PendingAction::Library(action) => {
                self.category = Category::Taxonomies;
                self.home_focus = HomeFocus::Content;
                if let Some(library) = self.global.as_mut()
                    && let Err(error) = self.taxonomies.act(action, library)
                {
                    self.status = Some(Notice::error(error));
                }
            }
            PendingAction::Delete => {
                if let Some(node) = self
                    .library()
                    .and_then(|library| self.taxonomies.selected(library))
                {
                    self.screen = Screen::ConfirmRemove(node.id().clone());
                }
            }
        }
    }

    fn library_error(&self) -> String {
        if self.global_error.is_empty() {
            "The Library is unavailable.".into()
        } else {
            self.global_error.clone()
        }
    }

    /// The working Library.
    fn library(&self) -> Option<&LibraryDraft> {
        self.global.as_ref()
    }

    /// Whether the Library differs from what was last loaded or saved.
    fn library_dirty(&self) -> bool {
        self.global.as_ref().is_some_and(LibraryDraft::is_changed)
    }

    /// Draws Config inside the shell frame, as the root does.
    #[cfg(test)]
    fn render(&mut self, frame: &mut Frame<'_>) {
        frame.render_widget(
            Block::default().style(Style::default().bg(theme().ground).fg(theme().text)),
            frame.area(),
        );
        let modal = self.editor_view().editing() || self.modal_size().is_some();
        crate::ui::chrome::frame::draw(
            frame,
            ["Home", "Commit", "Config", "Help"],
            2,
            modal,
            |frame, body| {
                self.render_at(frame, body);
                self.footer_state(body.width)
            },
        );
        if !self.too_small
            && let Some(size) = self.modal_size()
        {
            let inner = crate::ui::layout::popup(
                frame,
                frame.area(),
                size,
                crate::ui::theme::popup_block(),
            );
            self.render_modal(frame, inner);
        }
    }

    /// The popup the shell frames over Config: the open confirmation or the copy picker.
    fn modal_size(&self) -> Option<Size> {
        if self.confirmation().is_some() {
            return Some(ConfirmationDialog::SIZE);
        }
        self.editor_view().picker_size(self.editor_draft()?)
    }

    /// Draws the open confirmation or copy picker in `inner`, the area inside the shell's frame.
    fn render_modal(&mut self, frame: &mut Frame<'_>, inner: Rect) {
        if let Some(question) = self.confirmation() {
            self.dialog.render(frame, inner, &question);
        } else if let Some(library) = self.editor_draft() {
            self.editor_view().render_picker(frame, inner, library);
        }
    }

    fn render_at(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.dialog.invalidate();
        frame.render_widget(
            Block::default().style(Style::default().bg(theme().band).fg(theme().text)),
            area,
        );
        let terminal = frame.area();
        self.too_small = terminal.width < MINIMUM_WIDTH || terminal.height < MINIMUM_HEIGHT;
        if self.too_small {
            self.tab_areas = [Rect::default(); 2];
            let message = if self.editor_view().editing() {
                "Terminal too small\n\nResize to continue editing"
            } else {
                "Terminal too small\n\nResize or press esc/q to cancel"
            };
            frame.render_widget(
                Paragraph::new(message).centered(),
                centered_rect(54, 3, area),
            );
            return;
        }
        let [rail, rule, content] = Layout::horizontal([
            Constraint::Length(Category::rail_width()),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(area);
        self.render_rail(frame, rail);
        frame.render_widget(
            Block::new()
                .borders(Borders::LEFT)
                .border_style(Style::new().fg(theme().rule)),
            rule,
        );
        let body = Block::new()
            .padding(Padding::new(
                CONTENT_OUTER_PADDING,
                CONTENT_OUTER_PADDING,
                1,
                1,
            ))
            .inner(content);
        if self.confirmation().is_some() || matches!(self.screen, Screen::Home) {
            if self.editor().is_some() {
                self.render_taxonomies(frame, body);
            } else {
                self.render_project(frame, body);
            }
        }
        self.render_notice(frame, content);
        if self.editor_view().editing() {
            frame.buffer_mut().set_style(rail, MUTED);
            frame.buffer_mut().set_style(rule, MUTED);
        }
    }

    /// The footer of a confirmation, which shows only its choices, of an outline, fitted to
    /// `width` columns, and of the project screen. A terminal too small for Config hints nothing.
    fn footer_state(&self, width: u16) -> FooterState {
        if self.too_small {
            return FooterState::default();
        }
        if let Some(question) = self.confirmation() {
            return FooterState {
                page_hints: confirmation_dialog::hints(question.choices),
                ..FooterState::default()
            };
        }
        if !matches!(self.screen, Screen::Home) {
            return FooterState::default();
        }
        if self.editor().is_some() {
            return self.editor_view().footer_state(self.editor_draft(), width);
        }
        FooterState {
            page_hints: if self.empty_project_overview() {
                vec![Hint::new("enter", "initialize"), Hint::new("←/→", "focus")]
            } else {
                vec![Hint::new("←/→", "focus"), Hint::new("↑/↓", "move")]
            },
            global_hints: ROOT_HINTS.to_vec(),
            ..FooterState::default()
        }
    }

    fn render_rail(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.tab_areas = [Rect::default(); 2];
        let home = matches!(self.screen, Screen::Home);
        let focused = home && self.home_focus == HomeFocus::Menu;
        let inner = Block::new().padding(Padding::new(0, 0, 1, 1)).inner(area);
        for (category, y) in Category::ALL.into_iter().zip(inner.y..inner.bottom()) {
            let row = Rect::new(inner.x, y, inner.width, 1);
            frame.render_widget(category.rail_row(category == self.category, focused), row);
            if home {
                self.tab_areas[category.index()] = row;
            }
        }
    }

    fn render_notice(&self, frame: &mut Frame<'_>, area: Rect) {
        let load_error = if matches!(self.screen, Screen::Home) {
            match self.category {
                Category::Project => self.project.is_none().then(|| self.project_error.clone()),
                Category::Taxonomies => self.global.is_none().then(|| self.library_error()),
            }
        } else {
            None
        };
        let (message, style) = match (&self.status, load_error) {
            (Some(Notice::Error(message)), _) => {
                (message.clone(), Style::default().fg(theme().pending))
            }
            (None, Some(message)) => (sentence(&message), Style::default().fg(theme().pending)),
            (None, None) => return,
        };
        let width = area.width.min(56);
        let lines = Paragraph::new(message.as_str()).wrap(Wrap { trim: false });
        let height = u16::try_from(lines.line_count(width.saturating_sub(2)))
            .unwrap_or(u16::MAX)
            .saturating_add(2)
            .min(area.height);
        let popup = Rect::new(
            area.right().saturating_sub(width),
            area.bottom().saturating_sub(height),
            width,
            height,
        );
        frame.render_widget(Clear, popup);
        frame.render_widget(crate::ui::theme::popup_block(), popup);
        frame.render_widget(
            lines.style(style),
            Rect::new(
                popup.x.saturating_add(1),
                popup.y.saturating_add(1),
                popup.width.saturating_sub(2),
                popup.height.saturating_sub(2),
            ),
        );
    }

    fn empty_project_overview(&self) -> bool {
        self.category == Category::Project
            && self
                .project
                .as_ref()
                .is_some_and(|project| project.configuration().is_none())
    }

    fn render_project(&mut self, frame: &mut Frame<'_>, area: Rect) {
        if self.empty_project_overview()
            && let Some(session) = &self.project
        {
            self.project_area =
                project_overview::render_empty(frame, area, session, self.home.as_deref());
            return;
        }
        let columns = pane_columns(area.inner(Margin::new(1, 0)));
        let focused = self.home_focus == HomeFocus::Content;
        let style = focus_frame_style(focused);
        frame.render_widget(
            Block::bordered()
                .border_style(style)
                .title_style(style)
                .title(block_title("Project")),
            columns[0],
        );
        let root = self
            .project
            .as_ref()
            .map(ProjectSnapshot::root)
            .map(RepositoryRoot::as_path);
        let name = root.and_then(|path| path.file_name()).map_or_else(
            || "Project".into(),
            |name| name.to_string_lossy().into_owned(),
        );
        let path = root.map_or_else(
            || "Repository unavailable".into(),
            |path| path.display().to_string(),
        );
        frame.render_widget(
            Paragraph::new(name).style(section_heading_style()),
            Rect::new(
                columns[0].x + 1,
                columns[0].y + 1,
                columns[0].width.saturating_sub(2),
                1,
            ),
        );
        frame.render_widget(
            Paragraph::new(path),
            Rect::new(
                columns[0].x + 1,
                columns[0].y + 2,
                columns[0].width.saturating_sub(2),
                1,
            ),
        );
        frame.render_widget(
            Paragraph::new("Configuration"),
            Rect::new(
                columns[0].x + 1,
                columns[0].y + 4,
                columns[0].width.saturating_sub(2),
                1,
            ),
        );
        let nav = Rect::new(
            columns[0].x + 1,
            columns[0].y + 5,
            columns[0].width.saturating_sub(2),
            columns[0].height.saturating_sub(6),
        );
        self.project_area = nav;
        let rows = ProjectSection::ALL
            .into_iter()
            .map(|section| {
                ListItem::new(format!(
                    "{}{}",
                    if section == self.project_section {
                        "› "
                    } else {
                        "  "
                    },
                    section.label()
                ))
            })
            .collect::<Vec<_>>();
        let mut state = ListState::default();
        state.select(Some(self.project_section.index()));
        frame.render_stateful_widget(
            List::new(rows).highlight_style(selected_style(focused)),
            nav,
            &mut state,
        );

        frame.render_widget(
            Block::bordered()
                .border_style(frame_style())
                .title(block_title(self.project_section.label())),
            columns[1],
        );
        let detail = Rect::new(
            columns[1].x + 1,
            columns[1].y + 1,
            columns[1].width.saturating_sub(2),
            columns[1].height.saturating_sub(2),
        );
        let paragraph = Paragraph::new(self.project_detail()).wrap(Wrap { trim: false });
        frame.render_widget(paragraph, detail);
    }

    /// The section pane's text. Sections show only while the project cannot load.
    fn project_detail(&self) -> String {
        self.project_error.clone()
    }

    fn render_taxonomies(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let focused = matches!(self.screen, Screen::Home) && self.home_focus == HomeFocus::Content;
        if self.editor() == Some(Editor::Project) {
            let draft = self.project_outline.as_ref();
            let header = self.project_taxonomies.render(
                frame,
                area,
                library_header::HEIGHT,
                CONTENT_OUTER_PADDING,
                draft,
                focused,
            );
            if let Some(session) = &self.project {
                project_overview::render_header(frame, header, session, self.home.as_deref());
            }
        } else {
            let library = self.global.as_ref();
            let header = self.taxonomies.render(
                frame,
                area,
                library_header::HEIGHT,
                CONTENT_OUTER_PADDING,
                library,
                focused,
            );
            library_header::render(frame, header, &self.library_path, self.home.as_deref());
            if self.taxonomies.editing() {
                frame.buffer_mut().set_style(header, MUTED);
            }
        }
    }
}

/// Wraps each line of `text` at spaces to `width` columns. Wrapped rows start under the line's
/// subject: past its leading spaces and, when a gap of two or more spaces follows its first word,
/// past that gap too. A word wider than its column is left for the paragraph to break.
fn hanging_wrap(text: &str, width: usize) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let body = line.trim_start();
        let mut hang = line.len() - body.len();
        if let Some(word) = body.find(' ')
            && body[word..].starts_with("  ")
        {
            hang += body.len() - body[word..].trim_start().len();
        }
        let (subject, rest) = line.split_at(hang);
        let indent = " ".repeat(Span::raw(subject).width());
        let column = width.saturating_sub(indent.len());
        let mut row = subject.to_owned();
        let mut used = 0;
        for word in rest.split(' ') {
            let word_width = Span::raw(word).width();
            if used > 0 && used + 1 + word_width > column {
                rows.push(Line::from(std::mem::replace(&mut row, indent.clone())));
                used = 0;
            } else if used > 0 {
                row.push(' ');
                used += 1;
            }
            row.push_str(word);
            used += word_width;
        }
        rows.push(Line::from(row));
    }
    rows
}

fn pane_columns(area: Rect) -> std::rc::Rc<[Rect]> {
    let left = (area.width.saturating_mul(38) / 100)
        .max(26)
        .min(area.width.saturating_sub(28));
    Layout::horizontal([Constraint::Length(left), Constraint::Min(1)]).split(area)
}

fn split_result<T>(result: Result<T, String>) -> (Option<T>, String) {
    match result {
        Ok(value) => (Some(value), String::new()),
        Err(error) => (None, error),
    }
}

/// The draft the read-only project outline browses.
fn outline(project: Option<&ProjectSnapshot>) -> Option<LibraryDraft> {
    project?
        .configuration()
        .cloned()
        .map(LibraryDraft::from_project)
}

fn contains(area: Rect, x: u16, y: u16) -> bool {
    x >= area.x && x < area.right() && y >= area.y && y < area.bottom()
}
