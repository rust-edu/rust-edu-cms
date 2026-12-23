use std::path::Path;
use std::process::Command;

const RELEASE: &str = ".github/workflows/release.yml";
const CREATOR: &str = ".github/workflows/create-release-tag.yml";

fn yaml(workflow: &str, query: &str) -> String {
    let output = Command::new("yq")
        .args(["-r0", query, workflow])
        .output()
        .expect("run Mike Farah's yq v4");
    assert!(
        output.status.success(),
        "{workflow} ({query}): {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Drop yq's record delimiter while preserving any newline in the workflow value.
    let mut value = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        value.pop(),
        Some('\0'),
        "missing result for {workflow} ({query})"
    );
    value
}

fn check(workflow: &str, fields: &[(&str, &str)]) {
    for &(query, expected) in fields {
        assert_eq!(yaml(workflow, query), expected, "{workflow} ({query})");
    }
}

#[test]
fn release_accepts_new_tag_pushes_and_dispatches_on_version_tags() {
    check(
        RELEASE,
        &[
            (
                ".on | keys | sort | @json",
                r#"["push","workflow_dispatch"]"#,
            ),
            (".on.push | @json", r#"{"tags":["v*"]}"#),
            (
                ".on.workflow_dispatch.inputs | with_entries(.value |= [.required, .type]) | sort_keys(.) | @json",
                r#"{"creation_run":[true,"string"],"tag_object":[true,"string"]}"#,
            ),
            (
                ".jobs.source.if",
                concat!(
                    "github.ref_type == 'tag' && startsWith(github.ref_name, 'v') && ",
                    "((github.event_name == 'push' && github.event.created) || ",
                    "(github.event_name == 'workflow_dispatch' && inputs.tag_object != '' && inputs.creation_run != ''))"
                ),
            ),
        ],
    );
}

#[test]
fn tag_button_only_runs_manually_on_main() {
    check(
        CREATOR,
        &[
            (".on | keys | @json", r#"["workflow_dispatch"]"#),
            (".on.workflow_dispatch.inputs | keys | @json", r#"["tag"]"#),
            (".permissions | @json", "{}"),
            (".jobs.tag.if", "github.ref == 'refs/heads/main'"),
            (".jobs.tag.permissions | @json", r#"{"contents":"write"}"#),
            (".jobs.tag.steps[0].with.ref", "${{ github.sha }}"),
            (".jobs.dispatch.needs", "tag"),
            (
                ".jobs.dispatch.permissions | @json",
                r#"{"actions":"write"}"#,
            ),
            ("[.jobs[] | has(\"environment\")] | any", "false"),
        ],
    );
}

#[test]
fn dispatch_targets_the_created_tag_and_passes_its_object_and_run() {
    check(
        CREATOR,
        &[
            (
                ".jobs.dispatch.steps[0].env.GH_TOKEN",
                "${{ github.token }}",
            ),
            (
                ".jobs.dispatch.steps[0].env.TAG_OBJECT",
                "${{ needs.tag.outputs.tag_object }}",
            ),
            (
                ".jobs.dispatch.steps[0].env.RELEASE_TAG",
                "${{ inputs.tag }}",
            ),
        ],
    );

    // Run the actual workflow step offline. The shell function records each argument to gh.
    let step = yaml(CREATOR, ".jobs.dispatch.steps[0].run");
    let tag_object = "a".repeat(40);
    let script = format!("gh() {{ printf '%s\\0' \"$@\"; }}\n{step}");
    let output = Command::new("/bin/bash")
        .args(["-eu", "-c", &script])
        .env_clear()
        .env("PATH", "")
        .env("GITHUB_REPOSITORY", "example/cms")
        .env("GITHUB_RUN_ID", "41")
        .env("RELEASE_TAG", "v1.0.0")
        .env("TAG_OBJECT", &tag_object)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout.split_terminator('\0').collect::<Vec<_>>(),
        [
            "api",
            "--method",
            "POST",
            "repos/example/cms/actions/workflows/release.yml/dispatches",
            "-f",
            "ref=v1.0.0",
            "-f",
            &format!("inputs[tag_object]={tag_object}"),
            "-f",
            "inputs[creation_run]=41"
        ]
    );
}

#[test]
fn package_write_requires_the_tag_check_builds_and_release_environment() {
    check(
        RELEASE,
        &[
            (".permissions | @json", r#"{"contents":"read"}"#),
            (r#"[.jobs[].permissions == "write-all"] | any"#, "false"),
            (
                r#".jobs | to_entries | map(select(.value.permissions.packages == "write") | .key) | @json"#,
                r#"["publish"]"#,
            ),
            (".jobs.build.needs", "source"),
            (
                ".jobs.publish.needs | sort | @json",
                r#"["build","source"]"#,
            ),
            (".jobs.publish.environment.name", "release"),
        ],
    );
}

/// The archives are signed before anyone can download them, and the image by the digest that was
/// pushed. Only the job that publishes can sign.
#[test]
fn publish_signs_the_provenance_of_the_archives_and_the_image() {
    check(
        RELEASE,
        &[
            (
                r#".jobs | to_entries | map(select(.value.permissions."id-token" == "write") | .key) | @json"#,
                r#"["publish"]"#,
            ),
            (
                r#"[.jobs.publish.steps[] | select(.id == "publish" or (.uses // "" | test("^actions/attest@"))) | .id // .with] | @json"#,
                concat!(
                    r#"[{"subject-path":"${{ runner.temp }}/dist/edu-cms-*.tar.gz"},"publish","#,
                    r#"{"subject-name":"${{ needs.source.outputs.image }}","#,
                    r#""subject-digest":"${{ steps.publish.outputs.digest }}"}]"#
                ),
            ),
        ],
    );
}

fn workflow_name(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("yml" | "yaml")
    )
}

#[test]
fn only_yaml_files_are_workflows() {
    for name in ["ci.yml", "release.yaml"] {
        assert!(workflow_name(Path::new(name)));
    }
    for name in [".DS_Store", "notes.md", "ci.yml.bak"] {
        assert!(!workflow_name(Path::new(name)));
    }
}

/// Each workflow pins its actions by commit, starts with a read-only token or none, keeps that token
/// out of the checkout, and hands expressions to its scripts through the environment.
#[test]
fn workflows_pin_actions_and_keep_tokens_and_expressions_out_of_scripts() {
    let mut workflows = 0;
    for entry in std::fs::read_dir(".github/workflows").unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if !workflow_name(&path) || !entry.file_type().unwrap().is_file() {
            continue;
        }
        let workflow = path.to_str().unwrap();
        workflows += 1;
        let permissions = yaml(workflow, ".permissions | @json");
        assert!(
            ["{}", r#"{"contents":"read"}"#].contains(&permissions.as_str()),
            "{workflow}: {permissions}"
        );
        // Only the job that pushes the new tag leaves its token in the checkout.
        let persisted = if workflow == CREATOR {
            r#"["tag"]"#
        } else {
            "[]"
        };
        let writers = match workflow {
            RELEASE => r#"["publish"]"#,
            CREATOR => r#"["tag","dispatch"]"#,
            _ => "[]",
        };
        check(
            workflow,
            &[
                (
                    r#"[.. | select(tag == "!!map" and has("uses")) | .uses | select(test("^[^@]+@[0-9a-f]{40}$") | not)] | @json"#,
                    "[]",
                ),
                (
                    r#"[.jobs[].steps[] | select(.run // "" | contains("${{")) | .run] | @json"#,
                    "[]",
                ),
                (
                    r#"[.jobs | to_entries | .[] | select([.value.steps[] | select(.uses // "" | test("^actions/checkout@")) | select(.with."persist-credentials" != false)] | length > 0) | .key] | @json"#,
                    persisted,
                ),
                (
                    r#"[.jobs | to_entries | .[] | select(.value.permissions // {} | [.. | select(. == "write" or . == "write-all")] | length > 0) | .key] | @json"#,
                    writers,
                ),
            ],
        );
    }
    assert!(workflows >= 3, "expected the three workflows");
}
