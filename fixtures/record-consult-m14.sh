#!/usr/bin/env bash
# Record the interactive Consult M14 oracle with the user's read-only ELPA packages.
# Usage: EMACS_ORACLE_ELPA=/path/to/elpa fixtures/record-consult-m14.sh
set -euo pipefail
: "${EMACS_ORACLE_ELPA:?set EMACS_ORACLE_ELPA to the read-only ELPA directory}"
: "${RECORD_INTERACTIVE_RUN_BASE:?set an empty system-temporary recorder directory}"
home=$(mktemp -d)
trap 'rm -rf "$home" "$RECORD_INTERACTIVE_RUN_BASE"' EXIT
oracle_bin=${EMACS_ORACLE_BIN:-emacs}
mkdir -p "$home/bin"
cat > "$home/bin/emacs" <<'EOF'
#!/usr/bin/env bash
exec "$EMACS_ORACLE_BIN" "$@"
EOF
chmod +x "$home/bin/emacs"
HOME="$home" PATH="$home/bin:$PATH" env -u GIT_EDITOR \
  EMACS_ORACLE_ELPA="$EMACS_ORACLE_ELPA" EMACS_ORACLE_BIN="$oracle_bin" \
  EMACS_ORACLE_TREESIT="${EMACS_ORACLE_TREESIT:-}" \
  RECORD_INTERACTIVE_RUN_BASE="$RECORD_INTERACTIVE_RUN_BASE" \
  .agents/skills/port-from-emacs/assets/record-interactive.sh \
  fixtures/consult-m14.cases.el fixtures/consult-m14.json
# `capture-interactive--root` includes recorder-private mktemp components.  Keep
# the oracle portable while retaining the recorded relative fixture path.
RECORDER_HOME="$home" ruby -rjson -e '
  path = "fixtures/consult-m14.json"
  value = JSON.parse(File.read(path))
  home = ENV.fetch("RECORDER_HOME")
  walk = ->(x) { case x; when Hash then x.each { |_k, v| walk[v] }; when Array then x.each { |v| walk[v] }; when String then x.gsub!(home, "<HOME>"); x.gsub!(%r{/tmp/.*/\d+/}, "<RUN>/"); end }
  walk[value]
  File.write(path, JSON.pretty_generate(value) + "\n")
'
