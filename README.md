<h1 align="center">gitserious</h1>

<p align="center">
  <em>Why did this commit message explain nothing?</em><br>
  <strong>C'mon, gitserious!</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/crates/v/gitserious?style=flat&labelColor=264323&color=ffc933" alt="Crates.io Version">
  <img src="https://img.shields.io/crates/d/gitserious?style=flat&label=downloads&labelColor=b13b89&color=ffffff" alt="Crates.io Downloads">
  <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-ffffff?style=flat&labelColor=edebdd" alt="License: MIT OR Apache-2.0">
</p>

`gitserious` is a Git-native CLI for structured commit messages that keep what
the diff leaves out. Each project defines a commit taxonomy in
`gitserious.toml`: the commit types it accepts and the fields each one
requires. You compose commits against it in the terminal UI, or
non-interactively from scripts and agents, and the result is a plain Git
commit.

## Install

On Linux x64 and macOS:

```sh
curl -fsSL https://github.com/markyjordan/gitserious/releases/latest/download/install.sh | bash
```

With Homebrew on Apple Silicon or Linux x64:

```sh
brew install markyjordan/tap/gitserious
```

For pinned versions, Windows, and verifying downloads, see
[the release posture](docs/eng/RELEASE_POSTURE.md#script-installation).
