<h1 align="center">
  <img src="./assets/brand/wordmark-light.svg#gh-light-mode-only" alt="gitserious">
  <img src="./assets/brand/wordmark-dark.svg#gh-dark-mode-only" alt="gitserious">
</h1>

<p align="center">
  <em>Why did this commit message explain nothing?</em><br>
  <strong>C'mon, gitserious!</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/crates/v/gitserious?style=flat&labelColor=264323&color=ffc933" alt="Crates.io Version">
  <img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fmarkyjordan%2Fgitserious%2Fstatus%2Fdownloads.json&style=flat" alt="Downloads">
  <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-ffffff?style=flat&labelColor=edebdd" alt="License: MIT OR Apache-2.0">
</p>

> [!NOTE]
> `gitserious` is pre-`v0.1.0` and under active development. It is not ready for
> use yet. Commands and configuration may change before the first release.

`gitserious` is a Git-native CLI for structured commit messages that keep what
the diff leaves out. Each project defines a commit taxonomy in
`gitserious.toml`: the commit types it accepts and the fields each one
requires. You compose commits against it in the terminal UI, or
non-interactively from scripts and agents, and the result is a plain Git
commit.

## Installation

### Shell installer (macOS, Linux x64 and arm64)

```shell
curl -fsSL https://github.com/markyjordan/gitserious/releases/latest/download/install.sh | sh
```

### Homebrew (Apple Silicon, Linux x64)

```shell
brew install markyjordan/tap/gitserious
```

### Cargo

```shell
cargo install gitserious --locked
```

Confirm the install with:

```shell
gitserious --version
```

For pinned versions and verifying downloads, see
[the release posture](./docs/eng/RELEASE_POSTURE.md#script-installation).

### Man pages

Homebrew installs the man pages, so `man gitserious` and
`man gitserious-commit` work right away. The macOS and Linux release archives
carry them in `man/man1`. To install them from an extracted archive:

```shell
install -d ~/.local/share/man/man1
install -m 644 man/man1/*.1 ~/.local/share/man/man1
```

The shell installer and `cargo install` install only the binary. From a clone
of this repository, `cargo xtask build man --out ~/.local/share/man` writes the
pages there instead. If `man` does not find them, add `~/.local/share/man` to
`MANPATH`. `gitserious help` shows the same pages everywhere, with or without
them.

### Shell completions

Homebrew installs the bash, zsh, and fish completions. Every release archive
carries them in `completions/`, with PowerShell's as `_gitserious.ps1`. Load
`gitserious.bash` from your bash completion folder, put `_gitserious` in a
folder on zsh's `fpath`, or copy `gitserious.fish` to
`~/.config/fish/completions`. From a clone of this repository,
`cargo xtask build completions --out DIR` writes them to `DIR`.

## Quickstart

## Documentation

Information covering engineering considerations, architectural decisions,
system diagrams, implementation details, product philosophy, and related
materials can be found in [docs/](./docs).

Additionally, the `gitserious` command manual can be viewed by running:

```shell
gitserious help
```

> [!IMPORTANT]
> Before anyone gets the wrong idea, it's worth mentioning that "serious" in no
> way guarantees the guidance in the output is exhaustive, risk-free, or
> remotely helpful.

## Roadmap

Please refer to [ROADMAP](./docs/product/roadmap/ROADMAP.md) to see where the
project is heading. Ideas are welcome! Please refer to the
contribution guidance below.

## Contributing

We are currently a team of one and fervently welcome and appreciate open
source contributions. Please see [CONTRIBUTING](./CONTRIBUTING.md) to get
started (with sponsoring my sleep schedule).

## Sponsoring

`gitserious` is built and maintained by one person. If it has earned a place in
your workflow and you'd like to see it keep getting better, you can support its
development through [GitHub Sponsors](https://github.com/sponsors/markyjordan).

Sponsorship buys maintenance time: bug fixes, releases, and the occasional
feature that would otherwise sit on the roadmap. Thank you for taking your
commits seriously.

## License

The `gitserious` binary and all supporting internal workspace crates are
dual-licensed under either of the following, at your option:

- [MIT License](./LICENSE-MIT)
- [Apache License, Version 2.0](./LICENSE-APACHE-2.0)

Unless you explicitly state otherwise, any contribution you intentionally
submit for inclusion in `gitserious`, as defined in the Apache-2.0 license,
shall be dual-licensed as above, without any additional terms or conditions.
