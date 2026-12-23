//! Exercises the dashboard on a copy of rust-edu.org, supplied by `make check-website`.
#![cfg(unix)]

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

#[path = "support/fixture.rs"]
mod fixture;
#[path = "support/terminal.rs"]
mod terminal;

use terminal::{Dashboard, PROMPT};

struct Website {
    root: PathBuf,
}

impl Website {
    fn copy() -> io::Result<Self> {
        let Some(source) = env::var_os("EDU_WEBSITE").map(PathBuf::from) else {
            return Err(io::Error::other(
                "EDU_WEBSITE is unset. Run make check-website.",
            ));
        };
        if !source.join("site.yaml").is_file() {
            return Err(io::Error::other(format!(
                "EDU_WEBSITE={} has no site.yaml. Run make check-website.",
                source.display()
            )));
        }

        let root =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("website-{}", process::id()));
        // An interrupted run leaves its folder behind, and process IDs come round again.
        if root.try_exists()? {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir(&root)?;
        let site = Self { root };
        for name in ["content", "layouts", "static", "site.yaml", "urls.yaml"] {
            let input = source.join(name);
            if input.try_exists()? {
                fixture::copy(&input, &site.root.join(name))?;
            }
        }
        Ok(site)
    }

    fn check_report(&self) -> io::Result<String> {
        let check = Command::new(env!("CARGO_BIN_EXE_edu-cms"))
            .arg("check")
            .current_dir(&self.root)
            .output()?;
        assert!(check.status.success(), "{check:?}");
        let stdout = String::from_utf8(check.stdout).map_err(io::Error::other)?;
        assert!(!stdout.is_empty());
        Ok(stdout)
    }
}

impl Drop for Website {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn check_and_build_the_website_without_and_with_drafts() -> io::Result<()> {
    let site = Website::copy()?;
    let report = site.check_report()?;
    let mut dashboard = Dashboard::open(&site.root, "xterm", None)?;
    let opening = dashboard.frame()?;
    assert!(opening.contains("Build drafts: excluded"), "{opening}");

    let checked = dashboard.press('c')?;
    let mut lines = checked.lines();
    assert!(lines.any(|line| line == "Check passed"), "{checked}");
    for expected in report.lines() {
        assert_eq!(
            lines.next().and_then(|line| line.strip_prefix("  ")),
            Some(expected),
            "{checked}"
        );
    }
    assert_eq!(lines.collect::<Vec<_>>(), [PROMPT], "{checked}");

    let index = site.root.join("public/index.html");
    assert!(!index.try_exists()?);
    let built = dashboard.press('b')?;
    assert!(built.contains("Build passed"), "{built}");
    assert!(index.is_file());

    let drafts = dashboard.press('d')?;
    assert!(drafts.contains("Build drafts: included"), "{drafts}");
    // The dashboard keeps the previous report on screen. Require a fresh build, too.
    fs::remove_file(&index)?;
    let rebuilt = dashboard.press('b')?;
    assert!(rebuilt.contains("Build passed"), "{rebuilt}");
    assert!(index.is_file());

    let status = dashboard.quit()?;
    assert!(status.success(), "the dashboard exited with {status}");
    Ok(())
}
