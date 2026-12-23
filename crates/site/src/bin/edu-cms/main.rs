use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::iter;
use std::path::Path;
use std::process::ExitCode;

use edu_site::{Command, Error, Options, Redraw, UsageError};

const HELP: &str = "\
Usage: edu-cms [tui]
       edu-cms check
       edu-cms build [--drafts] [--base-url <url>]
       edu-cms ci [--drafts] [--base-url <url>]
       edu-cms serve [--drafts] [--bind <ip:port>]
       edu-cms --help | --version

  tui    Open the interactive site dashboard (the default in a terminal)
  check  Check every page, including drafts
  build  Write the site to public/ (use --drafts for a preview)
  ci     Check every page, then build only if the check passes
  serve  Preview the site at http://127.0.0.1:1111/
";

enum Mode {
    Tui,
    Ci(Options),
    Site(Command),
}

impl Mode {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self, UsageError> {
        let Some(first) = args.next() else {
            return Ok(Self::Tui);
        };
        match first.to_str() {
            Some("tui") => match args.next() {
                None => Ok(Self::Tui),
                Some(extra) => Err(UsageError::UnexpectedArgument(
                    extra.to_string_lossy().into_owned(),
                )),
            },
            Some("ci") => edu_site::build_options(args).map(Self::Ci),
            _ => Command::parse(iter::once(first).chain(args)).map(Self::Site),
        }
    }
}

fn main() -> ExitCode {
    let mode = match Mode::parse(std::env::args_os().skip(1)) {
        Ok(mode) => mode,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "edu-cms: {error}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let root = Path::new(".");
    let mut out = io::stdout().lock();
    let result = match mode {
        Mode::Tui => {
            let input = io::stdin();
            if !input.is_terminal() || !out.is_terminal() {
                let _ = writeln!(
                    io::stderr().lock(),
                    "edu-cms: the TUI requires a terminal for input and output. Use 'edu-cms ci' in a pipeline."
                );
                return ExitCode::from(2);
            }
            let redraw = match std::env::var_os("TERM") {
                Some(term) if term != "dumb" => Redraw::Clear,
                Some(_) | None => Redraw::Append,
            };
            let result = std::env::current_dir().and_then(|cwd| {
                edu_site::run_dashboard(&cwd, &cwd, input.lock(), &mut out, redraw)
            });
            if let Err(error) = result {
                let _ = writeln!(io::stderr().lock(), "edu-cms: terminal I/O failed: {error}");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
        Mode::Ci(options) => edu_site::run(&Command::Check, root, &mut out)
            .and_then(|()| edu_site::run(&Command::Build(options), root, &mut out)),
        Mode::Site(Command::Help) => out.write_all(HELP.as_bytes()).map_err(Error::Write),
        Mode::Site(Command::Version) => {
            writeln!(out, "edu-cms {}", env!("CARGO_PKG_VERSION")).map_err(Error::Write)
        }
        Mode::Site(command @ (Command::Build(_) | Command::Check | Command::Serve { .. })) => {
            edu_site::run(&command, root, &mut out)
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = write!(
                io::stderr().lock(),
                "{}",
                edu_site::report_for("edu-cms", &error)
            );
            ExitCode::FAILURE
        }
    }
}
