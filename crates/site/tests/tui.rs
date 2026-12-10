//! Runs the dashboard in a pseudo-terminal and waits for each prompt before sending a key.
#![cfg(unix)]

use std::fs;
use std::io::{self, PipeWriter, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{self, Child, Command};
use std::thread;
use std::time::{Duration, Instant};

#[path = "support/fixture.rs"]
mod fixture;

const TIMEOUT: Duration = Duration::from_secs(5);
const CMS: &str = env!("CARGO_BIN_EXE_edu-cms");
const SITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sites");

struct Dashboard {
    child: Child,
    input: PipeWriter,
    output: UnixStream,
}

impl Dashboard {
    fn open(site: &Path, term: &str, subcommand: Option<&str>) -> io::Result<Self> {
        let mut script = Command::new("script");
        // util-linux takes a shell command. BSD script takes the executable and its arguments.
        #[cfg(target_os = "linux")]
        {
            let command = if let Some(arg) = subcommand {
                script.env("CMS_SUBCOMMAND", arg);
                r#"exec "$CMS_BIN" "$CMS_SUBCOMMAND""#
            } else {
                r#"exec "$CMS_BIN""#
            };
            script.env("SHELL", "/bin/sh").env("CMS_BIN", CMS);
            script.args(["-qec", command, "/dev/null"]);
        }
        #[cfg(not(target_os = "linux"))]
        script.args(["-q", "/dev/null", CMS]).args(subcommand);

        let (reader, input) = io::pipe()?;
        let (output, writer) = UnixStream::pair()?;
        output.set_read_timeout(Some(TIMEOUT))?;
        let child = script
            .current_dir(site)
            .env("TERM", term)
            .stdin(reader)
            .stdout(OwnedFd::from(writer))
            .spawn()?;
        Ok(Self {
            child,
            input,
            output,
        })
    }

    fn frame(&mut self) -> io::Result<String> {
        let deadline = Instant::now() + TIMEOUT;
        let mut frame = Vec::new();
        let mut chunk = [0; 4096];
        while !frame.ends_with(b"Action (key + Enter)> ") {
            let count = self.output.read(&mut chunk).map_err(|err| {
                io::Error::new(
                    err.kind(),
                    format!(
                        "reading dashboard prompt: {err}\n{}",
                        String::from_utf8_lossy(&frame)
                    ),
                )
            })?;
            frame.extend_from_slice(&chunk[..count]);
            assert!(
                count > 0 && Instant::now() < deadline,
                "dashboard did not reach its prompt:\n{}",
                String::from_utf8_lossy(&frame)
            );
        }
        String::from_utf8(frame).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
    }

    fn press(&mut self, key: char) -> io::Result<String> {
        writeln!(self.input, "{key}")?;
        self.frame()
    }

    fn quit(mut self) -> io::Result<()> {
        writeln!(self.input, "q")?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait()? {
                assert!(status.success(), "dashboard exited with {status}");
                return Ok(());
            }
            assert!(Instant::now() < deadline, "dashboard did not quit");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn shows(frame: &str, expected: &str) {
    assert!(
        frame.contains(expected),
        "missing {expected:?} in:\n{frame}"
    );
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
    dashboard.quit()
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
    dashboard.quit()
}
