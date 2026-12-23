//! The rules gitserious holds its checkout to.

mod crates;
mod gates;
mod release;
mod tools;

pub use crates::{
    CRATE_LAYERS, DEAD_CODE_ALLOWED, DEAD_CODE_ALLOWLIST, SOURCES, UNUSED_PUB_CRATES,
};
pub use gates::{Component, Gate, Os};
pub use release::TARGETS;
pub use tools::{ACTIONLINT, REQUIRED_TOOLS, SHELLCHECK, ZIZMOR, pin, toolchain};
