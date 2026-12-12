# gitserious-tui

## Unified interactive shell

Bare `gitserious` opens Home. Every page renders inside a padded shell frame
with a two-column horizontal margin, a one-row vertical margin, and one blank
row separating the header, body, and footer (minimum terminal size 70x23). The
nav bar is the top row: Home, Commit, Config, and Help laid out from the left
with the active tab underlined, and the package version on the right. Home shows
the static GITSERIOUS wordmark and its tagline. The footer is strictly one row
on every page, editors included: an optional leftmost mode chip (`SELECT`,
`EDIT`, or `STAGE`, leaving zero gap when absent), contextual `key action`
hints fitted to the remaining width, and `tab nav bar  / commands  q quit` on
the right (omitted in exclusive states so page hints use the full row). Crowded
footers drop arrow and paging hints first, then shed hints from the right that
do not fit. Popups show `[key] action`. Every popup, from the palette and the
quit prompt to a page's confirmation, shares one frame in the middle of the
terminal: the Bone ground and text inside a double orange border. The nav bar
dims while a popup is open. Bare invocation without terminal streams, or with
`GITSERIOUS_NO_TUI` set, prints help. Home, Library, and Help work outside a
repository.

Under the tagline, Home names the directory or repository and offers the one
step its state allows:

- Outside a Git repository, it shows the directory, `no git repository
  found`, and `initialize git and gitserious`. Enter opens the same editor as
  below; Initialize runs `git init`, which honors `init.defaultBranch`, and
  then writes the project. If `git init` fails, nothing is written.
- In a repository without `gitserious.toml`, Enter on `initialize gitserious`
  opens `initialize <name>`, described below.
- In an initialized repository, it shows `✓ <name> is initialized with
  <default>`, warns while `gitserious.toml` is untracked, and Enter on
  `Go to Commit` opens Commit.
- When Git or `gitserious.toml` cannot be read, it shows the error.

Home rereads the repository each time you return to it.

`initialize <name>` lists the taxonomies the new `gitserious.toml` will hold.
Rows show the taxonomy name with its type count and version aligned at the right
(`11 types  v1`), matching Library and Project. The editor opens with the
initialize row selected, so Enter right away writes the defaults. The
built-ins start included, `conventional` first; every Library
taxonomy with at least one type follows, excluded and tagged `custom`. If
the Library cannot be read, the editor names the error and still offers the
built-ins. The first included
taxonomy is the default, the one a commit considers first. Space includes or
excludes the selected taxonomy, though the last included one stays. Enter
makes it the default by moving it to the top. Alt+Up and Alt+Down reorder. A long list scrolls with the selection and keeps
the initialize row in view.
The preview shows the selected taxonomy's types and their properties, beside
the list when the terminal is at least two and a half times as wide as it is
tall and each pane gets 44 columns, and under the list otherwise.

The last row reads `initialize git and gitserious` in a directory without Git
and `initialize gitserious` in a repository. With it selected, the preview
pane reads `gitserious will write the following:` and lists `.git/` when Git
is initialized too, then `.gitserious/`, and `gitserious.toml` with its
default taxonomy. Enter writes them; Esc returns to Home and writes nothing. The editor stays open across visits to other sections.

Screens draw with the active appearance theme, a set of semantic colors
(ground, band, text, dim, cursor, pending, done, blocks). Bone is the first
and, for now, only theme.

Tab opens the next section and Shift+Tab the previous one, wrapping from Help
to Home and back. Clicking a tab opens it.

`gitserious config` opens the shell inside Config. The nav bar stays visible
above the configuration Menu and its Project and Library widgets, described
under Configuration. From the Project or Library browser, Tab and Shift+Tab
switch sections, `/` opens the shared command palette, Esc returns to Home, and
`q` quits. Every other key reaches the configuration interface. Config selections survive section visits. Library EDIT keeps focus inside Config until Ctrl+W
saves the item or Esc discards the edit. Tab, root-row clicks, and quit cannot leave EDIT. A retained Commit review
keeps its discard confirmation.

The Commit overview shows repository/branch identity and directory trees for
Staged, Unstaged, and Untracked changes on a panel like the type picker's. Its
header names the worktree on the left, with the home directory as `~` and the
path cut from its start when the row is short, and the branch at the right edge,
never cut: an unborn branch reads `main (no commits yet)` and a detached HEAD
`detached at` and its short id. Each group reads as its name and a dim count, a
blank row between groups. Staged status letters are green; unstaged and
untracked rows are dim, since they stay out of the commit. Partially staged
files appear in both applicable groups. Up/Down selects rows; Left/Right collapses or expands folders.
Commit and Home reread Git when the terminal regains focus, so a `git add` in
another pane shows on return; tmux reports focus only with `focus-events on`,
so `r` refreshes by hand too. Enter starts authoring when the repository and its persisted
project policy are valid, whatever the index holds; otherwise the page names the
blocker and Enter does nothing. A merge, cherry-pick, or revert in progress
blocks authoring with the commands that finish or stop it, and so does a rebase
stopped on conflicts; a rebase stopped without conflicts commits normally. These
actions are also available through `/`.

