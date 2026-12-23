# Workspace dependency baseline

This inventory records the six-crate workspace at `origin/dev`, `b8c03d1a46a56cced76bbdc760e76eb9437f52ea`. It is a declared dependency inventory, not a resolved target graph or a proof of semantic ownership.

## Workspace members

The workspace contains `gitserious`, `gitserious-app`, `gitserious-cli`, `gitserious-core`, `gitserious-fs`, and `gitserious-tui`. The executable is the default workspace member.

## Declared workspace edges

| From | To | Kind | Target | Optional |
|---|---|---|---|---|
| `gitserious` | `gitserious-app` | normal | all targets | false |
| `gitserious` | `gitserious-cli` | normal | all targets | false |
| `gitserious` | `gitserious-core` | normal | all targets | false |
| `gitserious` | `gitserious-fs` | normal | all targets | false |
| `gitserious` | `gitserious-tui` | normal | all targets | false |
| `gitserious-app` | `gitserious-core` | normal | all targets | false |
| `gitserious-cli` | `gitserious-app` | normal | all targets | false |
| `gitserious-cli` | `gitserious-core` | normal | all targets | false |
| `gitserious-fs` | `gitserious-app` | normal | all targets | false |
| `gitserious-fs` | `gitserious-core` | normal | all targets | false |
| `gitserious-tui` | `gitserious-app` | normal | all targets | false |
| `gitserious-tui` | `gitserious-core` | normal | all targets | false |

There are twelve workspace-to-workspace edges. All are normal, unconditional, nonoptional dependencies. No workspace member declares a development, build, conditional, or optional dependency on another workspace member at this baseline. External dependencies, including external development dependencies, are outside this table.

The table and the statement above also hold at `f6a082c`. Between the two commits, App's `test-support` feature added development dependencies on App from FS, TUI, and App itself. #469, #470, and #471 removed all three. The crate-dependency check, now `cargo xtask verify deps`, checks each workspace edge against its permitted edges whatever the edge's kind. It rejects an App self edge, so the feature's self dev-dependency cannot return. It still allows a development dependency along a listed edge, such as FS on App.

After the baseline, `gitserious-manpage` joined the workspace. It holds the man-page model that printed help and the TUI's Help tab share, and it depends on no workspace member and no presentation crate. CLI and TUI each have a normal edge to it, and the executable a development edge for its help tests.

Core has no dependency on another workspace member. App depends on Core and no adapter implementation. CLI and TUI do not depend on one another. FS depends on application contracts and Core. The executable depends on all five constituent crates for composition.

## Reproduce the table

Run this from a checkout at the recorded baseline with the pinned Rust toolchain and Python 3. Offline mode needs Cargo's already cached dependency metadata. The command does not update the lockfile.

```sh
python3 - <<'PYTHON'
import json, subprocess
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--offline", "--no-deps",
    "--format-version", "1",
]))
names = {package["name"] for package in metadata["packages"]}
print("| From | To | Kind | Target | Optional |")
print("|---|---|---|---|---|")
for package in sorted(metadata["packages"], key=lambda package: package["name"]):
    for dep in sorted(package["dependencies"], key=lambda dep: dep["name"]):
        if dep["name"] in names:
            print(f'| `{package["name"]}` | `{dep["name"]}` | '
                  f'{dep["kind"] or "normal"} | {dep["target"] or "all targets"} | '
                  f'{str(dep["optional"]).lower()} |')
PYTHON
```

`cargo metadata --no-deps` reports dependency declarations from package manifests. The command retains each declaration's kind, target condition, and optionality before formatting. The table does not imply that every declaration is compiled in every target. Use resolved metadata or Cargo's target-specific graph when investigating compiled dependencies.

## Ownership limits

Cargo edges preserve the intended hexagonal direction. They do not prove that each type belongs to its current layer. At `b8c03d1`, App defined Help layout and UI-launch contracts despite having no adapter dependency. App defines neither now. The CLI owns the words of each Help page, and `gitserious-manpage` owns the page's shape, which both adapters use. The executable passes the CLI's pages to the TUI once, before the TUI starts, as [the CLI guide](../../../crates/gitserious-cli/README.md#help-reaches-the-tui-once-as-plain-data) describes. The executable also decides whether to open the TUI. It is the only crate that reads `GITSERIOUS_NO_TUI`, and it passes the decision to the CLI's `parse` as a value. Relative source inclusions do not appear as Cargo edges either. At `f6a082c`, the only two stay inside the executable crate: `tests/help.rs` included `src/help.rs`, and `tests/terminal_help.rs` includes `tests/support/terminal.rs`. The man-page model removed `src/help.rs`, so the second is the only one left. [Testing](testing.md) records which crate owns each test.

`cargo xtask verify deps` now enforces the permitted workspace edges in `CRATE_LAYERS` (`xtask/src/repo/policy/crates.rs`), keeps presentation crates out of Core and App, and rejects a source inclusion that leaves its crate. `cargo xtask verify rust` runs it on every leg.

[TUI module ownership](tui-modules.md) records how `gitserious-tui` divides its own modules.
