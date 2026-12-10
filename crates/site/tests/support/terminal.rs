//! The built `edu-cms` dashboard in a pseudo-terminal, as a person runs it. The standard library
//! cannot open a pseudo-terminal without `unsafe`, which the workspace forbids, so `script(1)`
//! opens one: util-linux `script` on Linux, the system's own on macOS and FreeBSD. Either one
//! leaves the terminal in its usual line mode, so the terminal echoes each key and Enter, and
//! turns each `\n` of the dashboard into `\r\n`.

use std::io::{self, ErrorKind, PipeReader, PipeWriter, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// How long one step may take: from opening or a key to the next prompt, or to the exit.
const TIMEOUT: Duration = Duration::from_secs(5);
const CMS: &str = env!("CARGO_BIN_EXE_edu-cms");

/// The end of every frame: the dashboard then waits for a line.
pub(super) const PROMPT: &str = "Action (key + Enter)> ";

/// A standard stream of the dashboard that a test sends to `/dev/null` instead of the terminal.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stream {
    Input,
    Output,
}

pub(super) struct Dashboard {
    child: Child,
    input: PipeWriter,
    /// What the terminal shows, as a thread reads it; the channel closes when the terminal does.
    output: Receiver<io::Result<Vec<u8>>>,
}

impl Dashboard {
    /// Opens the dashboard of `site` in a terminal named `term`, as `edu-cms` or as
    /// `edu-cms SUBCOMMAND`.
    pub(super) fn open(site: &Path, term: &str, subcommand: Option<&str>) -> io::Result<Self> {
        Self::start(site, term, subcommand, None)
    }

    /// Runs `edu-cms tui` in `site` with `stream` sent to `/dev/null` instead of the terminal, and
    /// returns what the terminal showed and the exit status.
    pub(super) fn run_with_elsewhere(
        site: &Path,
        stream: Stream,
    ) -> io::Result<(String, ExitStatus)> {
        let mut dashboard = Self::start(site, "xterm", Some("tui"), Some(stream))?;
        let shown = dashboard.read_until(None)?;
        Ok((shown, dashboard.exit_status()?))
    }

    fn start(
        site: &Path,
        term: &str,
        subcommand: Option<&str>,
        elsewhere: Option<Stream>,
    ) -> io::Result<Self> {
        // A shell runs the dashboard. It reads the paths from the environment, so nothing needs
        // quoting, and `exec` leaves the dashboard as the only process in the terminal.
        let mut script = Command::new("script");
        let mut line = String::from(r#"exec "$CMS_BIN""#);
        if let Some(arg) = subcommand {
            script.env("CMS_SUBCOMMAND", arg);
            line.push_str(r#" "$CMS_SUBCOMMAND""#);
        }
        match elsewhere {
            None => {}
            Some(Stream::Input) => line.push_str(" </dev/null"),
            Some(Stream::Output) => line.push_str(" >/dev/null"),
        }
        if cfg!(target_os = "linux") {
            // util-linux runs the line with $SHELL. -e passes on the exit status of the
            // dashboard, as macOS and FreeBSD script do by themselves.
            script
                .env("SHELL", "/bin/sh")
                .args(["-qec", &line, "/dev/null"]);
        } else if cfg!(any(target_os = "macos", target_os = "freebsd")) {
            script.args(["-q", "/dev/null", "/bin/sh", "-c", &line]);
        } else {
            // OpenBSD and NetBSD script take other arguments, which these tests have not tried.
            return Err(io::Error::new(
                ErrorKind::Unsupported,
                "the dashboard tests call script(1) on Linux, macOS and FreeBSD only",
            ));
        }

        // The input stays open until the dashboard quits. When its input ends, script types an
        // end of file into the terminal, which makes the dashboard quit; macOS and FreeBSD
        // script can even type it ahead of keys that they have not passed on yet.
        let (stdin, input) = io::pipe()?;
        let (reader, stdout) = io::pipe()?;
        let child = script
            .current_dir(site)
            .env("TERM", term)
            .env("CMS_BIN", CMS)
            .stdin(stdin)
            .stdout(stdout)
            .spawn()
            .map_err(|err| {
                io::Error::new(
                    err.kind(),
                    format!("starting script(1), which opens the dashboard's terminal: {err}"),
                )
            })?;
        // `script` now holds the only writer of its output, so the reader ends when it exits.
        drop(script);
        let (sender, output) = mpsc::channel();
        thread::spawn(move || forward(reader, &sender));
        Ok(Self {
            child,
            input,
            output,
        })
    }

    /// Reads what the terminal shows up to the next prompt.
    pub(super) fn frame(&mut self) -> io::Result<String> {
        self.read_until(Some(PROMPT))
    }

    /// Types `key` and Enter, and reads the frame that follows, from the echo of the key on.
    pub(super) fn press(&mut self, key: char) -> io::Result<String> {
        writeln!(self.input, "{key}")?;
        self.frame()
    }

    /// Types `q` and Enter, and waits for the dashboard to exit.
    pub(super) fn quit(mut self) -> io::Result<ExitStatus> {
        writeln!(self.input, "q")?;
        self.read_until(None)?;
        self.exit_status()
    }

    /// Reads what the terminal shows until it ends with `end`, or with no `end` until the
    /// terminal closes, which it does when the dashboard exits.
    fn read_until(&mut self, end: Option<&str>) -> io::Result<String> {
        let awaited = end.map_or_else(|| "its end".to_owned(), |end| format!("{end:?}"));
        let deadline = Instant::now() + TIMEOUT;
        let mut shown = Vec::new();
        while !end.is_some_and(|end| shown.ends_with(end.as_bytes())) {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.output.recv_timeout(left) {
                Ok(chunk) => shown.extend_from_slice(&chunk?),
                Err(error) => {
                    assert!(
                        matches!(error, RecvTimeoutError::Disconnected),
                        "the terminal did not show {awaited} within {TIMEOUT:?}; it showed:\n{}",
                        String::from_utf8_lossy(&shown)
                    );
                    assert!(
                        end.is_none(),
                        "the terminal closed before it showed {awaited}; it showed:\n{}",
                        String::from_utf8_lossy(&shown)
                    );
                    break;
                }
            }
        }
        String::from_utf8(shown).map_err(|err| io::Error::new(ErrorKind::InvalidData, err))
    }

    /// Waits for `script` to exit with the status of the dashboard, after its terminal closed.
    fn exit_status(&mut self) -> io::Result<ExitStatus> {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            assert!(
                Instant::now() < deadline,
                "the dashboard did not exit within {TIMEOUT:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Dashboard {
    /// Ends `script` if a test stops early. Its terminal then closes, which ends the dashboard
    /// and the thread that reads the terminal.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Sends what `script` writes to the test, until `script` exits, a read fails or the test stops
/// listening.
fn forward(mut reader: PipeReader, sender: &Sender<io::Result<Vec<u8>>>) {
    let mut chunk = [0; 4096];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => return,
            Ok(count) => {
                if sender.send(Ok(chunk[..count].to_vec())).is_err() {
                    return;
                }
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) => {
                let _ = sender.send(Err(err));
                return;
            }
        }
    }
}
