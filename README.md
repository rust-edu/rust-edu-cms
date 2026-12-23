# edu-cms

`edu-cms` checks, builds and serves Markdown sites through a terminal dashboard or a noninteractive CLI.
The `edu-site` Cargo package provides both `edu-cms` and the existing `edu` executable, along with the
`edu_site` Rust library. Three smaller libraries handle Markdown, YAML and HTML templates. A fifth crate, `edu-demo`,
will record GIFs for this README. It currently provides only the GIF encoder and is excluded from releases.
All five use the Rust standard library and share a version in [Cargo.toml](Cargo.toml).

`edu` builds <https://rust-edu.org/>, whose pages live in
[rust-edu/rust-edu.github.io](https://github.com/rust-edu/rust-edu.github.io). The generator moved here from that
repository on 2026-12-09, with its history; its earlier pull requests and issues stay there, so a commit message
that names `rust-edu.github.io#60` means pull request 60 of that repository.

## Install and build a site

### Build from this checkout

With Rust 1.99 or later, install the CLI from the repository root.

```sh
cargo install --path crates/site --bin edu-cms --locked --offline
edu-cms --version
```

Run the CLI inside a site containing `site.yaml`, `content/` and `layouts/`. To try it on a copy of the
fixture, start in the repository root.

```sh
example_dir=$(mktemp -d)
cp -R crates/site/tests/sites/valid/. "$example_dir/"
cd "$example_dir"
edu-cms
```

### Use the terminal dashboard

`edu-cms` or `edu-cms tui` opens the dashboard. Enter `c` to check every page, `b` to build `public/`,
or `d` to include or exclude drafts on the next build. Press Enter after each key. The dashboard shows
the result and file-level diagnostics. Use `n` and `p` to page through longer reports and `q` to quit.

#### Try it on rust-edu.org

From a [website checkout](https://github.com/rust-edu/rust-edu.github.io) beside `rust-edu-cms`, run
`edu-cms` if you have it installed. To use this generator checkout instead, run

```sh
cargo run --manifest-path ../rust-edu-cms/Cargo.toml --bin edu-cms
```

To use the image pinned in the website's `Dockerfile`, run these commands from the same website folder.

```sh
image=$(sed -n 's/^FROM \(ghcr\.io\/rust-edu\/edu-cms:[^ ]*\) AS edu-cms$/\1/p' Dockerfile)
docker run --rm -it --user "$(id -u):$(id -g)" -v "$PWD:/site" "$image" tui
```

Try `c`, `b`, `d`, `b`, then `q`, pressing Enter after each key. This checks the site, builds it in
`public/`, rebuilds it with drafts and quits.

### Run in an existing pipeline

From the site root, use `edu-cms ci` to check every page and then build the site into `public/`.
A failed check stops the build. The default build excludes drafts. For a preview at a different address, run
`edu-cms ci --drafts --base-url https://example.org/project`. Pipelines with separate stages can use
`edu-cms check` and `edu-cms build` independently.

The commands write summaries to stdout and diagnostics to stderr. Exit status `0` means success, `1` means
a site or I/O error, and `2` means a usage error. For a local preview, `edu-cms serve --drafts` serves the
site at <http://127.0.0.1:1111/>. [Generator guide](docs/generator.md)

### Install a tagged release

Install the CLI of a tagged release with Cargo, or download its static Linux binary.
Releases through `0.1.1` provide the earlier `edu` executable, from source only: build it from the
[`v0.1.1` tag](https://github.com/rust-edu/rust-edu-cms/tree/v0.1.1) with
`cargo install --git https://github.com/rust-edu/rust-edu-cms --tag v0.1.1 --locked edu-site`.

Include the package name `edu-site` even with `--bin edu-cms`. On revisions that include `edu-demo`,
`cargo install --git` needs the package name because both packages provide binaries.

```sh
cargo install --git https://github.com/rust-edu/rust-edu-cms --tag v0.2.2 --locked --bin edu-cms edu-site
```

On Linux, download and verify the archive in an empty directory. Use `arch=arm64` for ARM64.

```sh
version=0.2.2
arch=amd64
base=https://github.com/rust-edu/rust-edu-cms/releases/download/v$version
archive=edu-cms-$version-linux-$arch.tar.gz
curl -fLO "$base/$archive"
curl -fLO "$base/SHA256SUMS"
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf "$archive"
sha256sum --check edu-cms.sha256
./edu-cms --version
```

The checksums show that the download is whole. Releases after `0.2.2` also have a signed record of where they were
built. Use the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`, to check that this
repository's release workflow built the archive from that tag.

```sh
gh attestation verify "$archive" --repo rust-edu/rust-edu-cms \
  --signer-workflow rust-edu/rust-edu-cms/.github/workflows/release.yml --source-ref "refs/tags/v$version"
```

The release also provides `image-digest.txt` with the full image reference for `ghcr.io/rust-edu/edu-cms`.
From the site directory, set `base` as above and run the following. Sign in to `ghcr.io` with read access
if the package is private. For the dashboard, pass `-it` to Docker and use `tui` as the command.

```sh
image=$(curl -fsSL "$base/image-digest.txt")
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/site" "$image" ci
```

## Use a crate from another Rust project

### Use the release tag

To render Markdown in another Rust application, add `edu-markdown` to the application's `Cargo.toml`
at the same tag.

```toml
[dependencies]
edu-markdown = { git = "https://github.com/rust-edu/rust-edu-cms", tag = "v0.2.2" }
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

`edu_site::run_dashboard` runs the dashboard of `edu-cms` on any input and output. It takes the site root, the
directory to show on the `Site` line, the input, the output, and a `Redraw` that says whether to clear the
screen before each frame. For example, this function opens it in a terminal.

```rust
use std::io;
use std::path::Path;

use edu_site::Redraw;

pub fn open_dashboard(root: &Path) -> io::Result<()> {
    let (input, mut out) = (io::stdin().lock(), io::stdout().lock());
    edu_site::run_dashboard(root, root, input, &mut out, Redraw::Clear)
}
```

The other packages work as path dependencies in the same way.

| Package | Source | Entry points |
|---|---|---|
| `edu-markdown` | [crates/markdown](crates/markdown) | `to_html` renders the supported Markdown subset. |
| `edu-yaml` | [crates/yaml](crates/yaml) | `parse` reads YAML and `parse_front_matter` reads a page header. |
| `edu-template` | [crates/template](crates/template) | `Template::parse` and `Template::render` render a layout from a `Value` tree. |

## Change the generator

Run the checks from the repository root. `rust-toolchain.toml` selects Rust for the workspace checks.
The terminal tests of the dashboard run the CLI in a pseudo-terminal that `script` opens: util-linux's on Linux,
or the system's own on macOS and FreeBSD.
The release-workflow tests and the cooldown guard use Mike Farah's `yq` v4 to read YAML. The offline release
retry tests use `jq`. Install both with `brew install yq jq` on macOS. The cooldown guard uses `curl` to fetch
publication dates for changed pins.
The image commands use Docker, and `make shellcheck` uses [ShellCheck](https://www.shellcheck.net/).

| Command | What it does |
|---|---|
| `make check` | Checks the lockfile and Rust pins, runs formatting, linting and offline tests, exercises the dashboard in a terminal, and tests the guards, website fetch, release tags, publication retries and Rust cooldown. |
| `make check-website` | Runs `edu-cms ci` on rust-edu.org's current `main`, checks the feed IDs of a fork, compares two builds and drives the dashboard on a fresh copy. It runs none of the website's own scripts. `WEBSITE=../rust-edu.github.io` uses a local website checkout. |
| `make shellcheck` | Lints the shell scripts. |
| `make guard-rust-cooldown` | Compiles the guard with the Rust version pinned at the merge base with `origin/main` or `RUST_COOLDOWN_BASE`. Checks changed Rust releases and Docker digests against the cooldown in `.github/dependabot.yml` before CI installs the proposed toolchain. |
| `make install` | Installs `edu-cms` and `edu` from this checkout. |
| `make test-image` | Builds the static Linux images of the `Dockerfile` and checks, builds and serves the fixture site and the website with them. |

`make website` needs its own detached checkout in `.cache/website`. It refuses symbolic links and checked-out
branches and saves a damaged cache alongside the new one. To use an existing website checkout without changing
it, run `make check-website WEBSITE=../rust-edu.github.io`.

CI runs `make check`, `make shellcheck` and `make check-website` for each pull request and push to `main`, and the cooldown for each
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
2. In GitHub, open **Actions → Create release tag → Run workflow**. Select `main`, enter the version tag
   (for example, `v0.2.2`), and click **Run workflow**. The workflow checks the version in `Cargo.toml`,
   creates an annotated tag at the selected commit, then uses GitHub's built-in token to start **Release edu-cms**
   on that tag. [Create release tag](https://github.com/rust-edu/rust-edu-cms/actions/workflows/create-release-tag.yml)
3. Follow **Release edu-cms** in Actions. It tests the workspace, builds and serves both the fixture site and
   rust-edu.org on x86-64 and ARM64 Linux, then publishes one image version such as `ghcr.io/rust-edu/edu-cms:0.2.2`.
   The GitHub Release includes both CLI archives, `SHA256SUMS` and `image-digest.txt`. The `release` deployment
   links to that release. [Release runs](https://github.com/rust-edu/rust-edu-cms/actions/workflows/release.yml)
4. To adopt the release on rust-edu.org, open a pull request in the website repository that writes the full ID of
   the tagged commit into `generator.rev`. To roll back, restore the previous ID.

To create the tag from a checkout of the merged commit, run `git tag -a v0.2.2 -m 'edu-cms 0.2.2'` and
`git push origin v0.2.2`. A maintainer's tag push starts the same release workflow.

If the requested tag differs from the workspace version, merge the version change and start a new
**Create release tag** run on `main`. **Re-run failed jobs** uses the original commit. Use it for a
temporary tag creation or dispatch failure, or in **Release edu-cms** to retry a failed build or publication.

Once the image has been pushed, keep it. **Re-run all jobs** replaces the tested images with new builds that may
have different digests. The original run keeps its tested images for 7 days.

- **Unpublished or draft release.** Use **Re-run failed jobs** on the original run. It checks both platforms
  against the tested images and fills in missing draft assets after comparing the existing ones. Even a draft
  records the original digest in its notes.
- **Published release.** Keep the image and all assets. A retry verifies them without replacing them.
  If the image is missing, investigate and restore the exact digest recorded in `image-digest.txt`.

If the original artifacts have expired or been replaced and a rebuild is necessary, release a new version.
Never delete the original image to make a retry pass. Existing downloads and website pins depend on it.

The first tag published by this workflow creates the `edu-cms` container package. GitHub creates new
container packages as private. To allow anonymous pulls, a package admin can set its visibility to **Public**.
Verification downloads the release assets anonymously and compares the binaries with the images pulled by
digest on both architectures. It uses read-only credentials for private packages and pulls public packages
anonymously. [GitHub Container registry](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry)
