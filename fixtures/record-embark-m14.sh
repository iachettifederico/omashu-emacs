#!/usr/bin/env bash
# Record Embark M14 oracle cases with the user's read-only ELPA packages.
# Usage: EMACS_ORACLE_ELPA=/path/to/elpa fixtures/record-embark-m14.sh
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
home=$(mktemp -d)
run=$(mktemp -d)
trap 'rm -rf "$home" "$run"' EXIT
repository=$PWD
for index in 0 1 2 3 4 5; do
  work="$run/$index"
  mkdir "$work"
  command="cd '$work' && HOME='$home' env -u GIT_EDITOR EMACS_ORACLE_ELPA='$EMACS_ORACLE_ELPA' TERM=xterm-256color emacs -nw -Q --eval '(set-frame-size (selected-frame) 120 32)' -l '$repository/fixtures/record-embark-m14.el' --eval \"(record-embark-m14-main \\\"$run/$index.json\\\" $index)\""
  script -qec "$command" /dev/null
done
jq -s 'add' "$run"/*.json > fixtures/embark-m14.json
