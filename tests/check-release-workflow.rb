require "minitest/autorun"
require "open3"
require "yaml"

class ReleaseWorkflowTest < Minitest::Test
  WORKFLOW = YAML.load_file(File.expand_path("../.github/workflows/release.yml", __dir__))
  CREATOR = YAML.load_file(File.expand_path("../.github/workflows/create-release-tag.yml", __dir__))
  JOBS = WORKFLOW.fetch("jobs")

  def events(workflow)
    # YAML 1.1 readers interpret the unquoted GitHub Actions key "on" as true.
    workflow.fetch("on") { workflow.fetch(true) }
  end

  def test_release_accepts_new_tag_pushes_and_dispatches_on_version_tags
    triggers = events(WORKFLOW)
    assert_equal %w[push workflow_dispatch], triggers.keys.sort
    assert_equal({"tags" => ["v*"]}, triggers.fetch("push"))
    inputs = triggers.fetch("workflow_dispatch").fetch("inputs")
    assert_equal %w[creation_run tag_object], inputs.keys.sort
    assert inputs.values.all? { |input| input.fetch("required") && input.fetch("type") == "string" }
    assert_equal "github.ref_type == 'tag' && startsWith(github.ref_name, 'v') && " \
                 "((github.event_name == 'push' && github.event.created) || " \
                 "(github.event_name == 'workflow_dispatch' && inputs.tag_object != '' && inputs.creation_run != ''))",
                 JOBS.fetch("source").fetch("if")
  end

  def test_tag_button_only_runs_manually_on_main
    assert_equal ["workflow_dispatch"], events(CREATOR).keys
    assert_equal ["tag"], events(CREATOR).fetch("workflow_dispatch").fetch("inputs").keys
    assert_equal({}, CREATOR.fetch("permissions"))
    jobs = CREATOR.fetch("jobs")
    tag = jobs.fetch("tag")
    assert_equal "github.ref == 'refs/heads/main'", tag.fetch("if")
    assert_equal({"contents" => "write"}, tag.fetch("permissions"))
    assert_equal "${{ github.sha }}", tag.fetch("steps").first.fetch("with").fetch("ref")
    assert_equal "tag", jobs.fetch("dispatch").fetch("needs")
    assert_equal({"actions" => "write"}, jobs.fetch("dispatch").fetch("permissions"))
    refute jobs.values.any? { |job| job.key?("environment") }
  end

  def test_dispatch_targets_the_created_tag_and_passes_its_object_and_run
    step = CREATOR.fetch("jobs").fetch("dispatch").fetch("steps").fetch(0)
    assert_equal "${{ github.token }}", step.fetch("env").fetch("GH_TOKEN")
    assert_equal "${{ needs.tag.outputs.tag_object }}", step.fetch("env").fetch("TAG_OBJECT")
    assert_equal "${{ inputs.tag }}", step.fetch("env").fetch("RELEASE_TAG")

    env = {"GITHUB_REPOSITORY" => "example/cms", "GITHUB_RUN_ID" => "41", "RELEASE_TAG" => "v1.0.0", "TAG_OBJECT" => "a" * 40}
    # Execute the dispatch step with a stand-in for gh so the test can inspect the request offline.
    args, err, status = Open3.capture3(env, "bash", "-eu", "-c", "gh() { printf '%s\\n' \"$@\"; }\n" + step.fetch("run"))
    assert status.success?, err
    assert_equal ["api", "--method", "POST", "repos/example/cms/actions/workflows/release.yml/dispatches",
                  "-f", "ref=v1.0.0", "-f", "inputs[tag_object]=#{env.fetch("TAG_OBJECT")}",
                  "-f", "inputs[creation_run]=41"], args.lines.map(&:chomp)
  end

  def test_package_write_requires_the_tag_check_builds_and_release_environment
    assert_equal({"contents" => "read"}, WORKFLOW.fetch("permissions"))
    writers = JOBS.select { |_, job| job.dig("permissions", "packages") == "write" }
    assert_equal ["publish"], writers.keys
    assert_equal "source", JOBS.fetch("build").fetch("needs")
    publish = writers.fetch("publish")
    assert_equal ["build", "source"], publish.fetch("needs").sort
    assert_equal "release", publish.fetch("environment").fetch("name")
  end
end
