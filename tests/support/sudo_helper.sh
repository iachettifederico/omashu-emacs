#!/bin/sh
# Stand-in for sudo used by tests/sudo_edit.rs.  It accepts the same trailing
# operation as sudo would, verifies the first stdin line, and never escalates.
set -eu
: "${SUDO_EDIT_LOG:?SUDO_EDIT_LOG is required}"
: "${SUDO_EDIT_PASSWORD:?SUDO_EDIT_PASSWORD is required}"
printf '%s\n' "$*" >> "$SUDO_EDIT_LOG"
IFS= read -r password
[ "$password" = "$SUDO_EDIT_PASSWORD" ] || { printf '%s\n' 'authentication failed' >&2; exit 1; }
case "$1" in
  cat) cat "$2" ;;
  tee) tee "$2" >/dev/null ;;
  *) printf '%s\n' "unsupported helper operation: $1" >&2; exit 2 ;;
esac
