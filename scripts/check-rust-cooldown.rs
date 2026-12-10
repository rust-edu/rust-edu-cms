//! Check changed Rust pins before CI installs the proposed toolchain. Git supplies the base
//! files, curl fetches registry metadata, and yq decodes YAML, JSON and RFC 3339 timestamps.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
enum Source {
    Rust,
    Docker,
}

#[derive(PartialEq, Eq)]
struct Pin<'a> {
    version: &'a str,
    identity: &'a str,
}

impl Source {
    fn path(self) -> &'static str {
        match self {
            Self::Rust => "rust-toolchain.toml",
            Self::Docker => "Dockerfile",
        }
    }

    fn ecosystem(self) -> &'static str {
        match self {
            Self::Rust => "rust-toolchain",
            Self::Docker => "docker",
        }
    }

    fn pin(self, line: &str) -> Option<Pin<'_>> {
        match self {
            Self::Rust => {
                let version = line.strip_prefix("channel = \"")?.strip_suffix('"')?;
                let mut parts = version.split('.');
                for _ in 0..3 {
                    let part = parts.next()?;
                    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                }
                parts.next().is_none().then_some(Pin {
                    version,
                    identity: version,
                })
            }
            Self::Docker => {
                let image = line
                    .strip_prefix("FROM rust:")?
                    .split(|c: char| c.is_ascii_whitespace())
                    .next()?;
                let (version, identity) = image.split_once('@')?;
                let hash = identity.strip_prefix("sha256:")?;
                let tag = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
                (hash.len() == 64
                    && hash
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    && !version.is_empty()
                    && version.bytes().all(tag))
                .then_some(Pin { version, identity })
            }
        }
    }

    fn registry_url(self, version: &str) -> String {
        match self {
            Self::Rust => {
                format!("https://api.github.com/repos/rust-lang/rust/releases/tags/{version}")
            }
            Self::Docker => format!(
                "https://hub.docker.com/v2/namespaces/library/repositories/rust/tags/{version}"
            ),
        }
    }

    fn fields(self) -> &'static str {
        match self {
            Self::Rust => ".tag_name, .published_at",
            Self::Docker => ".digest, .tag_last_pushed",
        }
    }
}

fn output(command: &mut Command, input: Option<&[u8]>) -> Result<String> {
    let program = command.get_program().to_string_lossy().into_owned();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    let write = if let (Some(bytes), Some(mut pipe)) = (input, child.stdin.take()) {
        pipe.write_all(bytes)
    } else {
        Ok(())
    };
    let result = child
        .wait_with_output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    write.map_err(|e| format!("writing to {program}: {e}"))?;
    String::from_utf8(result.stdout).map_err(|e| format!("{program}: {e}"))
}

fn cooldown_days(source: Source, policy: &str) -> Result<Option<NonZeroU32>> {
    let query = r#"((.updates | select(tag == "!!seq")) // error("expected an updates list"))
        | map(select(.directory == "/" and .package-ecosystem == strenv(ECOSYSTEM)))
        | .[0].cooldown.default-days | select(tag == "!!int")"#;
    let days = output(
        Command::new("yq")
            .args(["-p=yaml", "-o=json", query, "-"])
            .env("ECOSYSTEM", source.ecosystem()),
        Some(policy.as_bytes()),
    )?;
    Ok(days.trim().parse().ok())
}

fn fetch(source: Source, version: &str) -> Result<String> {
    let mut curl = Command::new("curl");
    curl.args([
        "--disable",
        "--fail",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--connect-timeout",
        "5",
        "--max-time",
        "20",
        "--user-agent",
        "rust-edu-cooldown",
    ]);
    // Feed the header through stdin so the token stays out of process arguments.
    let header = match source {
        Source::Rust => env::var("GITHUB_TOKEN")
            .ok()
            .filter(|s| !s.is_empty())
            .map(|token| format!("Authorization: Bearer {token}\n")),
        Source::Docker => None,
    };
    if header.is_some() {
        curl.args(["--header", "@-"]);
    }
    curl.arg(source.registry_url(version));
    output(&mut curl, header.as_deref().map(str::as_bytes))
}

// Whole days preserve the fractional second. Keep it separate so a digest can only pass
// after its full cooldown, even when the registry reports nanoseconds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Timestamp {
    seconds: i64,
    nanos: u32,
}

impl Timestamp {
    fn from_registry(date: &str) -> Result<Self> {
        let query = r#"strenv(PUBLISHED) | select(test("(Z|[+-][0-9]{2}:[0-9]{2})$"))
            | (to_unix, format_datetime(".000000000"))"#;
        let parts = output(
            Command::new("yq")
                .args(["-ner", query])
                .env("PUBLISHED", date),
            None,
        )?;
        let (seconds, fraction) = parts
            .trim_end()
            .split_once('\n')
            .ok_or("expected a zoned publication timestamp")?;
        let seconds = seconds.parse::<i64>().map_err(|e| e.to_string())?;
        let nanos = fraction
            .strip_prefix('.')
            .ok_or("expected fractional seconds")?
            .parse::<u32>()
            .map_err(|e| e.to_string())?;
        Ok(Self { seconds, nanos })
    }

