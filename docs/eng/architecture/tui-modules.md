# TUI module ownership

This map records how `gitserious-tui` divides its modules across four layers (`driver`, `shell`, `pages`, and `ui`). Use it to find which module owns a host boundary, a key, a command, a dialog, or a drawing rule before changing one.

## Direction of execution

`gitserious-tui` is an inbound adapter. The executable builds the application services and passes them in. `driver` owns the terminal, clipboard, host environment, and clock, and runs each `SessionEffect`. `shell` coordinates pages, input precedence, overlays, and the outer frame. Each page under `pages` renders inside its body rectangle and calls its own application port. `ui` holds domain-free tokens, layout helpers, chrome, components, and formatters shared across pages.

```text
gitserious (composition root)
    |
    v
RatatuiInteractiveUi            driver/ (terminal, clipboard, host, clock)
    |
    v
Root                            shell/  (navigation, input, overlay, palette, render)
    |
    +--- HomeView   ---> ProjectWorkspace       pages/home/
    +--- CommitView ---> CommitWorkspace        pages/commit/
    +--- ConfigView ---> ConfigurationWorkspace pages/config/
    +--- HelpView                               pages/help/
    |
    v
ui/ (theme, layout, chrome/frame, components, format)
```

Application use cases stay in `gitserious-app`. No TUI module builds a workspace. `boundary_tests.rs` fails if any production source under `shell/` or `pages/` names `DefaultTerminal`, `crate::driver::terminal`, `std::env`, or `Instant::now`.

## Module tree

```text
crates/gitserious-tui/src/
├── lib.rs
├── driver/
│   ├── mod.rs
│   ├── terminal.rs
│   ├── clipboard.rs
│   ├── host.rs
│   └── clock.rs
├── shell/
│   ├── mod.rs
│   ├── navigation.rs
│   ├── input.rs
│   ├── overlay.rs
│   ├── palette.rs
│   ├── render.rs
│   └── tests/
├── pages/
│   ├── home/
│   ├── commit/
│   │   ├── status_tree/
│   │   │   ├── mod.rs
│   │   │   └── render.rs
│   │   └── author/
│   │       ├── state.rs
│   │       ├── render.rs
│   │       ├── review.rs
│   │       ├── type_picker.rs
│   │       ├── citation_picker.rs
│   │       ├── components/
│   │       │   └── selection_panel.rs
│   │       └── composer/
│   │           ├── mod.rs
│   │           ├── field.rs
│   │           ├── input.rs
│   │           ├── layout.rs
│   │           └── render.rs
│   ├── config/
│   └── help/
│       ├── mod.rs
│       ├── page.rs
│       └── pager/
│           ├── mod.rs
│           ├── render.rs
│           ├── search.rs
│           └── selection.rs
└── ui/
    ├── theme.rs
    ├── layout.rs
    ├── chrome/
    │   └── frame.rs
    ├── components/
    │   └── confirmation_dialog.rs
    └── format/
        ├── paths.rs
        └── work_tree.rs
```

`lib.rs` exports `RatatuiInteractiveUi` from `driver`, and `Capabilities` and `InitialPage` from `shell`. The TUI takes the CLI's pages as `gitserious_manpage::ManPage` values, as [the CLI guide](../../../crates/gitserious-cli/README.md#help-reaches-the-tui-once-as-plain-data) describes.

## Ownership

