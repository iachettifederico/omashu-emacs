#!/usr/bin/env bash
# Record S9 through the shared terminal command-loop recorder.
# The caller removes the printed isolated directories after inspecting them.
set -euo pipefail

root=$(pwd)
home=$(mktemp -d)
run=$(mktemp -d)
env -u GIT_EDITOR HOME="$home" RECORD_INTERACTIVE_RUN_BASE="$run" \
  "$root/.agents/skills/port-from-emacs/assets/record-interactive.sh" \
  "$root/fixtures/word-wrap.cases.el" "$root/fixtures/word-wrap.json"
printf 'recorder HOME=%s run=%s\n' "$home" "$run"