    fn now() -> Result<Self> {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            seconds: i64::try_from(time.as_secs()).map_err(|e| e.to_string())?,
            nanos: time.subsec_nanos(),
        })
    }

    fn utc(self) -> Result<String> {
        let query = r#"env(EPOCH_SECONDS) | from_unix | tz("UTC") | format_datetime("2006-01-02T15:04:05")"#;
        let date = output(
            Command::new("yq")
                .args(["-ner", query])
                .env("EPOCH_SECONDS", self.seconds.to_string()),
            None,
        )?;
        let fraction = if self.nanos.is_multiple_of(1000) {
            format!("{:06}", self.nanos / 1000)
        } else {
            format!("{:09}", self.nanos)
        };
        Ok(format!("{}.{fraction}Z", date.trim_end()))
    }
}

fn verify(source: Source, pin: &Pin<'_>, days: u32, now: Timestamp, json: &str) -> Result<()> {
    let fields = output(
        Command::new("yq").args(["-p=json", "-o=yaml", "-r0", source.fields(), "-"]),
        Some(json.as_bytes()),
    )?;
    let mut values = fields.split_terminator('\0');
    if values.next() != Some(pin.identity) {
        return Err(match source {
            Source::Rust => format!("the Rust release tag differs from {}", pin.version),
            Source::Docker => format!(
                "Docker Hub reports a different digest for rust:{}. Verify the proposed digest {}",
                pin.version, pin.identity
            ),
        });
    }
    let date = values
        .next()
        .filter(|s| *s != "null")
        .ok_or("missing publication timestamp")?;
    if values.next().is_some() {
        return Err("expected one registry record".into());
    }
    let published = Timestamp::from_registry(date)
        .map_err(|e| format!("invalid publication timestamp for {}: {e}", pin.version))?;
    let seconds = published
        .seconds
        .checked_add(i64::from(days) * 86_400)
        .ok_or("cooldown date is out of range")?;
    let eligible = Timestamp {
        seconds,
        nanos: published.nanos,
    };
    if now < eligible {
        return Err(format!(
            "{} is within its {days}-day cooldown. Rerun on or after {}",
            pin.version,
            eligible.utc()?
        ));
    }
    Ok(())
}

fn check_change(
    source: Source,
    old: &str,
    new: &str,
    check_pin: impl FnOnce(Pin<'_>) -> Result<()>,
) -> Result<()> {
    if old == new {
        return Ok(());
    }
    let (line, pin) = new.lines().enumerate().find_map(|(i, s)| Some((i + 1, source.pin(s)?)))
        .ok_or("1:1: error: expected a pinned Rust version or a tagged Rust image with a SHA-256 digest")?;
    if old.lines().find_map(|s| source.pin(s)).as_ref() == Some(&pin) {
        return Ok(());
    }
    check_pin(pin).map_err(|e| format!("{line}:1: error: {e}"))
}

fn check(source: Source, base: &str, policy: &str, now: Timestamp) -> Result<()> {
    let path = source.path();
    let old = output(
        Command::new("git").args(["show", &format!("{base}:{path}")]),
        None,
    )
    .map_err(|e| format!("1:1: error: {e}"))?;
    let new = fs::read_to_string(path).map_err(|e| format!("1:1: error: {e}"))?;
    let days = cooldown_days(source, policy)
        .map_err(|e| format!("1:1: error: .github/dependabot.yml: {e}"))?;
    check_change(source, &old, &new, |pin| {
        let days = days.ok_or_else(|| {
            format!(
                "set cooldown.default-days for {} in .github/dependabot.yml",
                source.ecosystem()
            )
        })?;
        let json = fetch(source, pin.version)?;
        verify(source, &pin, days.get(), now, &json)?;
        writeln!(
            io::stdout().lock(),
            "{path}: {} has cleared its {days}-day cooldown",
            pin.version
        )
        .map_err(|e| e.to_string())
    })
}

fn run() -> Result<ExitCode> {
    let base = env::args_os()
        .nth(1)
        .and_then(|arg| arg.into_string().ok())
        .ok_or("use make guard-rust-cooldown to select the base commit")?;
    let policy = fs::read_to_string(".github/dependabot.yml")
        .map_err(|e| format!(".github/dependabot.yml:1:1: error: {e}"))?;
    let now = Timestamp::now()?;
    let mut status = ExitCode::SUCCESS;
    for source in [Source::Rust, Source::Docker] {
        if let Err(e) = check(source, &base, &policy, now) {
            eprintln!("{}:{e}", source.path());
            status = ExitCode::FAILURE;
        }
    }
    Ok(status)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|e| {
        eprintln!("{e}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
#[path = "../tests/check-rust-cooldown.rs"]
mod tests;
