# Plan 0006 — Terminal Demo GIFs

**Date:** 2026-12-09 · **Status:** accepted on 2026-12-10 (see Decisions) · **Follows:**
[Plan 0005](https://github.com/rust-edu/rust-edu.github.io/blob/main/docs/design/Plan-0005%E2%80%94Generator-Workspace-Separation.md)

**Goal:** the README shows the `edu-cms` dashboard at work, in two animated GIFs: one checks and builds a site and
turns drafts on, the other pages through a report of errors. A fifth crate, `edu-demo`, on the standard library
alone, records them from short text scripts called tapes. Every GIF has the same size, 1120 × 630 pixels (16:9),
the same font, colors and typing speed, and comes out byte for byte the same on any computer with the Rust of
`rust-toolchain.toml`. A person or an AI agent on another computer runs `make demos` after a change and gets the
same files, and `make check` fails when a GIF in the README no longer matches the dashboard.

End-to-end tests in Rust replace the Ruby test of the dashboard. They run the built `edu-cms` in a real terminal: on
the fixture sites in `make check`, and on a copy of rust-edu.org in `make check-website`, whose steps are the ones
the README gives for opening the dashboard on the website.

## Where things stand

Measured on `main` at 262323e.

- **The dashboard is simple to replay.** `crates/site/src/bin/edu-cms/tui.rs` (134 lines) reads one line per action
  from a terminal in its normal line mode, so the terminal itself shows each typed key and moves to the next line on
  Enter. The dashboard writes printable text and `\n`, and, when `TERM` is set and is not `dumb`, `ESC [2J ESC [H`
  before each frame. It uses no colors, no cursor movement, no raw mode and no alternate screen. It escapes control
  characters that come from the site's files.
- **What a real terminal shows.** Run through `script(1)` on macOS with `TERM=xterm`, the action `c` gives
  `Action (key + Enter)> c\r\n`, then `ESC [2J ESC [H` and the next frame: the terminal echoes the key and Enter, and
  turns each `\n` of the dashboard into `\r\n`. These are the bytes that the demo runner replays.
- **A frame is about 18 rows.** Six rows of header and menu, a heading, at most 8 report lines, a page line, a
  notice and the prompt. Lines of a report are longer than most terminals: in the fixtures, `broken` reaches 95
  columns, `unrenderable` 168 and `links` 202, and a terminal wraps them.
- **One test drives a real terminal, in Ruby.** `crates/site/tests/tui.rb` runs the built `edu-cms` in a
  pseudo-terminal from Ruby's `PTY`, on the `valid` and `unrenderable` fixtures. No Rust test drives the dashboard,
  since it lives in the binary.
- **The website never opens the dashboard.** `make check-website` runs `edu-cms ci` on a copy of rust-edu.org. The
  website's own Makefile takes `EDU_CMS=PATH` for `check-site`, `build` and `serve`, and has no step for the
  dashboard.
- **The README has no picture.** The dashboard is one paragraph of "Use the terminal dashboard".
- **The workspace takes nothing from outside.** `unsafe_code` is forbidden, `scripts/check-lock.sh` allows exactly
  four crates, and the checks run `--offline`. The standard library offers no pseudo-terminal (opening one needs
  `ioctl`, so `unsafe`), no font rasterizer and no GIF encoder.

## Options

| Option | For | Against |
|---|---|---|
| **A. `edu-demo`, a fifth crate on the standard library** (chosen) | Byte-identical output, offline, on Linux, macOS and Windows; `make check` can compare the GIFs; nothing new to update or audit | About 2,000 lines to own (an estimate); its terminal knows only what the dashboard prints; the GIFs run the dashboard in the same process, so the end-to-end tests must cover the real binary in a real terminal; a fifth crate changes a rule of `AGENTS.md` and the PR template |
| B. A tool outside the workspace, with `portable-pty`, `vt100`, `fontdue` and `gif` | Runs the real binary in a real pseudo-terminal; TrueType fonts; about 400 lines | Crates and their updates from outside, with `unsafe` in them; a network fetch on the first build; output can change with any of their versions; not checked by the offline `make check` |
| C. VHS tapes | The usual tool for terminal GIFs | Go, `ttyd`, `ffmpeg` and a browser; output changes with their versions and the fonts of the computer; not Rust |
| D. `asciinema rec`, rendered by `agg` | `agg` is Rust | Recorded in real time, so timing differs on each run; tools to install; fonts of the computer |

A is the only option that gives the same bytes everywhere and that CI can check without a network, which is what
"the same on another computer" asks for.

## Design

### How a GIF is made

```text
docs/demos/check-and-build.tape
  → tape parser (strict, file:line:col errors)
  → runner: copies the demo site to a new temporary directory, shows a shell prompt,
            types `edu-cms`, then runs the dashboard in this process
            with a scripted input and a recording output
  → terminal model: a 100 × 28 grid that the output and the echo of typed keys write to
  → frames: a copy of the grid and the cursor, and how long it shows, in hundredths of a second
  → renderer: font, colors, window, cursor → 1120 × 630 pixels of 8 colors
  → GIF encoder: only the rectangle that changed since the last frame
  → docs/demos/check-and-build.gif
```

The runner owns the clock. The dashboard's input is a reader that the runner writes: when the dashboard asks for a
line, it has finished drawing, so the runner keeps a frame, then plays the tape's next steps (each typed key is a
frame, Enter is a frame) and hands over the line. No thread, no wall clock and no pseudo-terminal are involved.

