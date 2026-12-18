#!/usr/bin/env bash
# Record the M17 Vertico/Orderless candidate-order oracle in an isolated HOME.
# Usage: EMACS_ORACLE_ELPA=~/.emacs.d/elpa RECORD_INTERACTIVE_RUN_BASE="$(mktemp -d)" fixtures/record-vertico-sort-m17.sh
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
: "${RECORD_INTERACTIVE_RUN_BASE:?set an empty system-temporary recorder directory}"
home=$(mktemp -d)
trap 'rm -rf "$home" "$RECORD_INTERACTIVE_RUN_BASE"' EXIT
HOME="$home" env -u GIT_EDITOR \
  EMACS_ORACLE_ELPA="$EMACS_ORACLE_ELPA" \
  RECORD_INTERACTIVE_RUN_BASE="$RECORD_INTERACTIVE_RUN_BASE" \
  .agents/skills/port-from-emacs/assets/record-interactive.sh \
  fixtures/vertico-sort-m17.cases.el fixtures/vertico-sort-m17.json
RECORDER_HOME="$home" ruby -rjson -e '
  path = "fixtures/vertico-sort-m17.json"
  value = JSON.parse(File.read(path))
  home = ENV.fetch("RECORDER_HOME")
  walk = ->(x) { case x; when Hash then x.each { |_k, v| walk[v] }; when Array then x.each { |v| walk[v] }; when String then x.gsub!(home, "<HOME>"); x.gsub!(%r{/tmp/.*/\d+/}, "<RUN>/"); end }
  walk[value]
  File.write(path, JSON.pretty_generate(value) + "\n")
'