When the directory is not ready to commit from, Commit sets it up in place. In
a repository without `gitserious.toml`, Enter runs gitserious init only; where
no repository exists, it offers to initialize git and gitserious. Either opens
Home's initialization editor, and finishing or cancelling it returns to Commit.
A new `gitserious.toml` is left untracked, and the page suggests committing it
on its own. A `gitserious.toml` that does not load names the line and
column where it breaks, or says to resolve it in Git when a merge left conflict
markers. `e` then opens it in Git's editor (`git var GIT_EDITOR`), with the
terminal handed over as for a commit, and Commit checks it again when the editor
exits; `r` checks again by hand. A home directory or filesystem root, a bare repository, a directory
inside `.git`, and a repository Git refuses for its owner get no offer, only
what to do instead; the last names the `git config --global --add
safe.directory` command. Without a repository the page shows the whole
directory, broken after separators, as Home and the editor do.

The page stages whole files, and these keys are its only writes to the index.
`a` stages every change to tracked files, deletions included (`git add -u`),
when there is one; with nothing staged, the page leads with it. `space` stages
the selected file, untracked included, or unstages a staged one; a rename
unstages both of its paths. Untracked files are staged only one at a time, and
conflicted files are left to Git. Each key is hinted only on a row where it
acts. Use `git add -p` to stage part of a file.

Authoring happens inside the Commit page, one blank row under the nav bar,
and reuses the existing picker, composer, and review.
Ctrl+G, which the picker, composer, and Review footers list as `ctrl+g stage`,
leaves the editor for the page's tree with the message kept. This staging view
drops the repository lines for one blank row, its status row shows only the
selected path, and Enter and `c` start nothing beside the kept message. Its
footer leads with a STAGE badge, lists the staging keys, `↑/↓ move`, `←/→ tree`,
`r refresh`, and `ctrl+g back`, and ends with `tab nav bar  / commands  q quit`
on one row, shedding hints that do not fit. Ctrl+G
returns to the same stage, field, and cursor and reads the index again, so a
file staged in the tree shows in Review. Esc goes to Home and Tab moves on with
the message still kept.
The footer leads with a SELECT badge in the type picker, or an orange EDIT
badge once a type is chosen, then the step's keys, and ends with
`tab nav bar`. The editor takes every key except Tab and Shift+Tab, so `q`,
`/`, and Esc reach it. Tab and nav bar clicks still switch sections, and the
draft is still there on return. The draft is saved as it changes to
`git rev-parse --git-path gitserious/draft.toml`, so each work tree keeps its own
and Git never commits it; writes wait half a second between them, and leaving
the page, losing focus, or quitting saves at once. Quit and Ctrl+C therefore
leave without asking. The next Commit offers the draft back with `[enter] resume
draft`, says when its taxonomy changed since, and `c` starts a new commit
instead. A successful commit or a confirmed discard deletes the draft. Submission restores the terminal while Git runs, then returns
to a refreshed overview that names the new commit by its abbreviated hash and
first line; `o` opens a scrollable full result.
Conflicts and the staged index are checked at submission: with conflicted
paths or nothing staged, Review stays open with the reason under its commit
row, and Review shows that reason before Enter when it already holds. A commit
Git rejects retains its reviewed message and composer; Enter resumes review. `c` starts a new commit. A retained
review is saved as a draft too, so quitting keeps it. Direct `gitserious commit` opens the type
picker when changes are staged, and this Commit page otherwise. Cancelling
authoring returns to the page.

Help lists its Overview page, then the Commit, Config, Help, and Init pages
alphabetically, in a numbered sidebar beside the chosen page. `gitserious help`
opens the shell at Help on the Overview, and `gitserious help <command>` on
that command's page. Each page shows exactly what `gitserious help` or
`gitserious help <command>` prints, from its man-page header to its footer.
Pages fit the pane, at most 80 columns. Headings and entry names are bold, and
everything else uses the text color. Help opens in the sidebar on the page
chosen last. There, Up/Down or a page's number chooses the page, and clicking an entry
selects it. Right or Enter moves into the page to read it, and Left returns to
the sidebar. While reading, Up/Down or `k`/`j` scroll by a line, Page Up/Page
Down or `b`/Space by a screen, `g` or Home goes to the top, and `G` or End
goes to the last line. `q` still quits, and Esc goes Home when no search is
open. Dragging selects text, and Ctrl+C copies the selection.

