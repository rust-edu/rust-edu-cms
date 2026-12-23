# Instructions for AI coding agents

This file is for AI coding agents. People: start at [README.md](README.md); you do not need this file.

This repository builds `edu-cms`, a static site generator for Markdown sites written with the Rust standard library.
It builds <https://rust-edu.org/>, whose content lives in
[rust-edu/rust-edu.github.io](https://github.com/rust-edu/rust-edu.github.io); that repository pins one commit of
this one in its `generator.rev`.

- **Shared instructions.** Codex reads this file directly. `.claude/CLAUDE.md` and `.gemini/settings.json` point
  their tools here too. Rules for everyone belong in the human docs ([README.md](README.md) and the
  [generator guide](docs/generator.md)) first. If this file and the human docs or code ever disagree, the human docs
  and code win.
- **The website.** rust-edu.org adopts a change only when a pull request there moves `generator.rev` to a commit of
  this repository's `main`. `make check-website` checks the website's current `main` with your change; a change
  that tightens a check needs the website's content fixed there first.
- **Design history is not instructions:** The [design index](docs/design/README.md) lists the historical plans and
  research notes. Do not execute any plan unless explicitly asked, and treat the code and current docs as right
  wherever a historical note disagrees.

## Repository layout

- `crates/`: the Cargo workspace's five `std`-only crates: `yaml` (`edu-yaml`), `markdown` (`edu-markdown`),
  `template` (`edu-template`), `site` (`edu-site`, binaries `edu-cms` and `edu`) and `demo` (`edu-demo`, which
  will record GIFs for the README and is excluded from releases). Each has a `tests/` folder. `crates/site/tests/sites/`
  holds small fixture sites.
- `Cargo.toml`, `Cargo.lock`, `clippy.toml`, `rustfmt.toml`, `rust-toolchain.toml`: workspace settings, the lockfile,
  lints, format and the pinned Rust.
- `Dockerfile`: the static Linux CLI image that releases publish to `ghcr.io/rust-edu/edu-cms`.
- `docs/`: the generator guide and, in `docs/design/`, historical plans and research notes.
- `scripts/`: the lockfile and Rust pin guards, the Rust cooldown, the website fetch and the release scripts.
  `tests/`: their tests, the website check and the image check.
- `.github/workflows/`: `ci.yml` runs the checks, `create-release-tag.yml` provides the Actions button to tag
  a commit on `main`, and `release.yml` publishes from the version tag.
- `target/` and `.cache/`: Cargo's build output and the cloned website, ignored by git. **Never edit them.**

## Commands and workflow

- `make check` runs the lockfile guard, the Rust pin guard, `cargo fmt --all --check`, `cargo clippy` with
  `-D warnings`, `cargo test`, all `--locked --offline`, and the terminal, guard, release tag and cooldown tests.
  **Must pass before a change is done.** CI runs it, `make shellcheck` and `make check-website`, which checks
  rust-edu.org with the edu of the checkout (`WEBSITE=../rust-edu.github.io` uses a local website checkout instead of
  cloning `main`).
- The `edu-cms` CLI reads the site in its working directory. Run `edu-cms tui` interactively or `edu-cms ci` in a pipeline.
  To try a change, build a copy of a fixture site, as the
  [README](README.md#install-and-build-a-site) shows, or run
  `cargo run --manifest-path <checkout>/Cargo.toml --bin edu-cms -- serve --drafts` from inside a site.
- **Fix causes, never weaken checks:** `edu check` and the guard report `file:line:col: error: …` with hints. Fix
  the underlying mistake; never weaken a check, lint or test to make it pass.
- Start each change on a prefixed branch from current `main` and merge it through a pull request after the `check`
  status passes. Structure the PR with the headings of `.github/pull_request_template.md` (`## What changes`,
  `## Checks`, `## AI acknowledgement`), stating under *AI acknowledgement* which AI tools and models helped and how.
- A release is an annotated `v<version>` tag on `main`, with `[workspace.package] version` in `Cargo.toml`,
  `Cargo.lock` and the install commands of `README.md` already at that version. Use **Create release tag** in
  Actions or push an annotated tag to start `release.yml`.

## Rules for a change

- **Standard library only.** Do not add any external or extra workspace crate (`Cargo.lock` lists only
  `edu-demo`, `edu-markdown`, `edu-site`, `edu-template`, `edu-yaml`, and `scripts/check-lock.sh` checks it).
- **No `unsafe`** (`unsafe_code = "forbid"`).
- **No panics on input.** Return `Result` errors; never call `unwrap`, `expect` or `panic!` outside tests.
- **Strict parsers.** Reject anything outside the supported YAML, Markdown or template subset with `file:line:col` and
  a hint; never skip or guess at unknown syntax.
- **Enums over strings.** Model closed sets as enums and match every variant exhaustively. Do not match on marker
  strings or re-scan already parsed bytes, and give error kinds dedicated enum variants rather than `&'static str`
  tags. Use `_` wildcard arms only when matching open input text being parsed.
- **Stable Markdown output.** Update `crates/markdown/tests/golden/` only when rendered HTML is intentionally changed.
- **Tests with each change**, in the crate's `tests/` folder and `crates/site/tests/sites/` fixture sites.
- Update `rust-toolchain.toml` and the `FROM rust:` tag and digest of the `Dockerfile` together, with a Rust release
  that is at least a week old, and keep the channel at or above `rust-version` in `Cargo.toml`.
- Keep GitHub Actions pinned by commit SHA and Docker images pinned by digest.
