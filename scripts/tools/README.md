# `scripts/tools/`

Local developer-experience (DX) shell utilities and their fixture tests.

## Scope Rules

- Keep scripts here focused on local developer workflows rather than CI governance or release automation.
- Prefer `xtask/src/repo/tools/` for non-trivial logic that benefits from Rust typing and unit testing; use `scripts/tools/` only for thin shell utilities.
- Expose contributor entry points through `scripts/just/tools.just`.
