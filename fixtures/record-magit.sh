#!/usr/bin/env bash
# Record Magit S1 cases using the shared real-command-loop recorder.
set -euo pipefail
scratch=$(mktemp -d "${TMPDIR:-/tmp}/magit-record.XXXXXX")
printf 'Magit recorder scratch: %s\n' "$scratch" >&2
exec env RECORD_INTERACTIVE_PACKAGE_DIR=.cache/magit-elpa \
  RECORD_INTERACTIVE_RUN_BASE="$scratch" \
  .agents/skills/port-from-emacs/assets/record-interactive.sh \
  fixtures/magit-status.cases.el fixtures/magit-status.json