| Module | Owns | Does not own |
|---|---|---|
| [`driver/mod.rs`](../../../crates/gitserious-tui/src/driver/mod.rs) | `RatatuiInteractiveUi`, the event loop, and handing the Help pages to `Root` once. It runs each `SessionEffect` `Root` returns (submit, edit policy, copy, or quit), lends the terminal to Git for a submit or a policy edit, and hands Git's answer back to `Root`. Its interactive-terminal check is a backup for library callers. | Application services, which the executable builds. Whether to open the TUI, which the executable decides. Root's actions and page state. |
| [`shell/mod.rs`](../../../crates/gitserious-tui/src/shell/mod.rs) | `Root`'s state, `Capabilities`, `InitialPage`, page entry, and `execute`, which carries out every root action and page request | Page workflows |
| [`shell/navigation.rs`](../../../crates/gitserious-tui/src/shell/navigation.rs) | `Section`, page order and wraparound, and which tab a click hits, from where the header last drew each tab | Entering a page |
| [`shell/input.rs`](../../../crates/gitserious-tui/src/shell/input.rs) | Event precedence: key releases, root overlays, page modals, the too-small terminal, tab clicks, the root's keys, then the active page. Commit's open editor takes every key except tab and shift+tab before the root's keys. Home's editor and Help's pager take the keys they capture before the root's keys. | Any page's keys |
| [`shell/overlay.rs`](../../../crates/gitserious-tui/src/shell/overlay.rs) | The overlay host: the palette and the quit confirmation, and one frame for every popup, a page's first and the root's over it, with whether one holds the keyboard | What a page's popup shows and which keys it takes |
| [`shell/palette.rs`](../../../crates/gitserious-tui/src/shell/palette.rs) | `PaletteItem`, the palette's command list, search, selection, and drawing | Which page command is available, which each page decides |
| [`shell/render.rs`](../../../crates/gitserious-tui/src/shell/render.rs) | The background, the too-small message, every page drawn through `frame::draw` with the page's footer state (with the editor's SELECT or EDIT badge while Commit's editor is open, and STAGE while Commit's tree holds a kept message) or the quit prompt's choices, the header dimmed while a popup holds the keyboard, and the overlay host on top | Any page's drawing |
| [`pages/home/`](../../../crates/gitserious-tui/src/pages/home/mod.rs) | The project overview, the initialization editor, which keys the editor captures, Enter's step, and Home's palette command | Reloading Config |
| [`pages/commit/`](../../../crates/gitserious-tui/src/pages/commit/mod.rs) | `CommitView`: the repository summary and status line, the page's keys and hints, the Git result view, palette commands, the in-page editor, the message kept while the tree stages, and failed-review retention | Suspending the terminal for submission, which the adapter starts. The tree's rows |
| `pages/commit/status_tree/` | `StatusTree`: staged, unstaged, and untracked rows grouped by directory, which directories are closed, the selection, Up, Down, Left, and Right, clicks against the rows last drawn, and drawing the panel: the worktree and branch header, the rule, and the rows with a blank line between groups | The snapshot, which the page passes in |
| `pages/commit/author/state.rs` | The authoring stages, the type picker's selection, filter, and clicks, changing type with ctrl+t, review, discard confirmation, and giving an open citation picker the keys first | Field text layout and draft field parsing |
| `pages/commit/author/review.rs` | Drawing the reviewed message, the highlighted row Enter commits to, and the recommendations it leaves out, scrolled to fit | Review keys and recovery after a failed submission, which the session owns |
| `pages/commit/author/type_picker.rs` | Drawing the type picker: the subject filter, the taxonomy tabs and the rectangles clicks hit, the rule under the tabs, and the type rows with their descriptions | Which type is selected, which the session decides |
| `pages/commit/author/components/selection_panel.rs` | `SelectionPanel`: the band, the two-column inset, the selected row highlighted from edge to edge, the tab style, and the visible-offset rule that both pickers draw with | Where a panel goes, its height, what its rows say, and what choosing one does |
| `pages/commit/author/citation_picker.rs` | `CitationPickerState`: the list opened by `@`, its query, its Files or Commits source, its selection, the reference Enter inserts, and its drawing | Reading the worktree. The Commit page supplies the paths and commits |
| `pages/commit/author/composer/` | `MessageComposer`: the fixed subject type and editable tail, property fields and their requirements, per-field text histories, validation feedback, and draft construction | Taxonomy selection and Git submission |
| `pages/commit/author/composer/field.rs` | `MessageFieldId`, `BodyFieldState`, `FieldRequirementState`, `FieldMarker`, and `FieldFeedback` | Which field is focused, which the composer decides |
| `pages/commit/author/composer/input.rs` | The keys and pastes the composer takes: editing, and moving between rows and fields | Keys the session or the citation picker takes first |
| `pages/commit/author/composer/layout.rs` | Wrapped rows, vertical cursor movement, message columns, and `ComposerLayout`: the wrap width, scroll offset, and cursor row the last frame measured, which up and down and the citation picker read | Terminal drawing |
| `pages/commit/author/composer/render.rs` | Field markers, requirement words, guidance, counters, validation feedback, and scrolling | Draft validation rules |
| [`pages/config/`](../../../crates/gitserious-tui/src/pages/config/mod.rs) | Library editing, the read-only Project view, its palette commands (`ConfigView::palette_items`, which the root's palette runs through `ConfigView::run`), what its confirmation and copy picker show (`ConfigView::modal_size` and `render_modal`, which the overlay host frames), which keys it gives the root (`ConfigView::input_mode`), and its footer state, which the outline fits to the footer's width (`ConfigView::footer_state`). It draws only its rail, rule, and pane in the body it is given | Opening Home's editor |
| [`pages/help/`](../../../crates/gitserious-tui/src/pages/help/mod.rs) | `HelpView`: the pages, the page shown, focus, the numbered sidebar and its clicks, the 80-column page width, the Pages hints, and which root keys the footer shows in each focus. `page.rs` draws the lines `gitserious_manpage::layout` gives, headings and terms bold. | The words of a page, which the CLI writes. Which page opens first. Reading the page |
| [`pages/help/pager/`](../../../crates/gitserious-tui/src/pages/help/pager/mod.rs) | `Pager`: the scroll, the areas and lines of the last render, the reading keys, mouse selection with drag-scroll, copy, search and its highlights, the keys it captures, and the Reading hints. `search.rs` holds `Search`, which is closed, typing a query, or open on its matches. | Pages, titles, and the sidebar. It names nothing from `crate::pages::help`. |
| [`ui/components/confirmation_dialog.rs`](../../../crates/gitserious-tui/src/ui/components/confirmation_dialog.rs) | The confirmation dialog that authoring's discard prompt, Config's remove prompt, and the root's quit prompt share, drawn inside the frame the overlay host gives it | When to ask, and the frame |
| [`driver/terminal.rs`](../../../crates/gitserious-tui/src/driver/terminal.rs) | Terminal setup, restoration, SIGHUP guard, and suspension (`Suspend`) | The event loop |
| [`driver/clipboard.rs`](../../../crates/gitserious-tui/src/driver/clipboard.rs) | `Clipboard` port and platform plus OSC 52 implementation | Terminal lifecycle |
| [`driver/host.rs`](../../../crates/gitserious-tui/src/driver/host.rs) | `HostContext`, resolving `HOME` once at session start and holding the `Clock` | Formatting paths |
| [`driver/clock.rs`](../../../crates/gitserious-tui/src/driver/clock.rs) | `Clock` trait, `SystemClock`, and test `FakeClock` for deterministic debouncing | Draft persistence policy |
| [`ui/layout.rs`](../../../crates/gitserious-tui/src/ui/layout.rs) | Geometry with no colors: `centered_rect`, `popup` (clears a centered popup, draws the caller's frame, and returns the inner area), `split_panes` (splits a primary pane, a one-cell divider, and a secondary pane horizontally or vertically), and `divider_border` | What a popup or pane shows, and frame colors |
| [`ui/format/paths.rs`](../../../crates/gitserious-tui/src/ui/format/paths.rs) | Pure path formatting (`home_relative`, `keep_end`, `path_lines`) taking an injected `home` path | Reading `HOME` from the environment |
| [`ui/format/work_tree.rs`](../../../crates/gitserious-tui/src/ui/format/work_tree.rs) | User-facing recovery guidance for `MissingWorkTree`, shared by Home and Commit | Repository discovery |
| [`ui/chrome/frame.rs`](../../../crates/gitserious-tui/src/ui/chrome/frame.rs) | `draw`, which lays a page out inside a margin of two columns and one row: the header, the body the page draws, and the footer it returns, one blank row apart. The header row, a tab per page laid out from the left and the version on the right, returning where each tab landed. `Hint`, `FooterBadge`, `FooterState`, and `Count`, and the one-row footer: an editor's chip, then the page's hints that fit, dropping paging and arrow keys first, and the root's hints and the edited field's count on the right. A dimmed header while a popup holds the keyboard, and `normalize_background`, which paints cells left on the terminal's own background jet black | Which keys a page offers, which each page decides |
| [`ui/theme.rs`](../../../crates/gitserious-tui/src/ui/theme.rs) | Colors, styles such as the badges and the muted style for navigation behind a focused field, and the minimum size. Nothing that draws | Theme preferences |

## Naming

Name a module or type after the job it does on screen, not after how it happens to look. Modules and files are snake case and types are Pascal case.

| Role | Suffix | Means | Example |
|---|---|---|---|
| View | `View` | A page the tab strip or the root can navigate to | `HomeView`, `CommitView`, `ConfigView`, `HelpView` |
| Session | `Session` | Workflow state that spans stages | `AuthoringSession` |
| Editor or composer | `Editor`, `Composer` | An aggregate that edits one document | `InitEditor`, `MessageComposer` |
| Field | `Field`, `FieldState` | One editable value in a form or message, apart from how it is drawn | `MessageFieldId`, `BodyFieldState` |
| Picker | `Picker` | A component that chooses one item and acts on the choice | `CitationPickerState` |
| Pager | `Pager` | A component that scrolls, selects, copies, and searches lines that its view lays out | `Pager` |
| Panel, outline, inspector, list | `Panel`, `Outline`, `Inspector`, `List` | A distinct region of a view | `SelectionPanel`, `pages/config/taxonomies/outline.rs`, `inspector.rs` |
| Dialog | `Dialog` | A modal choice | `ConfirmationDialog` |
| Layout, viewport, marker, feedback | `Layout`, `Viewport`, `Marker`, `Feedback` | State that exists only for drawing | |
| Widget | `Widget` | A Ratatui rendering primitive, or a type that implements `Widget` or `StatefulWidget` | |

A component is a visual element or interaction a view composes. No type takes a `Component` suffix, and no `Component` or `View` trait exists, because views and components share no event or render contract. Use `Card` only for something that is drawn as a card and would stay one if its contents changed. Domain names such as taxonomy, property, type, and requirement stay as the application names them.

### Place a component at its narrowest common owner

A component lives in the feature that uses it. A component that two parts of one feature share lives in that feature's `components/` module. It moves to the crate-level `src/ui/components/` only when all of these hold:

- At least two features use it, or it is a deliberate shared primitive.
- It reads no feature session or domain state.
- A small, explicit render and input contract configures it.

A component used inside one workflow stays there, however many smaller drawing helpers it has. `Pager` stays in `help/pager/` until a second feature reads with it. `the_pager_uses_nothing_from_help` fails if a file under `help/pager/` names `crate::help` or reaches above the pager through `super`, so that move stays a plain move. `src/ui/` holds only code more than one feature uses, and nothing in it imports a feature module or `driver/`.

## Page requests

Pages answer events with their own request types. There is no shared page trait, because their event shapes differ.

- Home returns `HomeRequest`: go to Commit, open the initialization editor, or report a new project. The root wraps it as `Action::Home`.
- Commit returns `CommitRequest`: refresh, show the Git result, author, resume, or submit. Commit runs every request but submit itself, so the editor opens inside the page. It hands submit back, because Git hooks and signing may need the terminal. The root wraps the request as `Action::Commit`.
- Config returns `ConfigRequest`: quit or initialize.
- Help handles its keys and clicks and returns nothing.

## Cross-page reactions

The root owns three reactions that span pages.

- Config asks to initialize. The root refreshes Home. If Home can still initialize, the root opens Home's editor. Otherwise it reloads Config.
- Home reports a new project. The root reloads Config, which loaded the project before it existed.
- Quit with a pending Commit review or an unsaved Commit draft opens the root's quit confirmation.

## Visibility

`shell/` reads no field of any page and matches no page key code. It calls page methods and maps page requests. `CommitView`'s `snapshot`, `blocker`, and `notice` are private, and shell tests read them through test-only accessors. `HomeAction` stays crate-visible for one shell test, and no production code outside `pages/home/` names it.

## Theme preferences

`ui/theme.rs` holds the drawing tokens that every page shares. Theme preferences would belong to Config, kept separate from the drawing rules in `ui/theme.rs`. This refactor does not decide how.
