#!/usr/bin/env sh
# Record Seeing Is Believing M15 behavior using an isolated, temporary GEM_HOME.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
output="$root/fixtures/sib-m15.json"
gem_home=$(mktemp -d)
cleanup() {
  # The recorder owns this fresh temporary directory.
  rm -rf "$gem_home"
}
trap cleanup EXIT HUP INT TERM

export GEM_HOME="$gem_home"
export GEM_PATH="$gem_home"
# Ruby 4 no longer ships racc or logger, though this gem's dependencies require
# both at runtime. They remain in the same isolated GEM_HOME.
gem install racc --no-document
gem install logger --no-document
gem install seeing_is_believing --no-document

ruby - "$output" <<'RUBY_SCRIPT'
require "json"
require "open3"

gem_home = ENV.fetch("GEM_HOME")
bin = File.join(gem_home, "bin", "seeing_is_believing")

# The temporary GEM_HOME is deliberately ephemeral. Preserve every other byte of
# the command's output while replacing its non-portable filename prefix.
def normalize(text, gem_home)
  text.gsub(gem_home, "<GEM_HOME>")
      .gsub(%r{(?:/[^/\n:]+)+/program\.rb}, "<PROGRAM>")
end

def run(bin, input, arguments, gem_home)
  stdout, stderr, status = Open3.capture3(bin, *arguments, stdin_data: input)
  {
    "arguments" => arguments,
    "stdin" => input,
    "stdout" => normalize(stdout, gem_home),
    "stderr" => normalize(stderr, gem_home),
    "exit_status" => status.exitstatus
  }
end

version = run(bin, "", ["--version"], gem_home)
help = run(bin, "", ["--help"], gem_home)

samples = {
  "single_line" => "1 + 2  # =>\n",
  "chunk_different_lengths" => <<~RUBY,
    short = 1 # =>
    much_longer_name = 22 # =>
    mid = 333 # =>
  RUBY
  "two_chunks_blank_separator" => <<~RUBY,
    a = 1 # =>
    longest_first_chunk = 22 # =>

    b = 3 # =>
    longer = 44 # =>
  RUBY
  "lines_without_marks" => <<~RUBY,
    value = 1
    value + 2
  RUBY
  "stale_value" => "1 + 2 # => 999\n",
  "multiple_values_one_line" => "(1..3).each { |n| n * 2 # => }\n",
  "exception" => "raise \"boom\" # =>\n",
  "puts_output" => "puts \"hello\" # =>\n",
  "multibyte_before_mark" => "word = \"héllo\" # =>\n",
  "code_past_existing_column" => <<~RUBY,
    x = 1                 # =>
    extraordinarily_long_name = 2 # =>
  RUBY
}

h_semicolon_before = <<~RUBY
  short = 1 # =>
  much_longer_name = 22 # =>
  mid = 333
RUBY
h_semicolon_after = <<~RUBY
  short = 1 # =>
  much_longer_name = 22 # =>
  mid = 333 # =>
RUBY

xmp_args = ["--xmpfilter-style", "--alignment-strategy", "chunk"]
plain_args = ["--alignment-strategy", "chunk"]
recording = {
  "recording" => "sib-m15",
  "gem" => {
    "version" => version,
    "help" => help,
    "command" => "seeing_is_believing --xmpfilter-style --alignment-strategy chunk"
  },
  "notes" => {
    "xmpfilter_style" => "Editor C-c C-c command; stdout replaces the Ruby buffer.",
    "plain_annotation" => "Recorded for comparison; it omits --xmpfilter-style.",
    "h_semicolon" => "The gem cannot add a mark. The editor appends # => when absent, then realigns the consecutive chunk without running the gem. The after_append xmpfilter result is the alignment oracle."
  },
  "cases" => samples.map { |name, input|
    {
      "name" => name,
      "xmpfilter_style" => run(bin, input, xmp_args, gem_home),
      "plain_annotation" => run(bin, input, plain_args, gem_home)
    }
  },
  "h_semicolon_alignment_oracle" => {
    "before_editor_adds_mark" => h_semicolon_before,
    "after_editor_appends_mark" => h_semicolon_after,
    "xmpfilter_style" => run(bin, h_semicolon_after, xmp_args, gem_home),
    "editor_owned_logic" => [
      "append # => when the current line has no mark",
      "realign the consecutive marked chunk without running seeing_is_believing"
    ]
  }
}

File.write(ARGV.fetch(0), JSON.pretty_generate(recording) + "\n")
RUBY_SCRIPT
