#!/bin/sh
# Stand-in for sudo used by tests/sudo_edit.rs.  It never escalates, but it
# models the sudo behaviour that matters for safety: once a credential is
# cached, operations run WITHOUT reading a password from stdin, so a caller
# that prepends the password to the operation's input would write it into the
# target file.  -k drops the cache, -v only validates, -n refuses to read a
# password, -S and -p PROMPT are accepted.
set -eu
: "${SUDO_EDIT_LOG:?SUDO_EDIT_LOG is required}"
: "${SUDO_EDIT_PASSWORD:?SUDO_EDIT_PASSWORD is required}"
printf '%s\n' "$*" >> "$SUDO_EDIT_LOG"
stamp="$SUDO_EDIT_LOG.stamp"
validate=no
noninteractive=no
while [ $# -gt 0 ]; do
  case "$1" in
    -k) rm -f "$stamp"; shift ;;
    -p) shift 2 ;;
    -S) shift ;;
    -v) validate=yes; shift ;;
    -n) noninteractive=yes; shift ;;
    *) break ;;
  esac
done
if [ ! -e "$stamp" ]; then
  [ "$noninteractive" = no ] || { printf '%s\n' 'sudo: a password is required' >&2; exit 1; }
  IFS= read -r password || password=
  [ "$password" = "$SUDO_EDIT_PASSWORD" ] || { printf '%s\n' 'authentication failed' >&2; exit 1; }
  : > "$stamp"
fi
[ "$validate" = no ] || exit 0
case "$1" in
  cat) cat "$2" ;;
  tee) tee "$2" >/dev/null ;;
  *) printf '%s\n' "unsupported helper operation: $1" >&2; exit 2 ;;
esac
