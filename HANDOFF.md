# Handoff

State of the project when work moved to another computer (2026-12-13), and what a new machine
(or a new agent session) needs to continue. Read `AGENTS.md` first; this file adds the state.

## Where things stand

- `main` is up to date with `origin/main` and holds milestones 1–11 plus follow-ups.
- Suite: 365 tests pass, 3 ignored on purpose (Wayland clipboard round trip, flat-file parse
  benchmark, PRIMARY end-to-end). Clippy has no new warnings.
- Feature status lives in `features.org`; each milestone's plan, decisions and verbatim user requests
  live in `odd/tasks/<milestone>.md` (`## Log` entries L1, L2, …).

| Milestone | Scope | Plan |
|---|---|---|
| M1–M6 | window, buffers, keys, minibuffer (ivy-style), editing, windows, tree-sitter, navigation | `odd/tasks/*-m1..m6.md` |
| M7 | dired | `odd/tasks/dired-m7.md` |
| M8 | Markdown and `.html.erb` highlighting (org deferred by the user) | `odd/tasks/syntax-langs-m8.md` |
| M9 | electric pairs, expand region (granular, syntax-tree based), multiple cursors | `odd/tasks/editing-essentials-m9.md` |
| M10 | mouse: click/drag, wheel, C-wheel scale, middle/right click, dired/candidate clicks, resize; PRIMARY selection follow-ups | `odd/tasks/mouse-m10.md` |
| M11 | Magit: status, staging, commit, push/pull/fetch, log/diff, branches, stash, rebase, revert, ignore, transients, faces; C-< / C-> | `odd/tasks/magit-m11.md` |

## Setting up a new machine

1. Clone, then run everything through devenv: `devenv shell -- cargo test`.
   The dev profile optimises dependencies, so `devenv shell -- cargo run -- <file or dir>` is usable.
2. Runtime tools the editor calls: `wl-clipboard` (`wl-copy`/`wl-paste`, clipboard and PRIMARY),
   `rg` (ripgrep commands), `ls` and `df` (dired).
3. Recording fixtures needs Emacs (31.x was used) and the user's `~/.emacs.d/elpa` packages
   (theme, expand-region, markdown-mode, web-mode, diredfl, multiple-cursors). `~/.emacs.d` is read-only.
4. Recreate the gitignored package copies under `.cache/` (workers must stay inside the repository):
   - ivy: the install command in `fixtures/README.md` (fills `.cache/ivy-elpa`).
   - multiple-cursors: `mkdir -p .cache/mc-elpa && cp -r ~/.emacs.d/elpa/multiple-cursors-* .cache/mc-elpa/`
     (the recorders expect `multiple-cursors-20260117.1733`; adjust the path in
     `fixtures/record-multiple-cursors.el` and `fixtures/mouse-mc.cases.el` if the version differs).
   - `.cache/dired-parent` is created by `fixtures/dired-support.el` while recording.
5. Session helpers lived in `/tmp` and are gone. Recreate them if wanted (they are personal, so they
   are not in the repository):
   - `alert.sh "<msg>"`: `notify-send` plus a chime, run before asking the user anything.
   - `smoke.sh [file] [seconds]`: runs the editor for N seconds on Hyprland workspace 2, silently
     (user preference), and prints `smoke_exit` (124 = it kept running). On Hyprland 0.57 (Lua config)
     launch with `hyprctl eval "hl.exec_cmd('[workspace 2 silent] <script>')"`; the script must run
     `devenv shell -- bash -c "timeout N cargo run -q -- FILE; echo \$? > <exit file>"`.

## Desktop install

Run `scripts/install-desktop.sh` after updating the editor to build committed HEAD in `/tmp` and refresh the user-local `~/bin/my-emacs` command and desktop-menu entry. The script never builds in this repository's `target/` directory.

## How work is done here

- Port behaviour with the `port-from-emacs` skill: record real Emacs first, replay fixtures through
  `tests/support/oracle.rs`, never hand-write expected values, `:diverge` only with user confirmation.
  Recorders: batch `capture.el`, interactive `record-interactive.sh`, expand-region / multiple-cursors
  recorders, and the mouse recorder (`fixtures/record-mouse.el`, isolated runs with
  `fixtures/record-mouse-isolated.sh`). After any recorder change, re-record existing fixtures to a
  temp directory and `cmp` them.
- Commit gate: suite exit 0 AND no new clippy warnings AND no personal paths in fixtures
  (`grep -rn '/home/\|<user>' fixtures/`) — combined with `&&`, never just printed.
- Never run rustfmt on existing files (the project is not rustfmt-formatted).
- Disk (user rule, 2026-12-16): Rust builds fill `/home`. After every commit, check `df -h /home` and
  `du -sh target`; always remove `target/debug/incremental`, and run `cargo clean` when `target/` is over
  10 GB or `/home` has under 15 GB free. Extra worktrees share the main build dir
  (`CARGO_TARGET_DIR=<repo>/target`), never their own `target/`.
- Ask before merging and pushing ("cmp" from the user means commit, merge, push).
- Review worker diffs for: logic fitted to recorded shapes, `&str` slicing by char index, byte/char
  mixing, per-keystroke O(buffer) work, formatting churn, recorders left in `/tmp`, weakened tests.

## Open items

- PRIMARY end-to-end check not yet run on the desktop: with no editor instance open, run
  `devenv shell -- cargo test --test primary_selection -- --ignored`. An old editor build left running
  kept clearing the selection, so close all instances first.
- The independent verifier cannot execute tests: its isolated copy rejects the two tracked symlinks
  under `.claude/skills/`. Replacing them would let it run the suite (recommended, small).
- Recorder limits: Emacs's xterm SGR decoder overflows on C-M mouse modifiers (H-click is covered by
  direct tests); terminal Emacs has no PRIMARY provider (middle click covered by direct tests).
- Remaining `features.org` work: org highlighting (deferred; recommended route: port org-mode
  font-lock from recordings), files and buffers group, Ruby LSP, which-key, consult, embark,
  marginalia, corfu, snippets, font commands.
