#!/usr/bin/env bash
# Record Emacs 31 server/emacsclient behavior in an isolated batch server.
# Usage: env -u GIT_EDITOR devenv shell -- fixtures/record-server.sh
set -euo pipefail
unset GIT_EDITOR

root=$(mktemp -d /tmp/omashu-emacs-server-XXXXXX)
home="$root/home"
socket="$root/socket"
name="omashu-emacs-server-fixture-$$"
ready="$root/ready"
control="$root/control"
events="$root/events.jsonl"
clients="$root/clients.jsonl"
mkdir -p "$home" "$socket"
chmod 700 "$root" "$home" "$socket"
: >"$control"
: >"$events"
: >"$clients"

server_pid=''
cleanup() {
  if [[ -n $server_pid ]] && kill -0 "$server_pid" 2>/dev/null; then
    kill "$server_pid" 2>/dev/null || true
    wait "$server_pid" 2>/dev/null || true
  fi
  # Restrict the check to this recorder's unique socket/name; never inspect or
  # signal the user's Emacs server.
  if pgrep -af "emacs.*$name" >/dev/null 2>&1; then
    printf 'recorder server process remained: %s\n' "$name" >&2
    exit 1
  fi
}
trap cleanup EXIT

wait_for_file() {
  local path=$1 label=$2
  local n=0
  until [[ -e $path ]]; do
    (( n += 1 ))
    if (( n > 200 )); then printf 'timed out waiting for %s\n' "$label" >&2; exit 1; fi
    sleep 0.05
  done
}

signal_server() {
  local command=$1
  printf '%s\n' "$command" >"$control"
  local n=0
  until ruby -rjson -e 'exit File.foreach(ARGV[0]).any? { |line| JSON.parse(line)["name"] == ARGV[1] } ? 0 : 1' "$events" "$command"; do
    (( n += 1 ))
    if (( n > 200 )); then printf 'timed out waiting for server event %s\n' "$command" >&2; exit 1; fi
    sleep 0.05
  done
}

record_client() {
  local name=$1 status=$2 stdout=$3 stderr=$4
  NAME="$name" STATUS="$status" STDOUT_FILE="$stdout" STDERR_FILE="$stderr" ruby -rjson -e \
    'puts JSON.generate({"name"=>ENV.fetch("NAME"), "client"=>{"stdout"=>File.binread(ENV.fetch("STDOUT_FILE")), "stderr"=>File.binread(ENV.fetch("STDERR_FILE")), "exit"=>ENV.fetch("STATUS").to_i}})' >>"$clients"
}

run_client() {
  local case_name=$1; shift
  local stdout="$root/$case_name.stdout" stderr="$root/$case_name.stderr" status
  set +e
  timeout --foreground --kill-after=1s 10s env HOME="$home" emacsclient -s "$socket/$name" "$@" >"$stdout" 2>"$stderr"
  status=$?
  set -e
  record_client "$case_name" "$status" "$stdout" "$stderr"
}

# The server is a batch Emacs process, not --daemon: it owns only $socket.
SERVER_RECORD_ROOT="$root" SERVER_SOCKET_DIR="$socket" SERVER_NAME="$name" \
SERVER_READY_FILE="$ready" SERVER_CONTROL_FILE="$control" SERVER_EVENTS_FILE="$events" \
SERVER_WAIT_FILE="$root/no-wait.txt" HOME="$home" \
env -u GIT_EDITOR emacs --batch -Q -l fixtures/record-server.el >"$root/server.stdout" 2>"$root/server.stderr" &
server_pid=$!
wait_for_file "$ready" 'batch server ready signal'

printf 'one\ntwo\nthree\n' >"$root/no-wait.txt"
run_client open-no-wait -n "$root/no-wait.txt"
signal_server open-no-wait
run_client open-position -n +3:2 "$root/no-wait.txt"
signal_server open-position

# Each waiting visit receives a separate new file, so server-kill-new-buffers
# can be observed independently.
wait_client() {
  local case_name=$1 file=$2 action=$3
  local client_file=${4:-$file} write_file=${5:-yes}
  local stdout="$root/$case_name.stdout" stderr="$root/$case_name.stderr" status
  if [[ $write_file == yes ]]; then printf 'one\ntwo\nthree\n' >"$file"; fi
  # The batch server reads the canonical wait-file through this symlink.  The
  # previsited case intentionally gives emacsclient this same spelling, so
  # server-visit-files recognizes the pre-existing buffer.
  ln -sfn "$file" "$root/wait-current.txt"
  timeout --foreground --kill-after=1s 10s env HOME="$home" emacsclient -s "$socket/$name" "$client_file" >"$stdout" 2>"$stderr" &
  local client_pid=$!
  sleep 0.2
  signal_server "$action"
  set +e; wait "$client_pid"; status=$?; set -e
  record_client "$case_name" "$status" "$stdout" "$stderr"
}

# record-server.el's initial wait path is a stable symlink, retargeted per case.
ln -s "$root/unmodified.txt" "$root/wait-current.txt"
# Restart once with the stable symlink as its configured wait file; this makes
# each timer action operate on the file selected immediately above.
kill "$server_pid"
wait "$server_pid" || true
server_pid=''
rm -f "$ready" "$control"
: >"$control"
SERVER_RECORD_ROOT="$root" SERVER_SOCKET_DIR="$socket" SERVER_NAME="$name" \
SERVER_READY_FILE="$ready" SERVER_CONTROL_FILE="$control" SERVER_EVENTS_FILE="$events" \
SERVER_WAIT_FILE="$root/wait-current.txt" HOME="$home" \
env -u GIT_EDITOR emacs --batch -Q -l fixtures/record-server.el >"$root/server.stdout" 2>"$root/server.stderr" &
server_pid=$!
wait_for_file "$ready" 'batch server ready signal after wait setup'

