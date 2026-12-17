//! Command-line delivery and presentation for gitserious.

#![allow(clippy::missing_errors_doc)]

mod cli;
mod commands;
pub mod help;
mod invocation;
mod output;

pub use cli::{parse, root as command};
pub use invocation::{Answer, Destination, Invocation};
pub use output::{write_answer, write_error, write_init_outcome};
