#!/usr/bin/env bash
# Record Marginalia at a fixed 120-column terminal width with an isolated HOME.
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
home=$(mktemp -d)
run=$(mktemp -d)
trap 'rm -rf "$home" "$run"' EXIT
repository=$PWD
for index in 0 1 2; do
  work="$run/$index"
  mkdir "$work"
  command="cd '$work' && HOME='$home' env -u GIT_EDITOR EMACS_ORACLE_ELPA='$EMACS_ORACLE_ELPA' TERM=xterm-256color emacs -nw -Q --eval '(set-frame-size (selected-frame) 120 30)' -l '$repository/fixtures/record-marginalia-m14.el' --eval \"(record-marginalia-m14-main \\\"$repository/fixtures/marginalia-m14.cases.el\\\" \\\"$run/$index.json\\\" $index)\""
  script -qec "$command" /dev/null
done
jq -s 'add' "$run"/*.json > fixtures/marginalia-m14.json
