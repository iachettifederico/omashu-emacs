#!/usr/bin/env bash
# Record the M14 wgrep oracle directly against a constructed grep-mode buffer.
# Usage: EMACS_ORACLE_ELPA=/path/to/elpa devenv shell -- fixtures/record-wgrep-m14.sh
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
home=$(mktemp -d)
run=$(mktemp -d)
trap 'rm -rf "$home" "$run"' EXIT
repository=$PWD

for index in 0 1 2 3 4; do
  work="$run/$index"
  mkdir "$work"
  (
    cd "$work"
    HOME="$home" EMACS_ORACLE_ELPA="$EMACS_ORACLE_ELPA" \
      emacs --batch -Q \
      -l "$repository/fixtures/record-wgrep-m14.el" \
      --eval "(record-wgrep-m14-main \"$run/$index.json\" $index)"
  )
done

jq -s 'add' "$run"/*.json > fixtures/wgrep-m14.json
jq -e 'length == 5 and all(.[]; .outcome == "recorded" and (.snapshots | length > 0))' \
  fixtures/wgrep-m14.json >/dev/null
