# gitserious-manpage

This crate owns what a man page is: a `ManPage` with a `Frame` for its header
and footer and its `Section`s in order, each a heading and a `Body`. It holds
no words. `layout` says where each word goes on a terminal of a given width,
as lines of runs that each have a role (plain, heading, or term), and leaves
how they look to the view. `gitserious-cli` builds every page from clap and
its manuals, and each view draws the same pages: printed help, the TUI's Help
tab, and the roff that `cargo xtask build man` writes.

The crate depends on no other workspace crate and on no presentation crate, so
every view can share it. The Rust API is internal and unstable; the supported
interface is the CLI.
