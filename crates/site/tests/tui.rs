//! Runs the dashboard in a pseudo-terminal and waits for each prompt before sending a key.
#![cfg(unix)]

use std::fs;
use std::io;
use std::path::Path;
use std::process;

#[path = "support/fixture.rs"]
mod fixture;
#[path = "support/terminal.rs"]
mod terminal;

use terminal::{Dashboard, PROMPT};

const SITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sites");

fn shows(frame: &str, expected: &str) {
    assert!(
        frame.contains(expected),
        "missing {expected:?} in:\n{frame}"
    );
}

fn quits(dashboard: Dashboard) -> io::Result<()> {
    let status = dashboard.quit()?;
    assert!(status.success(), "the dashboard exited with {status}");
    Ok(())
}

struct ScratchSite<'a>(&'a Path);

impl Drop for ScratchSite<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0);
    }
}

#[test]
fn check_build_and_toggle_drafts_from_the_default_dashboard() -> io::Result<()> {
    let site = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tui-{}", process::id()));
    if site.try_exists()? {
        fs::remove_dir_all(&site)?;
    }
    let _cleanup = ScratchSite(&site);
    fixture::copy(&Path::new(SITES).join("valid"), &site)?;
    let draft = site.join("public/news/draft/index.html");
    let mut dashboard = Dashboard::open(&site, "xterm", None)?;
    let opening = dashboard.frame()?;
    shows(&opening, "\x1b[2J\x1b[H");
    shows(&opening, "Build drafts: excluded");
    shows(&dashboard.press('c')?, "checked 8 pages with 4 layouts");
    shows(&dashboard.press('b')?, "Build passed");
    assert!(!draft.exists());
    shows(&dashboard.press('d')?, "Build drafts: included");
    shows(&dashboard.press('b')?, "wrote 8 pages and 11 files");
    assert!(draft.is_file());
    quits(dashboard)
}

#[test]
fn inspect_all_pages_of_diagnostics_in_a_plain_terminal() -> io::Result<()> {
    let mut dashboard =
        Dashboard::open(&Path::new(SITES).join("unrenderable"), "dumb", Some("tui"))?;
    let opening = dashboard.frame()?;
    assert!(!opening.contains('\x1b'), "{opening}");
    let first = dashboard.press('c')?;
    shows(&first, "Check failed");
    shows(&first, "Page 1 of 3");
    shows(&dashboard.press('n')?, "Page 2 of 3");
    let last = dashboard.press('n')?;
    shows(&last, "Page 3 of 3");
    shows(&last, "edu-cms: 22 errors in the site");
    shows(&dashboard.press('p')?, "Page 2 of 3");
    quits(dashboard)
}

#[test]
fn a_key_that_the_menu_does_not_show_asks_for_one_that_it_does() -> io::Result<()> {
    const NOTICE: &str = "Choose a key shown in the dashboard.";
    let mut dashboard = Dashboard::open(&Path::new(SITES).join("valid"), "dumb", None)?;
    dashboard.frame()?;
    shows(&dashboard.press('x')?, NOTICE);
    // The notice shows once, and the keys of the menu still work.
    let next = dashboard.press('d')?;
    shows(&next, "Build drafts: included");
    assert!(!next.contains(NOTICE), "{next}");
    quits(dashboard)
}

/// Inside a terminal, the dashboard still refuses to start when its input or its output alone goes
/// elsewhere, and says so on the terminal through its error output.
#[test]
fn the_dashboard_needs_the_terminal_for_both_its_input_and_its_output() -> io::Result<()> {
    #[derive(Debug)]
    enum Stream {
        Input,
        Output,
    }

    let site = Path::new(SITES).join("valid");
    for stream in [Stream::Input, Stream::Output] {
        let redirect = match stream {
            Stream::Input => " </dev/null",
            Stream::Output => " >/dev/null",
        };
        let (shown, status) = Dashboard::start(&site, "xterm", Some("tui"), redirect)?.wait()?;
        assert_eq!(status.code(), Some(2), "{stream:?}: {shown}");
        assert_eq!(
            shown,
            "edu-cms: the TUI requires a terminal for input and output. \
             Use 'edu-cms ci' in a pipeline.\r\n",
            "{stream:?}"
        );
    }
    Ok(())
}

/// The bytes of one action, as a terminal shows them: the echo of the key and of Enter, then a
/// cleared screen and every line again, each ending in `\r\n`. The demo GIFs of Plan 0006 replay
/// these bytes, so this test keeps a GIF and a real terminal alike.
#[test]
fn one_action_echoes_its_key_then_clears_the_screen_and_redraws_each_line() -> io::Result<()> {
    let site = Path::new(SITES).join("valid");
    // The dashboard shows its working directory, which the system gives without symbolic links.
    let shown = fs::canonicalize(&site)?;
    let menu = [
        "\x1b[2J\x1b[H",
        "edu-cms ",
        env!("CARGO_PKG_VERSION"),
        "\r\nSite  ",
        &shown.display().to_string(),
        "\r\n\r\n",
        "[c] Check all pages    [b] Build public/\r\n",
        "[d] Build drafts: excluded    [q] Quit\r\n\r\n",
    ]
    .concat();
    let mut dashboard = Dashboard::open(&site, "xterm", None)?;
    assert_eq!(dashboard.frame()?, format!("{menu}{PROMPT}"));
    assert_eq!(
        dashboard.press('c')?,
        format!("c\r\n{menu}Check passed\r\n  checked 8 pages with 4 layouts\r\n{PROMPT}")
    );
    quits(dashboard)
}
