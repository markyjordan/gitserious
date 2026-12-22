# `scripts/shared/`

Sourced-only shell helpers and shared test utilities used across multiple SDLC script stages.

## Scope Rules

- Files in this directory are sourced by stage scripts or test suites, not invoked as standalone entry points.
- There is no corresponding `just` module for `scripts/shared/`.
- Keep helpers minimal, POSIX/Bash-safe, and ShellCheck-clean.
