#!/usr/bin/env bash
# Records each mouse case in its own fresh `emacs -nw -Q` (like record-interactive.sh), so state one
# case leaves behind (opened files, windows, dired buffers) cannot stall or change the next one.
# Usage: fixtures/record-mouse-isolated.sh fixtures/<name>.cases.el fixtures/<name>.json
set -euo pipefail
cases="$1"; out="$2"
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
count=$(emacs --batch -Q --eval "(princ (length (with-temp-buffer (insert-file-contents \"$cases\") (read (current-buffer)))))")
for ((i = 0; i < count; i++)); do
  # Case files stay next to the original so relative loads (dired-support.el) resolve the same way.
  case_file="$(dirname "$cases")/_mouse-case-$i.cases.el"
  emacs --batch -Q --eval "(with-temp-file \"$case_file\" (prin1 (list (nth $i (with-temp-buffer (insert-file-contents \"$cases\") (read (current-buffer))))) (current-buffer)))"
  if ! timeout "${CASE_TIMEOUT:-40}" script -qec "TERM=xterm-256color emacs -nw -Q -l $here/record-mouse.el $case_file $work/$i.json" /dev/null > "$work/$i.log" 2>&1 || [ ! -s "$work/$i.json" ]; then
    rm -f "$case_file"; echo "case $i failed or timed out; see a rerun with CASE_TIMEOUT" >&2; exit 1
  fi
  rm -f "$case_file"
done
emacs --batch -Q --eval "(progn (require 'json) (let ((json-encoding-pretty-print t) (all nil)) (dotimes (i $count) (setq all (append all (append (json-read-file (format \"$work/%d.json\" i)) nil)))) (with-temp-file \"$out\" (insert (json-encode (vconcat all)) \"\n\"))))"
echo "wrote $count case(s) to $out"
