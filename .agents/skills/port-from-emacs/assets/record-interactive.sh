#!/usr/bin/env bash
# Record interactive minibuffer cases, each in a fresh terminal Emacs.
# Usage (from the repository root): record-interactive.sh CASES.el OUT.json
#
# Every case runs in its own directory .cache/run/<cases-name>/<index>/ with a
# pristine copy of the fixture files, so prompts, buffers and file edits from
# one case can never leak into the next. A case that hangs is killed after
# CASE_TIMEOUT seconds (default 30) and recorded with outcome "timeout".
set -euo pipefail

cases=$(realpath "$1")
out=$(realpath -m "$2")
root=$(pwd)
here=$(dirname "$(realpath "$0")")
recorder="$here/capture-interactive.el"
timeout_s=${CASE_TIMEOUT:-30}
run_base=${RECORD_INTERACTIVE_RUN_BASE:-"$root/.cache/run/$(basename "$cases" .cases.el)"}
package_cache=${RECORD_INTERACTIVE_PACKAGE_DIR:-.cache/ivy-elpa}
package_cache=${package_cache#./}

[ -d "$root/$package_cache" ] || { echo "missing $package_cache" >&2; exit 1; }

# Deterministic fixture files used by the find-file and quit cases.
make_fixtures() {
  mkdir -p "$1/dir"
  printf 'alpha\n' > "$1/alpha.txt"
  printf 'beta\n' > "$1/beta.txt"
  printf 'inside\n' > "$1/dir/inside.txt"
  printf 'original\n' > "$1/quit.txt"
}

count=$(emacs --batch -Q --eval "(princ (length (with-temp-buffer (insert-file-contents \"$cases\") (read (current-buffer)))))")

if [ -z "${RECORD_INTERACTIVE_RUN_BASE:-}" ]; then
  rm -rf "$run_base"
else
  [ -d "$run_base" ] && [ -z "$(find "$run_base" -mindepth 1 -maxdepth 1 -print -quit)" ] || {
    echo "RECORD_INTERACTIVE_RUN_BASE must be an empty directory" >&2; exit 1;
  }
fi
for ((i = 0; i < count; i++)); do
  dir="$run_base/$i"
  mkdir -p "$dir/.cache"
  make_fixtures "$dir/.cache/ivy-files"
  mkdir -p "$(dirname "$dir/$package_cache")"
  ln -s "$root/$package_cache" "$dir/$package_cache"
  cmd="cd '$dir' && TERM=xterm-256color RECORD_INTERACTIVE_PACKAGE_DIR='$package_cache' emacs -nw -Q --eval '(set-frame-size (selected-frame) 80 24)' -l '$recorder' '$cases' '$dir/out.json' $i"
  if ! timeout "$timeout_s" script -qec "$cmd" /dev/null > "$dir/terminal.log" 2>&1 || [ ! -s "$dir/out.json" ]; then
    emacs --batch -Q --eval "(let* ((cs (with-temp-buffer (insert-file-contents \"$cases\") (read (current-buffer)))) (name (plist-get (nth $i cs) :name))) (require 'json) (with-temp-file \"$dir/out.json\" (insert (json-encode (vector (list (cons 'name name) (cons 'outcome \"timeout\")))))))"
  fi
  echo "case $i: $(grep -o '"outcome":"[^"]*"' "$dir/out.json" | head -1)"
done

# Merge per-case arrays into one array, in case order.
emacs --batch -Q --eval "(progn (require 'json)
  (let ((all nil) (json-encoding-pretty-print t))
    (dotimes (i $count)
      (setq all (append all (append (json-read-file (format \"$run_base/%d/out.json\" i)) nil))))
    (with-temp-file \"$out\" (insert (json-encode (vconcat all)) \"\n\"))))"
echo "wrote $count case(s) to $out"
