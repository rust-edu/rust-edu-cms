//! Runs the `edu` binary as a user or CI would, for its exit statuses and output streams.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Output, Stdio};

#[path = "support/fixture.rs"]
mod fixture;
use fixture::copy;

fn edu(args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_edu")).args(args).output()
}

/// Runs `edu check` in `crates/site/tests/sites/<site>`.
fn edu_check(site: &str) -> io::Result<Output> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/sites")
        .join(site);
    Command::new(env!("CARGO_BIN_EXE_edu"))
        .arg("check")
        .current_dir(dir)
        .output()
}

#[test]
fn help_prints_the_usage_on_stdout_and_succeeds() {
    let output = edu(&["help"]).unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("Usage: edu <command>\n"), "{stdout}");
    assert!(output.stderr.is_empty());
}

#[test]
fn a_usage_error_goes_to_stderr_with_the_usage_and_exits_with_2() {
    let output = edu(&["biuld"]).unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("edu: unknown command `biuld`\n\nUsage: edu <command>\n"),
        "{stderr}"
    );
}

#[test]
fn check_lists_each_bad_header_or_text_on_stderr_and_exits_with_1() {
    let output = edu_check("broken").unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let expected = concat!(
        "content/a/no-header.md:1:1: error: expected a line `---` that opens the header\n",
        "content/b.md:2:8: error: a value with `: ` in it or `:` at its end needs quotes\n",
        "content/d.md:5:11: error: HTML is not supported; write `\\<` for a `<`, or put code in \
         backticks\n",
        "site.yaml:1:8: error: a value with `: ` in it or `:` at its end needs quotes\n",
        "layouts/layout.html:1:11: error: unknown filter `upper`; the only filter is `safe`\n",
        "edu: 5 errors in the site\n",
    );
    assert_eq!(String::from_utf8(output.stderr).unwrap(), expected);
}

fn cms(site: &Path, args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_edu-cms"))
        .args(args)
        .current_dir(site)
        .stdin(Stdio::null())
        .output()
}

#[test]
fn cms_help_version_and_usage_work_without_a_terminal() -> io::Result<()> {
    let site = Path::new(env!("CARGO_MANIFEST_DIR"));
    let help = cms(site, &["--help"])?;
    assert!(help.status.success());
    assert!(help.stderr.is_empty());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("edu-cms ci")
    );

    let version = cms(site, &["--version"])?;
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap(),
        format!("edu-cms {}\n", env!("CARGO_PKG_VERSION"))
    );
    for args in [&[][..], &["tui"][..]] {
        let output = cms(site, args)?;
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("requires a terminal"), "{stderr}");
        assert!(
            stderr.contains("Use 'edu-cms ci' in a pipeline."),
            "{stderr}"
        );
    }
    for args in [&["tui", "extra"][..], &["ci", "--base-url"][..]] {
        let output = cms(site, args)?;
        assert_eq!(output.status.code(), Some(2));
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("Usage: edu-cms")
        );
    }
    Ok(())
}

#[test]
fn cms_ci_checks_all_pages_then_builds_with_the_requested_options() -> io::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sites/valid");
    let site = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cms-ci");
    let _ = fs::remove_dir_all(&site);
    copy(&source, &site)?;
    let check = cms(&site, &["check"])?;
    assert!(check.status.success());
    assert_eq!(
        String::from_utf8(check.stdout).unwrap(),
        "checked 8 pages with 4 layouts\n"
    );
    assert!(!site.join("public").exists());
    let live = cms(&site, &["ci"])?;
    assert!(live.status.success());
    assert!(live.stderr.is_empty());
    assert_eq!(
        String::from_utf8(live.stdout).unwrap(),
        "checked 8 pages with 4 layouts\nwrote 5 pages and 10 files to public/\n"
    );
    assert!(site.join("public/news/post/index.html").is_file());
    assert!(!site.join("public/news/draft/index.html").exists());
    let preview = cms(
        &site,
        &[
            "ci",
            "--drafts",
            "--base-url",
            "https://example.org/preview",
        ],
    )?;
    assert!(preview.status.success());
    assert!(site.join("public/news/draft/index.html").is_file());
    assert!(
        fs::read_to_string(site.join("public/robots.txt"))
            .unwrap()
            .contains("https://example.org/preview/sitemap.xml")
    );
    let build = cms(&site, &["build"])?;
    assert!(build.status.success());
    assert!(!site.join("public/news/draft/index.html").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_fork_feed_check_works_without_static_or_urls() -> io::Result<()> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = manifest_dir.join("tests/sites/valid");
    let site = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cms-feed");
    let _ = fs::remove_dir_all(&site);
    for input in ["content", "layouts"] {
        copy(&source.join(input), &site.join(input))?;
    }
    let settings = fs::read_to_string(source.join("site.yaml"))?;
    fs::write(
        site.join("site.yaml"),
        settings.replace("https://example.org", "https://rust-edu.org"),
    )?;
    let output = Command::new("sh")
        .arg(manifest_dir.join("../../tests/check-feed-ids.sh"))
        .arg(env!("CARGO_BIN_EXE_edu-cms"))
        .current_dir(&site)
        .output()?;
    assert!(output.status.success(), "{output:?}");
    assert!(!site.join("public").exists());
    fs::remove_dir_all(site)
}