### What every demo shares

One set of settings, in one file of `edu-demo`. Tapes cannot change them, and the tape parser refuses any command
that would. Changing one regenerates every GIF in the same pull request.

| Setting | Value |
|---|---|
| Terminal | 100 columns × 28 rows |
| Font | X11 misc-fixed `10x20` (public domain), a cell of 10 × 20 pixels, vendored as BDF: printable ASCII and Latin-1 |
| Canvas | 1120 × 630 pixels (16:9): 1000 × 560 of text, 60 pixels at each side, a 36-pixel title bar, 17 pixels above and below the text |
| Window | A plain title bar with three gray dots and the title `edu-cms`, so it reads as any terminal, not one product |
| Colors | 8: background, text, title bar, title, dots, cursor and two spare; no dithering, no anti-aliasing |
| Cursor | A steady block |
| Typing | 6 hundredths of a second a key; after Enter, 20 before the dashboard redraws |
| Directory shown | `/home/rustacean/my-site`, the shell prompt `my-site $ ` |
| Loop | Forever |

### Tapes

A tape is a text file, one step a line. `#` starts a comment line. Anything else is an error with its line and
column and a hint.

| Step | Meaning |
|---|---|
| `site <name>` | The first step: which site of `docs/demos/sites/` to copy |
| `type <text>` | Types the text, one key at a time; printable ASCII only |
| `enter` | Presses Enter. At the shell prompt, the line must be `edu-cms` or `edu-cms tui` |
| `sleep <seconds>` | Holds the current frame: `sleep 2`, `sleep 1.5`, `sleep 0.25` (read as hundredths, no floating point) |
| `expect <text>` | The screen shows the text once the dashboard has redrawn; otherwise an error with the tape's line and the screen. Adds no frame |

A tape that ends with the dashboard still open is an error ("type `q` and Enter"). The last `sleep` holds the last
frame before the GIF starts again. `expect` makes every demo a test as well: when the dashboard stops showing what a
tape says, `make check-demos` fails at that line, not only at the bytes of the GIF. This is the first demo:

```text
# Check a site, build it, then build it again with its drafts.
site my-site
type edu-cms
enter
sleep 1.5
type c
enter
expect Check passed
sleep 2
type b
enter
expect Build passed
sleep 2
type d
enter
expect Build drafts: included
sleep 1.5
type b
enter
sleep 2.5
type q
enter
sleep 3
```

### Byte for byte the same

- Every delay comes from the tape and the settings, never from a clock.
- Pixel math uses integers only, and no output depends on the order of a `HashMap`.
- The font is in the repository; no font of the computer is read.
- The site is copied to a new temporary directory, but the dashboard shows the fixed directory above, so the
  temporary path never reaches a frame.
- The dashboard shows the version of `edu-cms`, so a version change changes the GIFs. Step 1 of a release gains
  `make demos`.
- `make check-demos` records every tape in memory and compares the bytes with `docs/demos/*.gif`.

### Strict, like the rest of the generator

- The terminal model accepts printable characters, `\n` (as a terminal turns it into `\r\n`), `\r`, `ESC [2J` and
  `ESC [H`, and wraps and scrolls as a terminal does. Any other byte or sequence is an error with its offset and a
  hint, so a dashboard that starts to print colors fails `make check-demos` and names the file to extend, rather than
  drawing escape codes into a GIF.
- A character outside the vendored font is an error that names it, never a substitute glyph.
- The BDF reader accepts the keywords of the vendored file and refuses others.

### End-to-end tests, in Rust

The GIFs run the dashboard in the same process. The end-to-end tests run what a person runs: the built `edu-cms`,
in a real terminal. They are Rust integration tests of `edu-site`, so `cargo test` runs them, and no Ruby is left in
the tests of the dashboard.

