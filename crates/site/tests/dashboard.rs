//! Drives the dashboard of the library through in-memory input and output, and compares whole
//! frames. `tui.rs` runs the built `edu-cms` in a terminal.

use std::cell::RefCell;
use std::fs;
use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

use edu_site::{Command, Redraw, run_dashboard};

#[path = "support/fixture.rs"]
mod fixture;

/// The directory that the frames show, which is not the root of any site here.
const SHOWN: &str = "/home/rustacean/my-site";
const PROMPT: &str = "Action (key + Enter)> ";
const CHECKED: &str = "Check passed\n  checked 8 pages with 4 layouts\n";

fn site(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/sites")
        .join(name)
}

/// What the dashboard of the site in `root` writes for the lines of `input`.
fn output(root: &Path, input: &str, redraw: Redraw) -> io::Result<String> {
    let mut out = Vec::new();
    run_dashboard(root, Path::new(SHOWN), input.as_bytes(), &mut out, redraw)?;
    String::from_utf8(out).map_err(io::Error::other)
}

/// The text before each prompt of the dashboard, then what follows the last prompt.
fn frames(root: &Path, input: &str) -> io::Result<Vec<String>> {
    let shown = output(root, input, Redraw::Append)?;
    Ok(shown.split(PROMPT).map(str::to_owned).collect())
}

/// A frame up to its prompt, with `below` under the menu.
fn frame(drafts: &str, below: &str) -> String {
    format!(
        "edu-cms {}\nSite  {SHOWN}\n\n\
         [c] Check all pages    [b] Build public/\n\
         [d] Build drafts: {drafts}    [q] Quit\n\n{below}",
        env!("CARGO_PKG_VERSION")
    )
}

/// A copy of the fixture `valid` to build, deleted at the end of the test.
struct Copy(PathBuf);

impl Copy {
    fn new(name: &str) -> io::Result<Self> {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("dashboard-{name}-{}", process::id()));
        // An interrupted run leaves its folder behind, and process IDs come round again.
        if root.try_exists()? {
            fs::remove_dir_all(&root)?;
        }
        let copy = Self(root);
        fixture::copy(&site("valid"), &copy.0)?;
        Ok(copy)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_check_shows_its_report_below_the_menu() -> io::Result<()> {
    let expected = [
        frame("excluded", ""),
        frame("excluded", CHECKED),
        String::new(),
    ];
    assert_eq!(frames(&site("valid"), "c\nq\n")?, expected);
    Ok(())
}

#[test]
fn a_build_writes_the_drafts_only_while_they_are_included() -> io::Result<()> {
    const LIVE: &str = "Build passed\n  wrote 5 pages and 10 files to public/\n";
    const PREVIEW: &str = "Build passed\n  wrote 8 pages and 11 files to public/\n";
    let copy = Copy::new("build")?;
    let draft = copy.0.join("public/news/draft/index.html");

    let expected = [
        frame("excluded", ""),
        frame("excluded", LIVE),
        // The toggle keeps the last report on screen.
        frame("included", LIVE),
        frame("included", PREVIEW),
        String::new(),
    ];
    assert_eq!(frames(&copy.0, "b\nd\nb\nq\n")?, expected);
    assert!(draft.is_file());

    let expected = [
        frame("excluded", ""),
        frame("included", ""),
        frame("excluded", ""),
        frame("excluded", LIVE),
        String::new(),
    ];
    assert_eq!(frames(&copy.0, "d\nd\nb\nq\n")?, expected);
    assert!(!draft.exists());
    Ok(())
}

#[test]
fn a_long_report_has_pages_that_stop_at_the_first_and_the_last() -> io::Result<()> {
    let root = site("unrenderable");
    let error = edu_site::run(&Command::Check, &root, &mut Vec::new()).unwrap_err();
    let report = edu_site::report_for("edu-cms", &error);
    let lines: Vec<&str> = report.lines().collect();
    let page = |number: usize| {
        let mut below = String::from("Check failed\n");
        for line in lines.iter().skip((number - 1) * 8).take(8) {
            below.push_str(&format!("  {line}\n"));
        }
        below.push_str(&format!("Page {number} of 3    [p] Previous    [n] Next\n"));
        frame("excluded", &below)
    };
    // 22 errors, then the line that counts them.
    assert_eq!(lines.len(), 23);

    let shown = frames(&root, "c\np\nn\nn\nn\np\nc\nq\n")?;
    let expected = [
        frame("excluded", ""),
        page(1),
        page(1),
        page(2),
        page(3),
        page(3),
        page(2),
        // A new report opens at its first page.
        page(1),
        String::new(),
    ];
    assert_eq!(shown, expected);
    Ok(())
}

#[test]
fn a_report_that_fills_its_last_page_has_no_empty_page_after_it() -> io::Result<()> {
    // 15 errors, then the line that counts them, which ends the second page of 8.
    let shown = frames(&site("links"), "c\nn\nq\n")?;
    let end = "  edu-cms: 15 errors in the site\nPage 2 of 2 ";
    assert!(shown[2].contains(end), "{shown:?}");
    Ok(())
}

#[test]
fn the_page_keys_do_nothing_without_more_pages() -> io::Result<()> {
    let expected = [
        frame("excluded", ""),
        frame("excluded", ""),
        frame("excluded", ""),
        frame("excluded", CHECKED),
        frame("excluded", CHECKED),
        frame("excluded", CHECKED),
        String::new(),
    ];
    assert_eq!(frames(&site("valid"), "n\np\nc\nn\np\nq\n")?, expected);
    Ok(())
}

#[test]
fn an_unknown_key_shows_a_notice_once_below_the_report() -> io::Result<()> {
    let notice = format!("{CHECKED}Choose a key shown in the dashboard.\n");
    let expected = [
        frame("excluded", ""),
        frame("excluded", CHECKED),
        frame("excluded", &notice),
        // Enter alone is no key of the menu.
        frame("excluded", &notice),
        frame("included", CHECKED),
        String::new(),
    ];
    assert_eq!(frames(&site("valid"), "c\nx\n\nd\nq\n")?, expected);
    Ok(())
}

#[test]
fn an_action_can_be_its_whole_word_with_spaces_around_it() -> io::Result<()> {
    let copy = Copy::new("words")?;
    let words = " check\ndrafts \r\nbuild\nnext\nprevious\nquit\n";
    assert_eq!(
        frames(&copy.0, words)?,
        frames(&copy.0, "c\nd\nb\nn\np\nq\n")?
    );
    // Only a report of more than one page tells `next` from `previous`.
    let long = site("unrenderable");
    assert_eq!(
        frames(&long, "check\nnext\nnext\nprevious\nquit\n")?,
        frames(&long, "c\nn\nn\np\nq\n")?
    );
    Ok(())
}

#[test]
fn the_end_of_the_input_quits_on_a_new_line() -> io::Result<()> {
    let root = site("valid");
    let opening = frame("excluded", "");
    assert_eq!(frames(&root, "")?, [opening.clone(), "\n".to_owned()]);
    // The last line counts without its Enter.
    let expected = [opening, frame("excluded", CHECKED), "\n".to_owned()];
    assert_eq!(frames(&root, "c")?, expected);
    Ok(())
}

#[test]
fn only_the_redraw_that_clears_writes_escape_sequences_before_each_frame() -> io::Result<()> {
    let root = site("valid");
    let input = "c\nx\nq\n";
    let appended = output(&root, input, Redraw::Append)?;
    assert!(!appended.contains('\x1b'), "{appended:?}");
    let cleared = appended.replace("edu-cms ", "\x1b[2J\x1b[Hedu-cms ");
    assert_eq!(output(&root, input, Redraw::Clear)?, cleared);
    Ok(())
}

/// The recorder of Plan 0006 runs the dashboard in a temporary directory and shows a fixed one.
#[test]
fn no_frame_shows_the_root_when_another_directory_is_shown() -> io::Result<()> {
    // `tests/sites` has no `content/` of its own, so the report names a folder it cannot read.
    for root in [site("valid"), site("unrenderable"), site(".")] {
        let shown = output(&root, "c\nn\nn\nq\n", Redraw::Append)?;
        assert_eq!(shown.matches(&format!("\nSite  {SHOWN}\n")).count(), 4);
        assert!(!shown.contains(env!("CARGO_MANIFEST_DIR")), "{shown}");
    }
    Ok(())
}

#[test]
fn the_directory_shows_control_characters_as_escapes() -> io::Result<()> {
    let mut out = Vec::new();
    let directory = Path::new("/home/\x1b[2J\nSite  /elsewhere");
    let root = site("valid");
    run_dashboard(&root, directory, &b"q\n"[..], &mut out, Redraw::Append)?;
    let shown = String::from_utf8(out).map_err(io::Error::other)?;
    let line = "\nSite  /home/\\u{1b}[2J\\nSite  /elsewhere\n\n";
    assert!(shown.contains(line), "{shown:?}");
    Ok(())
}

/// An output that shows its text only when it is flushed.
struct Screen<'a> {
    pending: Vec<u8>,
    shown: &'a RefCell<Vec<u8>>,
}

