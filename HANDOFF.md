# Handoff

State of the project when work moved to another computer (2026-12-13), and what a new machine
(or a new agent session) needs to continue. Read `AGENTS.md` first; this file adds the state.

## Where things stand

- `main` holds milestones 1–14 plus follow-ups (M14 closed 2026-12-17). M15 is complete on `feat/ide-m15` (pending push); M16 is complete on `feat/org-m16` (pending push). Every `features.org` TODO and IN-PROGRESS entry is done.
- Suite: 674 tests pass, 16 ignored on purpose: the real-window tests (`window_*`, run them with
  `-- --ignored --test-threads=1` on Hyprland workspace 2), the Wayland clipboard round trip, the
  flat-file parse benchmark and PRIMARY end-to-end. Clippy has no new warnings outside `tests/support/`.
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
| M12 | files and buffers: H-D file commands, parent dirs, backups, auto-revert, save place, Ruby `*scratch*`, indentation, server + `omashu-emacs-client`, real-window harness | `odd/tasks/files-buffers-m12.md` |
| M13 | word wrap (bounded, 1 MB lines), file associations, Ruby path↔constant, Ruby host bridges, H-k, format/reindent, undo persistence + C-x u visualizer, dead keys, M-: and config reload, bookmarks, indent bars, show-paren, y/n everywhere, H-[ / H-] font size, sudo-edit, which-key, desktop launcher | `odd/tasks/editing-ui-m13.md` |
| M14 | completion on the Ivy-style layout from the user's vertico/orderless/consult config: consult (C-x b, C-c f/r/m), orderless, vertico-directory file prompts, marginalia, embark (act/dwim/bindings/export), wgrep, corfu; Ivy-era oracles re-recorded (L7-L11) | `odd/tasks/completion-m14.md` |
| M15 | IDE: direnv, buffer-local hooks/state, LiveTyping LSP and hover, RSpec, snippets, Seeing Is Believing, process input and floating window-harness windows | `odd/tasks/ide-m15.md` |
| M16 | Org next; both oracle sets are committed | `odd/tasks/org-m16.md` |
| M17 | Vertico candidate order (history, length, alpha) on every prompt that Vertico sorts; in-session minibuffer, M-x and file-name histories; Dired/Ruby file prompts use partial-completion | `odd/tasks/vertico-sort-m17.md` |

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
5. Install Mermaid CLI (`mmdc`) for real Org diagram rendering.
6. Session helpers lived in `/tmp` and are gone. Recreate them if wanted (they are personal, so they
   are not in the repository):
   - `alert.sh "<msg>"`: `notify-send` plus a chime, run before asking the user anything.
   - `smoke.sh [file] [seconds]`: runs the editor for N seconds on Hyprland workspace 2, silently
     (user preference), and prints `smoke_exit` (124 = it kept running). On Hyprland 0.57 (Lua config)
     launch with `hyprctl eval "hl.exec_cmd('[workspace 2 silent] <script>')"`; the script must run
     `devenv shell -- bash -c "timeout N cargo run -q -- FILE; echo \$? > <exit file>"`.

## Desktop install

Rerun `scripts/install-desktop.sh` after updating the editor to pick up the new build; it builds committed HEAD in `/tmp` and refreshes the user-local `~/bin/omashu-emacs` command and desktop-menu entry. The script never builds in this repository's `target/` directory.

## How work is done here

- Port behaviour with the `port-from-emacs` skill: record real Emacs first, replay fixtures through
  `tests/support/oracle.rs`, never hand-write expected values, `:diverge` only with user confirmation.
  Recorders: batch `capture.el`, interactive `record-interactive.sh`, expand-region / multiple-cursors
  recorders, and the mouse recorder (`fixtures/record-mouse.el`, isolated runs with
  `fixtures/record-mouse-isolated.sh`). After any recorder change, re-record existing fixtures to a
  temp directory and `cmp` them. Batch face and htmlize recordings lose colors: record face names with the palette; use `jq` to check recordings.
- Commit gate: suite exit 0 AND no new clippy warnings AND no personal paths in the outgoing diff (`git diff origin/main...HEAD | sed 's#fiachetti/##gI' | grep -inE '/[h]ome/|<user>'`); this push scan is case-insensitive and strips only the `fiachetti/` token (M16 L16). Combine the checks with `&&`, never just print them.
- Never run rustfmt on existing files (the project is not rustfmt-formatted).
- Disk (user rule, 2026-12-16): Rust builds fill `/home`. After every commit, check `df -h /home` and
  `du -sh target`; always remove `target/debug/incremental`, and run `cargo clean` when `target/` is over
  10 GB or `/home` has under 15 GB free. Extra worktrees share the main build dir
  (`CARGO_TARGET_DIR=<repo>/target`), never their own `target/`.
- Ask before merging and pushing ("cmp" from the user means commit, merge, push).
- Review worker diffs for: logic fitted to recorded shapes, `&str` slicing by char index, byte/char
  mixing, per-keystroke O(buffer) work, formatting churn, recorders left in `/tmp`, weakened tests.

## Ruby API notes

- Global minor modes: `Editor.define_global_minor_mode(:focus_mode, lighter: " Focus") { |on| ... }` registers an M-x toggle; query it with `Editor.global_minor_mode?(:focus_mode)`.
- `Editor.add_hook(:after_init) { ... }` runs once after `init.rb` finishes, before the startup file opens.
- Wrap commands with `handle = Editor.advise(:"forward-char", :around) { |original, *args| original.call(*args) }`, then remove it with `Editor.remove_advice(:"forward-char", handle)`.

## Open items

- PRIMARY end-to-end check not yet run on the desktop: with no editor instance open, run
  `devenv shell -- cargo test --test primary_selection -- --ignored`. An old editor build left running
  kept clearing the selection, so close all instances first.
- The independent verifier cannot execute tests: its isolated copy rejects the two tracked symlinks
  under `.claude/skills/`. Replacing them would let it run the suite (recommended, small).
- Recorder limits: Emacs's xterm SGR decoder overflows on C-M mouse modifiers (H-click is covered by
  direct tests); terminal Emacs has no PRIMARY provider (middle click covered by direct tests).
- Real-window tests: screenshots carry the state of the same frame (`Harness::screenshot_with_state`);
  read pixel geometry from that paired state, never from an earlier `state` call (M14 L19).
- Recordings that need tree-sitter modes run the system Emacs with the Nix grammar dir:
  `EMACS_ORACLE_BIN` and `EMACS_ORACLE_TREESIT` (M14 L10).
- M16 Org is complete on `feat/org-m16` (pending push): mode, templates, org-modern, Babel, shot macros and HTML export. Its plan and both committed oracle sets are in `odd/tasks/org-m16.md`.
- The window harness now launches floating windows at their exact size, so other workspace windows cannot tile them.
- `jeg2/camelize` is undefined in the user's configuration; the one snippet that calls it reports the void/unsupported expression rather than inventing a definition.
- Known M13 gaps (see the M13 log): which-key's layout oracle is 80 columns only (L23); `window_word_wrap` flaked once (L22);
  sudo-edit's password protocol was reviewed by the parent because the verifier was blocked (L21).
- Disk: `/home` is tight (other projects build there too). `cargo clean -p omashu-emacs` frees the test
  binaries without losing dependencies; desktop installs build in `/tmp`.
