#!/usr/bin/env bash
# Record Magit cases using the shared real-command-loop recorder.
# With no arguments this retains the original S1 status-fixture route.
set -euo pipefail
cases=${1:-fixtures/magit-status.cases.el}
out=${2:-fixtures/magit-status.json}
scratch=$(mktemp -d "${TMPDIR:-/tmp}/magit-record.XXXXXX")
printf 'Magit recorder scratch: %s\n' "$scratch" >&2
# Magit is loaded directly by magit-support.el; make Ivy's package cache available
# to the shared recorder so Magit's completing-read prompts use the user's Ivy.
exec env RECORD_INTERACTIVE_PACKAGE_DIR=.cache/ivy-elpa \
  RECORD_INTERACTIVE_RUN_BASE="$scratch" \
  .agents/skills/port-from-emacs/assets/record-interactive.sh \
  "$cases" "$out"