- **A real terminal without `unsafe`.** A helper, `crates/site/tests/support/terminal.rs`, starts the binary that
  Cargo names in `CARGO_BIN_EXE_edu-cms` inside a pseudo-terminal that `script(1)` opens: `script -q /dev/null CMD
  ARGS` on macOS and the BSDs, `script -qec CMD /dev/null` with util-linux on Linux. Both systems ship `script` in
  their base. The helper writes keys, reads on a thread with a timeout, waits for the prompt
  `Action (key + Enter)> `, and kills the child if a step times out. The tests are for Unix only (`cfg(unix)`), as
  Ruby's `PTY` is today.
- **The dashboard on the fixtures, in `make check`.** `crates/site/tests/tui.rs` takes over every case of `tui.rb`:
  the first frame clears the screen under `TERM=xterm`, check, build without drafts, the drafts toggle and a build
  that writes the draft, three pages of the `unrenderable` report with `n` and `p`, and no escape byte under
  `TERM=dumb`. It adds a key that the menu does not show, and one test of the exact bytes of one action (the echo,
  `\r\n`, then `ESC [2J ESC [H`), the bytes that the demo runner replays, so a GIF and a real terminal stay alike.
  `tui.rb` and the Ruby line of `make test` go.
- **The dashboard on rust-edu.org, in `make check-website`.** `crates/site/tests/website.rs` is a test target with
  `test = false`, so a plain `cargo test` skips it, and it fails with a hint when `EDU_WEBSITE` is unset. `make
  check-website` sets that variable to the website checkout. The test copies the website's inputs as
  `tests/check-website.sh` does, opens the dashboard there and does what a website author does: `c` shows
  `Check passed` with the same report as `edu-cms check`, `b` writes `public/index.html`, `d` turns drafts on, `b`
  builds again, and `q` exits with status 0. The README gives the same steps for a website checkout: `edu-cms` from
  its folder, or `cargo run --manifest-path ../rust-edu-cms/Cargo.toml --bin edu-cms`, or the Docker image with
  `-it` and `tui`.

### Files

```text
crates/site/tests/
  support/terminal.rs         the script(1) terminal helper
  tui.rs                      the dashboard on the fixtures, in make check (replaces tui.rb)
  website.rs                  the dashboard on rust-edu.org, in make check-website
crates/demo/                  edu-demo: publish = false, std only, no unsafe
  src/main.rs                 edu-demo record TAPE... | edu-demo check TAPE...
  src/lib.rs
  src/settings.rs             the table above
  src/tape.rs                 tape parser
  src/terminal.rs             terminal model
  src/runner.rs               shell prompt, dashboard, frames
  src/font.rs                 BDF reader
  src/render.rs               window, text, cursor
  src/gif.rs                  GIF89a and LZW encoder
  fonts/10x20.bdf             the vendored subset, with its source and license in COMMENT lines
  tests/
docs/demos/
  README.md                   how the demos are made, and how to add one
  check-and-build.tape, check-and-build.gif
  diagnostics.tape, diagnostics.gif
  sites/my-site/              passes the check; has a draft
  sites/my-site-errors/       about 12 errors, each under 96 columns: two pages of the report
```

The demo sites are their own, not the test fixtures, so a change to a fixture does not change a GIF, and their
errors fit the 100 columns.

## Steps