#[test]
fn a_broken_draft_fails_ci_before_any_output_is_written() -> io::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sites/valid");
    let site = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cms-ci-invalid");
    let _ = fs::remove_dir_all(&site);
    copy(&source, &site)?;
    let draft = site.join("content/news/draft.md");
    let mut contents = fs::read_to_string(&draft)?;
    contents.push_str("\n<bad>\n");
    fs::write(draft, contents)?;
    let output = cms(&site, &["ci"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("content/news/draft.md:"), "{errors}");
    assert!(errors.contains("edu-cms: 1 error in the site"), "{errors}");
    assert!(!site.join("public").exists());
    Ok(())
}

/// A header value and the name of a file can hold what a terminal or a CI log acts on, such as an
/// escape sequence or a line that starts with `::error`.
#[cfg(unix)]
#[test]
fn a_diagnostic_shows_control_characters_as_escapes_on_one_line() -> io::Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sites/valid");
    let site = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cms-control");
    let _ = fs::remove_dir_all(&site);
    copy(&source, &site)?;
    fs::write(
        site.join("content/news/value.md"),
        "---\ntitle: A\ndate: 2027-03-01\ntemplate: \"x\\n::error::from a value\"\n---\n",
    )?;
    fs::write(site.join("static/\u{1b}]0;name\u{7}\n::error::a.zip"), "")?;
    let output = cms(&site, &["check"])?;
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    for shown in [
        "x\\n::error::from a value",
        "static/\\u{1b}]0;name\\u{7}\\n::error::a.zip:1:1: ",
    ] {
        assert!(errors.contains(shown), "missing {shown:?} in {errors:?}");
    }
    let acts = |line: &str| line.starts_with("::") || line.chars().any(char::is_control);
    assert!(!errors.lines().any(acts), "{errors:?}");

    // An error that stops the command at once names the file on the last line.
    std::os::unix::fs::symlink("style.css", site.join("static/\u{1b}c\n::error::link.css"))?;
    let output = cms(&site, &["check"])?;
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("\\u{1b}c\\n::error::link.css"),
        "{errors:?}"
    );
    assert!(!errors.lines().any(acts), "{errors:?}");
    Ok(())
}

#[test]
fn build_writes_the_site_into_public_and_says_how_much() {
    let sites = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sites");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("valid");
    let _ = fs::remove_dir_all(&dir);
    copy(&sites.join("valid"), &dir).unwrap();
    let build = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_edu"))
            .arg("build")
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };

    assert_eq!(build(&[]), "wrote 5 pages and 10 files to public/\n");
    assert!(dir.join("public/news/post/index.html").is_file());
    let preview = build(&["--drafts", "--base-url", "https://example.github.io/edu"]);
    assert_eq!(preview, "wrote 8 pages and 11 files to public/\n");
    let robots = fs::read_to_string(dir.join("public/robots.txt")).unwrap();
    assert!(robots.ends_with(" https://example.github.io/edu/sitemap.xml\n"));
}

#[test]
fn check_names_what_it_cannot_read_and_why() {
    // `tests/sites` holds sites, but no `content/` of its own.
    let output = edu_check(".").unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("edu: cannot read content: "), "{stderr}");
}

#[test]
fn serve_says_where_it_listens_and_serves_the_site_there() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sites/valid");
    let mut server = Command::new(env!("CARGO_BIN_EXE_edu"))
        .args(["serve", "--bind", "127.0.0.1:0"])
        .current_dir(&site)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(server.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let address = line
        .strip_prefix("serving http://")
        .and_then(|rest| rest.strip_suffix("/ until Ctrl-C\n"))
        .unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .write_all(b"GET /news/post/ HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let rejected = [
        ("", "400 Bad Request"),
        ("Host: localhost:port\r\n", "400 Bad Request"),
        ("Host: localhost\r\nHost: 127.0.0.1\r\n", "400 Bad Request"),
        ("Host: mybox.local\r\n", "421 Misdirected Request"),
    ]
    .map(|(headers, status)| {
        let mut client = TcpStream::connect(address).unwrap();
        write!(client, "HEAD / HTTP/1.1\r\n{headers}\r\n").unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        (status, reply)
    });
    server.kill().unwrap();
    server.wait().unwrap();
    for (status, reply) in rejected {
        assert!(
            reply.starts_with(&format!("HTTP/1.1 {status}\r\n")),
            "{reply}"
        );
        assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, "", "{reply}");
    }

    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
    assert!(response.contains("<h1>Rust Week: 2027</h1>"), "{response}");
    assert!(!site.join("public").exists());
}
