require "expect"
require "fileutils"
require "minitest/autorun"
require "pty"
require "timeout"
require "tmpdir"

class CmsTerminalTest < Minitest::Test
  CLI = File.expand_path(ARGV.shift)
  SITES = File.join(__dir__, "sites")

  def dashboard(site, *args, term: "dumb")
    PTY.spawn({"TERM" => term}, CLI, *args, chdir: site) do |reader, writer, pid|
      status = nil
      begin
        Timeout.timeout(15) do
          writer.sync = true
          yield reader, writer
          writer.puts "q"
          _, status = Process.wait2(pid)
        end
      ensure
        if status.nil?
          Process.kill("KILL", pid)
          Process.wait(pid)
        end
      end
      assert status.success?
    end
  end

  def frame(reader)
    result = reader.expect(/Action \(key \+ Enter\)> /, 5)
    refute_nil result, "the terminal did not display its action prompt"
    result.first
  end

  def test_check_build_and_draft_toggle_from_a_real_terminal
    Dir.mktmpdir do |site|
      FileUtils.cp_r(File.join(SITES, "valid", "."), site)
      draft = File.join(site, "public/news/draft/index.html")
      dashboard(site, term: "xterm") do |reader, writer|
        opening = frame(reader)
        assert_includes opening, "\e[2J\e[H"
        assert_includes opening, "Build drafts: excluded"
        writer.puts "c"
        assert_includes frame(reader), "checked 8 pages with 4 layouts"
        writer.puts "b"
        assert_includes frame(reader), "Build passed"
        refute File.exist?(draft)
        writer.puts "d"
        assert_includes frame(reader), "Build drafts: included"
        writer.puts "b"
        assert_includes frame(reader), "wrote 8 pages and 11 files"
        assert File.file?(draft)
      end
    end
  end

  def test_inspect_all_pages_of_diagnostics
    dashboard(File.join(SITES, "unrenderable"), "tui") do |reader, writer|
      refute_includes frame(reader), "\e"
      writer.puts "c"
      first = frame(reader)
      assert_includes first, "Check failed"
      assert_includes first, "Page 1 of 3"
      writer.puts "n"
      assert_includes frame(reader), "Page 2 of 3"
      writer.puts "n"
      last = frame(reader)
      assert_includes last, "Page 3 of 3"
      assert_includes last, "edu-cms: 22 errors in the site"
      writer.puts "p"
      assert_includes frame(reader), "Page 2 of 3"
    end
  end
end
