#!/usr/bin/env bash
# Record M12 S11 buffer/window points from a pristine Emacs 31 session.
set -euo pipefail

root=$(pwd)
home=$(mktemp -d)
run=$(mktemp -d)
# The caller cleans these isolated recorder directories; never consult the real home.
env -u GIT_EDITOR HOME="$home" RECORD_INTERACTIVE_RUN_BASE="$run" \
  "$root/.agents/skills/port-from-emacs/assets/record-interactive.sh" \
  "$root/fixtures/record-buffer-positions.cases.el" \
  "$root/fixtures/buffer-positions.json"
printf 'recorder HOME=%s run=%s\n' "$home" "$run"