`/` while reading opens a query line under the page. Enter searches forward
from the top line on screen and scrolls the match into view. `n` and `N` move
to the next and previous match and wrap around, and Esc closes the search. A
query with an uppercase letter matches case exactly, and one without ignores
case. Every match is highlighted, the current one more strongly, and the query
line shows which match is current, as `2 of 5`. Choosing another page clears
the search. While a query is typed, `q` types a q, Tab and Left do nothing,
Enter searches, and Esc cancels. Ctrl+C still copies or quits. In the sidebar,
`/` still opens the command palette and Esc goes Home. The footer shows only
the keys that work, so it drops `/ commands` while reading and every root key
while a query is typed.

## Configuration

`gitserious config` opens Project and Library beside a Menu. Up and Down choose
a Menu entry. Left and Right move focus between Menu and content. Clicking a
Menu entry switches to it while browsing.

In a Git repository without `gitserious.toml`, Project names the repository and
its path, marks the missing file in coral, and offers **initialize gitserious**.
Enter opens the same taxonomy selection editor as Home. Esc cancels without
writing; the editor's Initialize row writes the chosen taxonomies. The footer
shows `enter initialize` and `←/→ focus`.

An initialized Project opens directly on the taxonomies stored in
`gitserious.toml`, with the same outline, Inspector, responsive layout, policy
colors, and property spacing as Library. Taxonomy names stay separate from
`x types  vX` metadata. The configured default is labeled `default` in the
ownership column, independent of the selected row or the order in the file.
Other installed taxonomies leave that label blank.
The repository name and path appear
above the outline, with a sage file badge. Enter expands or collapses a taxonomy
or type; Up and Down choose a row, and Page Up and Page Down scroll its Inspector.
Left returns to the Menu. Project is read-only: there are no add rows, edit,
fork, delete, import, export, reorder, or save commands. Its preview does not
read definitions from Library and works when Library is unavailable.

Config uses the shared Bone palette: ground behind content, band behind
raised rows, text for values, dim for context, pending orange for EDIT, and
blocks coral for validation. The Library header reads "Commit message taxonomy
library" above its configuration file path. Library has a taxonomy outline and
an Inspector. Custom taxonomy details show Created and Modified. Built-in
inspectors retain Version; custom taxonomies have no version field. A recorded
instant shows the UTC calendar day and time as `YYYY-MM-DD HH:MM:SS UTC`. A
stored calendar day stays `YYYY-MM-DD`. Custom entries without recorded dates
show `Unknown`; built-ins omit both facts. Saving a new entry records both
instants. Later content edits preserve Created and update Modified. Browsing
and no-op edits keep the recorded values unchanged.
The new-taxonomy form omits these facts until saved. Project policy does not
carry Library dates.

The Inspector sits beside the
outline when the terminal has at least 100 columns and is at least three times
as wide as it is tall. Otherwise it sits below the outline, including at 87x40
and 125x51. Enter
opens or closes a node, Up and Down select rows, and Page Up and Page Down page
through Inspector details. A pane with more rows than fit counts the rest in
its last row. A type's browsing Inspector lists properties in a table with Property, Policy,
and Description columns. Long values wrap inside their column. Type rows in the
outline show only the type name; expanding a type reveals its property rows.
Valid taxonomy rows align their type count before their version (`11 types  v1`);
narrow rows drop the count before the version.
Built-in taxonomies show their origin in the outline and read-only status in
the Inspector. `f` forks a taxonomy, `e` opens EDIT, and `d` asks for
deletion confirmation. Enter on the `+ new taxonomy` row or the palette's
New taxonomy command creates one. Expanded custom taxonomies and types include
add rows for types and properties. A custom property's `c` opens a picker for
copying it to other types in the same taxonomy. Alt+Up and Alt+Down reorder a
type or property. Browsing footers lead with `←/→ focus`, `↑/↓ move`, then
the selected row’s Enter action and other actions. A row takes only the
action keys its footer shows; any other action key does nothing. `/` opens
the palette every page shares. On Config it lists New taxonomy, each action
the selected row offers beside the key its footer shows, and the switch to
the other Menu entry. Each runs as its key does.

Config pop-ups use the shared popup frame and plain orange key hints with dim
labels. Clickable confirmation actions use
orange chips with dark text and bold keys. Copy selections use a bone cursor
bar.

Policy words use coral for required, orange for conditional, sage for
recommended, and dim bone for optional. The selected outline row keeps its
contrasting bone cursor bar; EDIT also marks the current policy in bold with
an underline.

