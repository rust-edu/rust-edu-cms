//! Runs the `edu-demo` binary.

use std::io;
use std::process::Command;

#[test]
fn without_a_command_it_knows_it_prints_its_usage_on_stderr_and_exits_with_2() -> io::Result<()> {
    for args in [&[][..], &["record", "demo.tape"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_edu-demo"))
            .args(args)
            .output()?;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.starts_with("Usage: edu-demo <command>\n"),
            "{stderr}"
        );
    }
    Ok(())
}
