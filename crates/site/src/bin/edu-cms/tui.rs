use std::io::{self, BufRead, Write};
use std::path::Path;

use edu_site::{Command, Drafts, Options};

const PAGE_LINES: usize = 8;

struct Results {
    heading: String,
    lines: Vec<String>,
    page: usize,
}

impl Results {
    fn run(label: &str, command: &Command, site: &Path) -> Self {
        let mut output = Vec::new();
        let (status, text) = match edu_site::run(command, site, &mut output) {
            Ok(()) => ("passed", String::from_utf8_lossy(&output).into_owned()),
            Err(error) => ("failed", edu_site::report_for("edu-cms", &error)),
        };
        Self {
            heading: format!("{label} {status}"),
            lines: text.lines().map(terminal_text).collect(),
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

// A diagnostic or a path may contain terminal control characters from the site's files.
fn terminal_text(text: &str) -> String {
    let mut visible = String::new();
    for ch in text.chars() {
        if ch.is_control() {
            visible.extend(ch.escape_default());
        } else {
            visible.push(ch);
        }
    }
    visible
}

pub(super) fn run(
    site: &Path,
    mut input: impl BufRead,
    out: &mut impl Write,
    redraw: bool,
) -> io::Result<()> {
    let directory = terminal_text(&site.display().to_string());
    let mut drafts = Drafts::Exclude;
    let mut results: Option<Results> = None;
    let mut notice = None;
    let mut choice = String::new();
    loop {
        if redraw {
            out.write_all(b"\x1b[2J\x1b[H")?;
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
            "c" | "check" => results = Some(Results::run("Check", &Command::Check, site)),
            "b" | "build" => {
                let command = Command::Build(Options {
                    drafts,
                    base_url: None,
                });
                results = Some(Results::run("Build", &command, site));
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
