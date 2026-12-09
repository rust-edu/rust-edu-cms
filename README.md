# edu-site

`edu` checks, builds and serves Markdown sites. The `edu-site` package provides the CLI and a Rust
library. Three smaller libraries handle Markdown, YAML and HTML templates. All four use the Rust
standard library and share a version in [Cargo.toml](Cargo.toml).

`edu` builds <https://rust-edu.org/>, whose pages live in
[rust-edu/rust-edu.github.io](https://github.com/rust-edu/rust-edu.github.io). The generator moved here from that
repository on 2026-12-09, with its history; its earlier pull requests and issues stay there, so a commit message
that names `rust-edu.github.io#60` means pull request 60 of that repository.

## Install and build a site

### Download the Linux CLI or container

Each release includes static Linux binaries for x86-64 (`amd64`) and ARM64 (`arm64`). Releases up to 0.1.1 were
published from the website repository, as its `generator-v*` tags; later ones are the `v*` tags of this repository.
To download and verify the x86-64 binary of 0.1.1 in an empty directory, run the following on Linux. Set
`arch=arm64` for ARM64. [Release downloads](https://github.com/rust-edu/rust-edu.github.io/releases/tag/generator-v0.1.1)

```sh
version=0.1.1
arch=amd64
base=https://github.com/rust-edu/rust-edu.github.io/releases/download/generator-v$version
archive=edu-$version-linux-$arch.tar.gz
curl -fLO "$base/$archive"
curl -fLO "$base/SHA256SUMS"
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf "$archive"
sha256sum --check edu.sha256
./edu --version
```

For a release of this repository, use `base=https://github.com/rust-edu/rust-edu-cms/releases/download/v$version`.

Docker selects the appropriate Linux image on x86-64 and ARM64, including Apple Silicon. Each release
provides the full image reference by digest. For a private package, sign in to `ghcr.io` with read access first.

```sh
curl -fLo image-digest.txt "$base/image-digest.txt"
docker pull "$(cat image-digest.txt)"
docker run --rm "$(cat image-digest.txt)" edu --version
```

### Install with Cargo

With Rust 1.99 or later, install version 0.1.1 from the tagged Git repository. The Cargo package is
`edu-site` and the installed command is `edu`.

```sh
cargo install --git https://github.com/rust-edu/rust-edu-cms --tag v0.1.1 --locked edu-site
edu --version
```

The version command prints `edu 0.1.1`. Cargo installs it in its bin directory, usually `~/.cargo/bin`.
To install from a local checkout instead, run this in the checkout, or run `make install`.

```sh
cargo install --path crates/site --locked --offline
```

Run `edu` in the site directory containing `site.yaml`, `content/` and `layouts/`. To try the
[example fixture](crates/site/tests/sites/valid) after installing from Git, get a copy of the release:

```sh
git clone --depth 1 --branch v0.1.1 https://github.com/rust-edu/rust-edu-cms
cd rust-edu-cms
```

From the checkout, copy the fixture to a new directory and build it there.

```sh
example_dir=$(mktemp -d)
cp -R crates/site/tests/sites/valid/. "$example_dir/"
cd "$example_dir"
edu check
edu build
edu serve --drafts
```

`edu build` writes `public/` under the current directory. The preview serves drafts at
<http://127.0.0.1:1111/> until you press Ctrl-C. To build under a path, run
`edu build --base-url https://example.org/project`. The [generator guide](docs/generator.md)
describes the supported input and output.

## Use a crate from another Rust project

### Use the release tag

To render Markdown in another Rust application, add `edu-markdown` to the application's `Cargo.toml`
at the same tag.

```toml
[dependencies]
edu-markdown = { git = "https://github.com/rust-edu/rust-edu-cms", tag = "v0.1.1" }
```

Try it in `src/main.rs`. Running `cargo run` prints `<p>Hello, <strong>Rust</strong>!</p>`.

```rust
fn main() -> Result<(), edu_markdown::Error> {
    let html = edu_markdown::to_html("Hello, **Rust**!")?;
    print!("{html}");
    Ok(())
}
```

The same Git URL and tag work for `edu-site`, `edu-template`, and `edu-yaml`.

### Use a local checkout

For a Cargo project next to a checkout named `rust-edu-cms`, add this dependency to its
`Cargo.toml`. Adjust the relative path if the checkout lives elsewhere.

```toml
[dependencies]
edu-site = { path = "../rust-edu-cms/crates/site" }
```

The CLI uses its working directory as the site root. A Rust caller passes the site root and an
output writer to `edu_site::run`. For example, this function checks a site supplied by the caller.

```rust
use std::io::Write;
use std::path::Path;

use edu_site::{Command, Error};

pub fn check_site(root: &Path, out: &mut impl Write) -> Result<(), Error> {
    edu_site::run(&Command::Check, root, out)
}
```

The other packages work as path dependencies in the same way.

| Package | Source | Entry points |
|---|---|---|
| `edu-markdown` | [crates/markdown](crates/markdown) | `to_html` renders the supported Markdown subset. |
| `edu-yaml` | [crates/yaml](crates/yaml) | `parse` reads YAML and `parse_front_matter` reads a page header. |
| `edu-template` | [crates/template](crates/template) | `Template::parse` and `Template::render` render a layout from a `Value` tree. |

## Change the generator

Run the checks from the repository root. `rust-toolchain.toml` selects the Rust they use. Each needs Rust; the
cooldown test also needs Ruby, and the image commands need Docker.

| Command | What it does |
|---|---|
| `make check` | Checks the lockfile (only the four crates, none from elsewhere), that the `Dockerfile` and `rust-toolchain.toml` name the same Rust, the format, the lints and the tests, offline, and tests the release tag and Rust cooldown scripts. Run it before proposing a change. |
| `make check-website` | Clones rust-edu.org's `main` into `.cache/website` and checks it with the `edu` of this checkout: every page and link, the feed IDs of a fork, and two builds that must be the same. `WEBSITE=../rust-edu.github.io` uses a checkout of your own instead. |
| `make guard-rust-cooldown` | Checks that a changed Rust pin is at least a week old, against `origin/main` or `RUST_COOLDOWN_BASE`. |
| `make install` | Installs `edu` from this checkout. |
| `make test-image` | Builds the static Linux images of the `Dockerfile` and checks, builds and serves the fixture site and the website with them. |

CI runs `make check` and `make check-website` for each pull request and push to `main`, and the cooldown for each
pull request. Merging into `main` requires a pull request with a passing `check` against the current base.
GitHub blocks force pushes to `main` and deletion of the branch. If a change tightens a check of `edu`,
fix any affected website content in a pull request there first so `make check-website` passes.

To preview the website with your change, run this from a website checkout beside this one; the website's
`make serve-candidate CANDIDATE=../rust-edu-cms` does the same.

```sh
cargo run --manifest-path ../rust-edu-cms/Cargo.toml -p edu-site -- serve --drafts
```

## Release

1. Set `[workspace.package] version` in `Cargo.toml`, update `Cargo.lock` and the install commands in this README,
   and merge those changes into `main` through a pull request.
2. From a checkout of that merged commit, create and push an annotated tag. For version `0.2.0`, run
   `git tag -a v0.2.0 -m 'edu 0.2.0'` and `git push origin v0.2.0`.
   Creating the tag starts **Release edu**. On x86-64 and ARM64 Linux it runs the workspace tests and checks,
   builds and serves both the fixture site and rust-edu.org. It publishes one multi-architecture image version, such as
   `ghcr.io/rust-edu/rust-edu-cms:0.2.0`, and attaches both CLI archives, `SHA256SUMS` and `image-digest.txt`
   to the GitHub Release. The `release` deployment links to that release. To retry a failure, re-run the failed
   jobs from the original tag's Actions run.
3. To adopt the release on rust-edu.org, open a pull request in the website repository that writes the full ID of
   the tagged commit into `generator.rev`. To roll back, restore the previous ID.

The first tag published by this workflow creates the `rust-edu-cms` container package. GitHub creates new
container packages as private. To allow anonymous pulls, a package admin can set its visibility to **Public**.
Verification downloads the release assets anonymously and compares the binaries with the images pulled by
digest on both architectures. It uses read-only credentials for private packages and pulls public packages
anonymously. [GitHub Container registry](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry)
