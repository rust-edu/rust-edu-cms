require "minitest/autorun"
require "yaml"

class ReleaseWorkflowTest < Minitest::Test
  WORKFLOW = YAML.load_file(File.expand_path("../.github/workflows/release.yml", __dir__))
  JOBS = WORKFLOW.fetch("jobs")

  def test_only_a_new_version_tag_starts_the_release
    # YAML 1.1 readers interpret the unquoted GitHub Actions key "on" as true.
    events = WORKFLOW.fetch("on") { WORKFLOW.fetch(true) }
    assert_equal({"push" => {"tags" => ["v*"]}}, events)
    assert_equal "github.event.created", JOBS.fetch("source").fetch("if")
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