In EDIT, Enter advances through fields, Up and Down move between fields, and
Left and Right move the text cursor or cycle property policy. Ctrl+W
validates and saves the item, and Esc discards the edit. Amber gutters mark the selected node and focused field.
The surrounding navigation dims, and EDIT appears in the Inspector and footer.
The footer shows only the focused text field's character count, in coral when
that field is invalid. Browsing has no mode badge.
Missing descriptions, invalid or duplicate normalized
names, and incomplete conditional policies keep EDIT open, focus the first
invalid field, and show inline errors. Tab, navigation clicks, and quit cannot
leave EDIT. The Esc hint is cancel for a new item with no text or child entries, even
after changing its policy. Typing changes the hint to save; deleting every
text field back to empty restores cancel. Hidden condition and rationale
text also prevent cancellation. Esc removes a blank new item without writing;
a partly completed item must be corrected. Existing records always use save.

Names such as `Team Changes` save as `team-changes`. Name and Condition accept
80 graphemes; Description and Rationale accept 100. Loaded content beyond those
limits remains intact and may shrink. Edited descriptions and rationales are
trimmed, while unchanged loaded prose is preserved. A no-op edit performs no
write. Successful Library saves remain quiet; write
failures still report an actionable error and preserve the edit for retry.

A taxonomy may be saved without types. It shows `▲ invalid`, and the Inspector
explains: "Add a type before this taxonomy can be included in a project."
Types and properties use inline field errors without invalid badges. Saved
eligibility stays unchanged while a child is being edited. A taxonomy's name
locks after its first save with types and remains locked if its last type is
removed. Existing records default to locked names. Custom taxonomies and their
types have no version metadata or revision counters. Forks record informational
source lineage, with a version only for a built-in source.

Copy, reorder, and confirmed deletion save immediately. All Library writes use
the canonical `config.toml` and compare-and-swap storage. A failed write or
concurrent change preserves the edit or originating interaction and shows the
storage error. Successful saves retain node identities, selection, expansion,
and scroll position. Library has no review, apply, pending count, or discard
flow. Library saves leave global selections and Project files unchanged.

Configuration requires 70 columns and 23 rows, inside the shell or alone.
Resizing retains editor state. The outline, Inspector, and footer adapt to
compact and wide terminals.

## Commit authoring

Authoring, once started from the Commit page, begins with the type picker on
the default taxonomy in `gitserious.toml`. Each row shows a type and its
description, cut with `…` when the terminal is too narrow for it. Left
and Right switch taxonomy, Up and Down move through its types, and Enter
opens the composer for the highlighted type. Esc leaves the picker.
Switching taxonomy never mutates project policy.

The composer shows a subject card, one card for each property, and an optional
breaking-change card. The selected type is fixed on the subject line. Type a
scope and the composer adds its parentheses. Press Space to move to the
description, or start with Space to skip the scope. You can also type or paste
`(scope): description` or `: description` after the type. The subject shows its
length against 72 columns. Each property shows its policy on the right and its
description as guidance while focused and empty. The marks mean complete (✓),
focused (●), conditional and empty (◐), or empty (○).

Up and Down move through wrapped body rows and cross card boundaries at their
edges. Enter leaves the subject and inserts a newline in a body. Ctrl+U and
Ctrl+R undo and redo within the focused card. Ctrl+T opens the type picker
again. Choosing a type keeps the subject and every answer whose key the new
type also asks for. Esc from that picker returns to the cards unchanged.
A conditional property never blocks review. Write in it when it applies, and
leave it empty when it does not, which leaves it out of the message. The status line lists cards still blocking review and the cursor's
column in the 80-column message. Esc asks before discarding text.

`@` opens a list of files and directories from the whole worktree under the
line being written, or above it when the line sits near the bottom. Ignored
files stay off that list. Typing keeps paths that contain those characters,
and the list's last row shows what was typed.
Up and Down move. Enter inserts `@` and the path at the cursor. Esc closes
the list and leaves the cards unchanged. A directory path ends with a slash.
Left and Right switch the list to commits and back, and keep what was typed.
A commit cite inserts `@` and the short sha. The list shows the latest 200
commits on HEAD.
Generated messages contain `Gitserious-Taxonomy` and `Gitserious-Schema`
provenance trailers, which the editor and review hide.

Ctrl+S opens the review: the message as written, without the provenance
trailers, then a highlighted `commit to <branch>` row. An unborn branch reads
`(first commit)` and a detached HEAD reads `commit on detached HEAD`. Enter
commits, Esc returns to the composer with the text intact, and Up/Down scroll a
message taller than the page. Recommendations the message leaves out appear
dimmed under the commit row.