Each step is one issue and one pull request, merged in order; the steps are the sub-issues of
[#13](https://github.com/rust-edu/rust-edu-cms/issues/13). Each passes `make check`. The end-to-end tests come
first, so that they guard the move of the dashboard in step 3.

1. **Test the dashboard end to end in Rust.** ([#14](https://github.com/rust-edu/rust-edu-cms/issues/14)) The `script(1)` helper and `crates/site/tests/tui.rs`, as above.
   Remove `tui.rb` and the Ruby line of `make test`; the README's "The terminal and release-workflow tests use Ruby"
   names only the release workflow.
2. **Test the dashboard on rust-edu.org.** ([#15](https://github.com/rust-edu/rust-edu-cms/issues/15)) `crates/site/tests/website.rs`, run by `make check-website`, and the
   README section that opens the dashboard on a website checkout.
3. **Move the dashboard into the `edu-site` library.** ([#16](https://github.com/rust-edu/rust-edu-cms/issues/16)) A public function takes the site root, the directory to show,
   the input, the output and whether to clear the screen before each frame (an enum, not a `bool`). `main.rs` calls
   it as `tui.rs` is called today. No visible change: the tests of steps 1 and 2 pass as they are. New tests drive
   it through in-memory input and output.
4. **Add the `edu-demo` crate with its GIF encoder.** ([#17](https://github.com/rust-edu/rust-edu-cms/issues/17)) The crate, its binary as a stub, and `gif.rs`: GIF89a, a global
   color table, the `NETSCAPE2.0` loop, a graphic control extension per frame (delay, disposal "do not dispose"), an
   image of the changed rectangle, LZW with codes of up to 12 bits and a clear code when the table fills. Adds
   `edu-demo` to `scripts/check-lock.sh`, `AGENTS.md`, the README and the PR template's "adds no crate". Tests decode
   the output with a decoder written for the tests and compare pixels.
5. **Vendor the font.** ([#18](https://github.com/rust-edu/rust-edu-cms/issues/18)) The subset of misc-fixed `10x20.bdf` from
   [xorg/font/misc-misc](https://gitlab.freedesktop.org/xorg/font/misc-misc), with its `COPYRIGHT "Public domain
   font. Share and enjoy."`, and the command that cut it in a `COMMENT`. A strict BDF reader and glyph lookup, with
   tests.
6. **Model the terminal.** ([#19](https://github.com/rust-edu/rust-edu-cms/issues/19)) The grid, the cursor, wrapping at the last column as xterm does, scrolling, and the
   strict parser of the bytes above, with tests for each, and for each refused sequence.
7. **Record a tape into frames.** ([#20](https://github.com/rust-edu/rust-edu-cms/issues/20)) The tape parser with `expect`, the demo sites, the shell prompt, the dashboard run
   with the scripted input, and the frame list. Tests check the text of the frames of a tape, the errors of bad
   tapes, a failed `expect`, and that a tape that ends inside the dashboard fails.
8. **Render the frames and write the GIF.** ([#21](https://github.com/rust-edu/rust-edu-cms/issues/21)) The window, the text, the cursor and the changed rectangle of each frame.
   The CLI: `record` writes `NAME.gif` beside `NAME.tape`, `check` compares and reports
   `docs/demos/NAME.gif:1:1: error: …; run make demos`. A test records one tape twice and compares the bytes.
   Measure the size of each GIF (the aim is under 1 MB) and the time of `make check-demos`.
9. **Put the GIFs in the README.** ([#22](https://github.com/rust-edu/rust-edu-cms/issues/22)) The two tapes, their GIFs, `docs/demos/README.md`, `make demos` and
   `make check-demos` (in `make check`), the README section with alt text, the `make demos` row in "Change the
   generator", `make demos` in step 1 of a release, and the rule in `AGENTS.md`: change a tape or the settings and
   run `make demos`; never edit a GIF by hand.

## Decisions

Taken by the maintainer on 2026-12-10.

1. **A crate of our own, with no crate from outside.** Option A. `edu-demo` joins the workspace on the standard
   library; `AGENTS.md`, the PR template and `scripts/check-lock.sh` change for this crate only. Plan 0004 proposes
   a fifth crate too, `edu-minify`; whichever lands second is the sixth.
2. **`make check-demos` is part of `make check`,** so the README never shows an older dashboard. A change to the
   dashboard's text, or a new version, regenerates the GIFs in the same pull request.
3. **The GIFs live in `docs/demos/`,** each beside its tape.
4. **End-to-end tests in Rust, not Ruby,** on the fixtures in `make check` and on rust-edu.org in
   `make check-website`.

## Out of scope

Colors in the dashboard, video formats, demos of `ci`, `build` or `serve`, and GIFs on rust-edu.org. A later tape
can show another command once the terminal model and the tape steps cover it. `tests/check-release-workflow.rb`
stays in Ruby: it checks a workflow file, not the dashboard. A `make dashboard` target in the website repository
would be an issue there, after step 2.

## Risks

- **Size.** Typed keys change a few cells, but each redraw changes most of the text. Unmeasured; step 8 measures it.
  If a GIF passes 1 MB, fewer frames or a shorter tape bring it down.
- **Width on GitHub.** GitHub shrinks a 1120-pixel image to the width of the README, so a 10-pixel character shows
  at about 8. If that is hard to read, 90 columns and a smaller canvas of the same 16:9 are the fallback.
- **`script(1)` differs by system.** util-linux and BSD take different arguments, and some util-linux versions end
  the session when their input ends. The helper keeps the input open until the dashboard quits. CI runs the tests on
  Linux; step 1 also runs them on macOS. Windows has no `script`, so the end-to-end tests do not build there.
- **Upkeep.** If the dashboard moves to raw mode or colors, the terminal model grows with it. The strict parser
  makes that an error in `make check`, never a wrong picture.
