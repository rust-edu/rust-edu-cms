use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: edu-demo <command>

The recorder of the README's demo GIFs. It has no commands yet.
";

fn main() -> ExitCode {
    let _ = io::stderr().lock().write_all(USAGE.as_bytes());
    ExitCode::from(2)
}