impl Write for Screen<'_> {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.pending.write(text)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.shown.borrow_mut().append(&mut self.pending);
        Ok(())
    }
}

/// An input that gives one line at a time, and only at a prompt.
struct Keys<'a> {
    lines: std::slice::Iter<'a, &'a str>,
    shown: &'a RefCell<Vec<u8>>,
}

impl Read for Keys<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // Taking the text makes each line need a frame of its own.
        let shown = std::mem::take(&mut *self.shown.borrow_mut());
        let text = String::from_utf8_lossy(&shown);
        assert!(text.ends_with(PROMPT), "asked for a line after {text:?}");
        let line = self.lines.next().copied().unwrap_or_default();
        line.as_bytes().read(buffer)
    }
}

/// The recorder of Plan 0006 keeps a frame when the dashboard asks for a line.
#[test]
fn each_frame_is_complete_before_the_dashboard_asks_for_a_line() -> io::Result<()> {
    let shown = RefCell::new(Vec::new());
    let mut screen = Screen {
        pending: Vec::new(),
        shown: &shown,
    };
    let keys = Keys {
        lines: ["c\n", "x\n", "d\n"].iter(),
        shown: &shown,
    };
    let (root, directory) = (site("valid"), Path::new(SHOWN));
    let input = BufReader::new(keys);
    run_dashboard(&root, directory, input, &mut screen, Redraw::Clear)
}

#[test]
fn a_failing_input_or_output_ends_the_dashboard_with_its_error() {
    struct Broken;

    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(ErrorKind::ConnectionReset.into())
        }
    }

    let (root, directory) = (site("valid"), Path::new(SHOWN));
    let input = BufReader::new(Broken);
    let error =
        run_dashboard(&root, directory, input, &mut Vec::new(), Redraw::Append).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ConnectionReset);

    let mut full = &mut [0; 40][..];
    let error =
        run_dashboard(&root, directory, &b"q\n"[..], &mut full, Redraw::Append).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::WriteZero);
}
