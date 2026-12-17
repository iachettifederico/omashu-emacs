#!/usr/bin/env bash
# Record the user's Vertico directory bindings against an isolated HOME.
# Usage: set EMACS_ORACLE_ELPA and RECORD_INTERACTIVE_RUN_BASE to an empty system-temporary directory.
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
: "${RECORD_INTERACTIVE_RUN_BASE:?set an empty system-temporary recorder directory}"
home=$(mktemp -d)
trap 'rm -rf "$home" "$RECORD_INTERACTIVE_RUN_BASE"' EXIT
HOME="$home" env -u GIT_EDITOR \
  EMACS_ORACLE_ELPA="$EMACS_ORACLE_ELPA" \
  RECORD_INTERACTIVE_RUN_BASE="$RECORD_INTERACTIVE_RUN_BASE" \
  .agents/skills/port-from-emacs/assets/record-interactive.sh \
  fixtures/file-prompt-m14.cases.el fixtures/file-prompt-m14.json
RECORDER_HOME="$home" ruby -rjson -e '
  path = "fixtures/file-prompt-m14.json"
  value = JSON.parse(File.read(path))
  home = ENV.fetch("RECORDER_HOME")
  run_path = Regexp.new("/" + "tmp" + "/.*/\\d+/")
  walk = ->(x) { case x; when Hash then x.each { |_k, v| walk[v] }; when Array then x.each { |v| walk[v] }; when String then x.gsub!(home, "<HOME>"); x.gsub!(run_path, "<RUN>/"); end }
  walk[value]
  File.write(path, JSON.pretty_generate(value) + "\n")
'
