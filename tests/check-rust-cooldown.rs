use super::*;

const ELIGIBLE: Timestamp = Timestamp {
    seconds: 1_796_694_297,
    nanos: 709_379_000,
};
const BEFORE: Timestamp = Timestamp {
    nanos: ELIGIBLE.nanos - 1,
    ..ELIGIBLE
};
const VERSION: &str = "1.100.1";
const TAG: &str = "1.100.1-slim-trixie";
const DIGEST: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PUSHED: &str = "2026-12-01T01:44:57.709379Z";

#[test]
fn rust_waits_seven_full_days_from_the_matching_release() {
    let pin = Pin {
        version: VERSION,
        identity: VERSION,
    };
    let json = r#"{"tag_name":"1.100.1","published_at":"2026-12-01T02:44:57.709379+01:00"}"#;
    let err = verify(Source::Rust, &pin, 7, BEFORE, json).unwrap_err();
    assert!(
        err.contains("Rerun on or after 2026-12-08T01:44:57.709379Z"),
        "{err}"
    );
    verify(Source::Rust, &pin, 7, ELIGIBLE, json).unwrap();
    let err = verify(
        Source::Rust,
        &pin,
        7,
        ELIGIBLE,
        &json.replace(VERSION, "1.99.0"),
    )
    .unwrap_err();
    assert!(err.contains("Rust release tag differs"), "{err}");
    assert_eq!(
        Source::Rust.registry_url(VERSION),
        "https://api.github.com/repos/rust-lang/rust/releases/tags/1.100.1"
    );
}

#[test]
fn digest_only_updates_use_tag_last_pushed_with_subsecond_precision() {
    let pin = Pin {
        version: TAG,
        identity: DIGEST,
    };
    let json = format!(
        r#"{{"digest":"{DIGEST}","tag_last_pushed":"{PUSHED}","last_updated":"2000-01-01T00:00:00Z"}}"#
    );
    let err = verify(Source::Docker, &pin, 7, BEFORE, &json).unwrap_err();
    assert!(err.contains("7-day cooldown"), "{err}");
    verify(Source::Docker, &pin, 7, ELIGIBLE, &json).unwrap();
    let nanos = json.replace("709379Z", "709379001Z");
    let err = verify(Source::Docker, &pin, 7, ELIGIBLE, &nanos).unwrap_err();
    assert!(err.contains("2026-12-08T01:44:57.709379001Z"), "{err}");
    let err = verify(
        Source::Docker,
        &pin,
        7,
        ELIGIBLE,
        &json.replace(DIGEST, "sha256:bad"),
    )
    .unwrap_err();
    assert!(err.contains("different digest"), "{err}");
    assert_eq!(
        Source::Docker.registry_url(TAG),
        "https://hub.docker.com/v2/namespaces/library/repositories/rust/tags/1.100.1-slim-trixie"
    );
}

#[test]
fn missing_malformed_or_unzoned_dates_block_an_update() {
    let pin = Pin {
        version: TAG,
        identity: DIGEST,
    };
    for date in [
        "null",
        r#""invalidZ""#,
        r#""2026-12-01""#,
        r#""2026-12-01T01:44:57""#,
    ] {
        let json = format!(r#"{{"digest":"{DIGEST}","tag_last_pushed":{date}}}"#);
        let err = verify(Source::Docker, &pin, 7, ELIGIBLE, &json).unwrap_err();
        assert!(err.contains("publication timestamp"), "{err}");
    }
    let err = verify(Source::Docker, &pin, 7, ELIGIBLE, "broken json").unwrap_err();
    assert!(err.contains("yq:"), "{err}");
}

#[test]
fn unchanged_pins_skip_the_registry_and_errors_name_the_changed_line() {
    let channel = "channel = \"1.100.1\"";
    let image = format!("FROM rust:{TAG}@{DIGEST} AS toolchain");
    for (source, text) in [(Source::Rust, channel), (Source::Docker, image.as_str())] {
        check_change(source, text, text, |_| panic!("unexpected registry call")).unwrap();
        check_change(source, text, &format!("# moved\n{text}"), |_| {
            panic!("unexpected registry call")
        })
        .unwrap();
    }
    let old = image.replace(DIGEST, &format!("sha256:{}", "b".repeat(64)));
    let err = check_change(Source::Docker, &old, &format!("# pin\n{image}"), |pin| {
        assert_eq!(pin.identity, DIGEST);
        Err("registry unavailable".into())
    })
    .unwrap_err();
    assert_eq!(err, "2:1: error: registry unavailable");
    for changed in ["FROM rust:latest", "FROM rust: @sha256:abcd"] {
        let err = check_change(Source::Docker, &image, changed, |_| {
            panic!("unexpected registry call")
        })
        .unwrap_err();
        assert!(err.contains("expected a pinned Rust version"), "{err}");
    }
}

#[test]
fn dependabot_days_come_from_the_root_entry_for_each_ecosystem() {
    let policy = r#"updates:
  - {package-ecosystem: docker, directory: /other, cooldown: {default-days: 1}}
  - {package-ecosystem: rust-toolchain, directory: /, cooldown: {default-days: 8}}
  - {package-ecosystem: docker, directory: /, cooldown: {default-days: 7}}
"#;
    assert_eq!(
        cooldown_days(Source::Rust, policy).unwrap().unwrap().get(),
        8
    );
    assert_eq!(
        cooldown_days(Source::Docker, policy)
            .unwrap()
            .unwrap()
            .get(),
        7
    );
    for invalid in ["0", "-1", "true", r#""7""#] {
        assert_eq!(
            cooldown_days(
                Source::Docker,
                &policy.replace("days: 7", &format!("days: {invalid}"))
            )
            .unwrap(),
            None
        );
    }
    assert_eq!(cooldown_days(Source::Rust, "updates: []").unwrap(), None);
    assert!(
        cooldown_days(Source::Rust, "version: 2")
            .unwrap_err()
            .contains("expected an updates list")
    );
}
