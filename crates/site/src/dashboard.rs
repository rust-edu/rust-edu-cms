//! The dashboard of `edu-cms`. It draws a frame, then reads one action a line and draws the next
//! frame after each: the menu, the report of the last check or build, and a prompt.

use std::io::{self, BufRead, Write};
use std::path::Path;

use crate::{Command, Drafts, Options};

const PAGE_LINES: usize = 8;

/// How the dashboard starts each frame, the first one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    /// On a cleared screen, for a terminal that knows the escape sequences `ESC [2J` and `ESC [H`.
    Clear,
    /// After what is already there, without escape sequences, as for `TERM=dumb`.
    Append,
}

struct Results {
    heading: String,
    lines: Vec<String>,
    page: usize,
}

impl Results {
    fn run(label: &str, command: &Command, root: &Path) -> Self {
        let mut output = Vec::new();
        let (status, text) = match crate::run(command, root, &mut output) {
            Ok(()) => ("passed", String::from_utf8_lossy(&output).into_owned()),
            Err(error) => ("failed", crate::report_for("edu-cms", &error)),
        };
        Self {
            heading: format!("{label} {status}"),
            lines: text.lines().map(crate::printable).collect(),
            page: 0,
        }
    }

    fn pages(&self) -> usize {
        self.lines.len().div_ceil(PAGE_LINES).max(1)
    }

    fn draw(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "{}", self.heading)?;
        for line in self
            .lines
            .iter()
            .skip(self.page * PAGE_LINES)
            .take(PAGE_LINES)
        {
            writeln!(out, "  {line}")?;
        }
        if self.pages() > 1 {
            writeln!(
                out,
                "Page {} of {}    [p] Previous    [n] Next",
                self.page + 1,
                self.pages()
            )?;
        }
        Ok(())
    }
}

/// Runs the dashboard of `edu-cms` on the site in `root`, until the action `q` or the end of
/// `input`. Its `Site` line shows `directory`, which need not be `root`, with each control
/// character as its escape.
///
/// The dashboard writes a whole frame and flushes `out` before it asks `input` for a line. It
/// shows the errors of the site, and returns only those of reading `input` or writing `out`.
pub fn run_dashboard(
    root: &Path,
    directory: &Path,
    mut input: impl BufRead,
    out: &mut impl Write,
    redraw: Redraw,
) -> io::Result<()> {
    let directory = crate::printable(&directory.display().to_string());
    let mut drafts = Drafts::Exclude;
    let mut results: Option<Results> = None;
    let mut notice = None;
    let mut choice = String::new();
    loop {
        match redraw {
            Redraw::Clear => out.write_all(b"\x1b[2J\x1b[H")?,
            Redraw::Append => {}
        }
        let setting = match drafts {
            Drafts::Include => "included",
            Drafts::Exclude => "excluded",
        };
        writeln!(
            out,
            "edu-cms {}\nSite  {directory}\n",
            env!("CARGO_PKG_VERSION")
        )?;
        writeln!(out, "[c] Check all pages    [b] Build public/")?;
        writeln!(out, "[d] Build drafts: {setting}    [q] Quit\n")?;
        if let Some(last) = &results {
            last.draw(out)?;
        }
        if let Some(message) = notice.take() {
            writeln!(out, "{message}")?;
        }
        write!(out, "Action (key + Enter)> ")?;
        out.flush()?;
        choice.clear();
        if input.read_line(&mut choice)? == 0 {
            return writeln!(out);
        }
        match choice.trim() {
            "c" | "check" => results = Some(Results::run("Check", &Command::Check, root)),
            "b" | "build" => {
                let command = Command::Build(Options {
                    drafts,
                    base_url: None,
                });
                results = Some(Results::run("Build", &command, root));
            }
            "d" | "drafts" => {
                drafts = match drafts {
                    Drafts::Include => Drafts::Exclude,
                    Drafts::Exclude => Drafts::Include,
                };
            }
            "n" | "next" => {
                if let Some(last) = &mut results {
                    last.page = (last.page + 1).min(last.pages() - 1);
                }
            }
            "p" | "previous" => {
                if let Some(last) = &mut results {
                    last.page = last.page.saturating_sub(1);
                }
            }
            "q" | "quit" => return Ok(()),
            _ => notice = Some("Choose a key shown in the dashboard."),
        }
    }
}