wait_client server-edit-unmodified "$root/unmodified.txt" finish-unmodified
wait_client server-edit-modified-yes "$root/modified-yes.txt" finish-modified-yes
wait_client server-edit-modified-no "$root/modified-no.txt" finish-modified-no

# Two waiting clients: release the first and record the buffer selected next.
printf 'first\n' >"$root/two-first.txt"; printf 'second\n' >"$root/two-second.txt"
ln -sfn "$root/two-first.txt" "$root/wait-current.txt"
timeout --foreground --kill-after=1s 10s env HOME="$home" emacsclient -s "$socket/$name" "$root/two-first.txt" >"$root/two-first.stdout" 2>"$root/two-first.stderr" & first_pid=$!
timeout --foreground --kill-after=1s 10s env HOME="$home" emacsclient -s "$socket/$name" "$root/two-second.txt" >"$root/two-second.stdout" 2>"$root/two-second.stderr" & second_pid=$!
sleep 0.2
signal_server finish-first-of-two
set +e; wait "$first_pid"; first_status=$?; set -e
record_client two-waiting-first "$first_status" "$root/two-first.stdout" "$root/two-first.stderr"
# Finish the second client to avoid relying on timeout cleanup.
ln -sfn "$root/two-second.txt" "$root/wait-current.txt"
signal_server finish-two-second
set +e; wait "$second_pid"; second_status=$?; set -e
record_client two-waiting-second "$second_status" "$root/two-second.stdout" "$root/two-second.stderr"

# Already-visited is server-owned false; the new file is server-owned true.
printf 'previsited\n' >"$root/previsited.txt"
ln -sfn "$root/previsited.txt" "$root/wait-current.txt"
signal_server previsit
wait_client previsited-buffer "$root/previsited.txt" finish-previsited "$root/wait-current.txt" no
wait_client new-buffer "$root/new-buffer.txt" finish-new-buffer

run_client eval-number -e '(+ 1 2)'
run_client eval-string -e '"s"'
run_client eval-error -e '(error "boom")'
missing_out="$root/no-server.stdout"; missing_err="$root/no-server.stderr"
set +e
timeout --foreground --kill-after=1s 10s env HOME="$home" emacsclient -s "$socket/no-server" -e '(+ 1 2)' >"$missing_out" 2>"$missing_err"
missing_status=$?
set -e
record_client no-server "$missing_status" "$missing_out" "$missing_err"

signal_server stop
wait "$server_pid"
server_pid=''

# Pair driver observations with batch-Emacs timer observations and normalize
# every recorder-private path before publishing the fixture.
ROOT="$root" ruby -rjson -e '
  root = ENV.fetch("ROOT")
  notes = {
    "open-no-wait" => "server-visit-files visits the request; server-execute dispatches it.",
    "open-position" => "server-visit-files applies +LINE:COLUMN; server-execute dispatches it.",
    "server-edit-unmodified" => "server-edit calls server-done; server-buffer-done kills a server-created unmodified buffer.",
    "server-edit-modified-yes" => "server-edit calls server-done; server-buffer-done asks before killing a modified server-created buffer.",
    "server-edit-modified-no" => "server-edit calls server-done; server-buffer-done leaves the file unsaved, then kills this server-created buffer.",
    "two-waiting-first" => "server-edit/server-done select the next waiting buffer after completing the first client.",
    "two-waiting-second" => "server-edit/server-done complete the remaining waiting client.",
    "previsited-buffer" => "server-buffer-done distinguishes a buffer server-visit-files did not create.",
    "new-buffer" => "server-buffer-done applies server-kill-new-buffers to a server-created buffer.",
    "eval-number" => "server-execute evaluates -e forms and prints their values.",
    "eval-string" => "server-execute evaluates -e forms and prints their values.",
    "eval-error" => "server-execute reports evaluation errors to the client.",
    "no-server" => "emacsclient fails before server-execute when no socket is listening."
  }
  clients = File.foreach(ARGV[0]).map { |line| JSON.parse(line) }.to_h { |r| [r["name"], r] }
  events = File.foreach(ARGV[1]).map { |line| JSON.parse(line) }.to_h { |r| [r["name"], r] }
  event_name = {
    "server-edit-unmodified" => "finish-unmodified",
    "server-edit-modified-yes" => "finish-modified-yes",
    "server-edit-modified-no" => "finish-modified-no",
    "two-waiting-first" => "finish-first-of-two",
    "two-waiting-second" => "finish-two-second",
    "previsited-buffer" => "finish-previsited",
    "new-buffer" => "finish-new-buffer"
  }
  order = %w[open-no-wait open-position server-edit-unmodified server-edit-modified-yes server-edit-modified-no two-waiting-first two-waiting-second previsited-buffer new-buffer eval-number eval-string eval-error no-server]
  output = order.map do |name|
    record = { "name" => name, "client" => (clients[name] || { "client" => {} })["client"], "emacs" => events[event_name.fetch(name, name)], "notes" => notes.fetch(name) }
    JSON.parse(JSON.generate(record), symbolize_names: false).then { |value| JSON.parse(JSON.generate(value).gsub(File.join(root, "socket"), "<SOCKET>").gsub(root, "<ROOT>")) }
  end
  File.write(ARGV[2], JSON.pretty_generate(output) + "\n")
' "$clients" "$events" fixtures/server.json

printf '%s\n' "$root" >&2
