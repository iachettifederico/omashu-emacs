# Editing basics — milestone 3

Hyper key, region and kill ring, undo, and the user's line commands from ~/.emacs.d/Readme.org.
Builds on milestone 2 (odd/tasks/minibuffer-m2.md). Branch: feat/editing-m3. Porting method: port-from-emacs.

## Specs

- S1: Hyper key. The user's Wayland keymap makes Menu hold Super+Alt+Ctrl; the config (§ Global
  keybindings / Menu key as Hyper) translates `C-M-s-<key>` to `H-<key>` and `C-M-s-S-<key>` to
  `H-S-<key>` for a-z, 0-9, `-=[]\;',./`` ` ``!@#$%^&*()_+{}|:"<>?~`, return, tab, backspace, delete,
  escape, arrows, home, end, prior, next, f1-f12. "holding Menu and pressing d repeatedly sends H-d
  every time"; "Menu-0 is H-0, Menu-S-0 is H-) (Shift is consumed by the symbol), and Menu-S-d is H-S-d".
  Existing H- bindings (H-s save) start working.
- S2: Mark and region. C-SPC sets the mark (echo "Mark set"), the region between mark and point is
  highlighted while active, C-g deactivates it, C-x C-x exchanges point and mark. Typing or DEL with an
  active region replaces/deletes it (delete-selection-mode, features.org "Delete selection").
  Region highlight is drawn as real rectangles, not glyphs (L15 of milestone 2).
- S3: Kill ring (internal, no system clipboard yet): C-w kill-region, M-w copy, C-k kill-line,
  C-y yank, M-y (consult-yank-pop in the user's config) deferred, H-- kill-whole-line. Consecutive
  kills append like Emacs. Exact behaviors from recordings.
- S4: Undo with undo-tree semantics (§ Undo tree, global-undo-tree-mode): C-/ and C-_ undo, C-? and
  M-_ redo; undoing then editing keeps the old branch (no history is lost). Command-level undo
  boundaries; consecutive self-inserts grouped like Emacs. Exact grouping from recordings.
  Deferred: persisting history to disk, C-x u visualizer.
- S5: The user's line commands, written in Ruby on a Ruby buffer API, each from recordings of the
  user's own definitions:
  - H-S-<up> / H-S-<down>: fiachetti/move-line-or-region-up/down, including the decided fix:
    "one\n◆two\nthr▮ee\nfour" -> "one\nfour\n◆two\nthree▮" and, for a single line,
    "one\ntw▮o\nthree" -> "one\nthree\ntw▮o" (features.org "fix it", :diverge; L3).
  - H-d: fiachetti/duplicate-line (kill ring untouched, point at the same column in the copy).
  - H--: kill-whole-line. H-j: (join-line -1) (join with the next line). H-l: sort-lines.
  - C-<return>: fiachetti/open-line-below. C-S-<return>: fiachetti/open-line-above.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S3-S5 | worker + parent fixes: oracle recordings | 6506426 |
| T3 | S1 | inline: Hyper translation in Editor::handle_key (front-end independent) | 8c4c268 |
| T4 | S2 | worker: mark, region, delete-selection, rectangle highlight | 152f9b2 |
| T5 | S3 | worker: kill ring commands | 152f9b2 |
| T9 | S2-S5 | worker: shared fixture replay harness (tests/support/oracle.rs) | 6b9d1c7 |
| T6 | S4 | worker + parent redesign: undo-tree core | ca58ca0 |
| T7 | S5 | worker: Ruby buffer API (Editor::Buffer) + line commands in src/ruby/runtime/editing.rb | 1dcd8e6 |
| T8 | S1-S5 | verify: 104 tests, 46 recordings replayed, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-10): "yes" — to: "Do you want the editing basics next (Hyper key, undo, your line
  commands), or would you rather start with windows and splits?" (read as the recommended option).
- L2: Prerequisites added by the parent because the requested commands need them: mark/region (move
  region, sort-lines), kill ring (kill-whole-line). Deferred to keep the milestone reviewable: system
  clipboard, undo persistence, undo-tree visualizer, M-y.
- L3: T2 recordings (worker; parent fixes): fixtures/line-commands (31 cases), kill-ring (10),
  undo (5, interactive with undo-tree). Deterministic across two runs. Recorded facts the
  implementation must reproduce (fixtures are the authority, these are reminders):
  - Undo: typing "abc" is one undo group; "abc RET de" undoes "de", then the newline, then "abc";
    redo restores "abc" with point at its start ("▮abc"); after undo + new typing, redo signals
    "No further redo information" (old branch kept, not on the redo path); undo at the start of
    history signals "No further undo information".
  - Kill: C-k at end of buffer signals "End of buffer"; consecutive kills append into one entry.
  - Move region keeps mark at the start and point at the end of the moved lines whatever the original
    direction ("one\ntw▮o\nthree\n◆four\nfive" down -> "one\nfour\n◆two\nthree▮\nfive").
  Parent fixes: the interactive recorder missed command-loop errors (they do not go through
  `message`; the worker reported "Mark set", which came from the case setup) -> opt-in
  `:capture-errors t` / `command_errors`; ivy recording re-checked identical. The single-line form of
  the move-down quirk ("one\ntw▮o\nthree" unchanged in Emacs) is marked `:diverge` with expected
  "one\nthree\ntw▮o", applying the user's "fix it" decision (features.org) to the line case too.
- L4: T4+T5 (152f9b2) verified by parent: 95/95 tests, clippy clean, smoke 124. Gap found in review:
  tests/killring_m3.rs hand-copies the recorded expectations instead of reading
  fixtures/kill-ring.json (port-from-emacs Hard Rule: tests replay the recordings). Added T9: a shared
  replay harness used by kill-ring, undo and line-command tests. Cursor and candidate highlight are
  still clipped glyphs; the region uses the new rectangle pipeline.
- L5: The harness exposed a recorder bug: capture.el (batch, no command loop) never applied
  `deactivate-mark`, so recordings showed regions active after C-w / M-w / delete-selection / sort-lines.
  Fixed in capture.el (95b2cf1), kill-ring and line-commands re-recorded (deterministic); move-region
  cases keep an active region because the user's command sets deactivate-mark nil. T9 (6b9d1c7): 10/10
  kill-ring cases replayed from JSON, no skips; self-test proves mismatches are reported; 96/96 tests.
- L6: T6 (ca58ca0). Worker's version (5/5 undo recordings replayed) recorded each command by copying and
  diffing the whole buffer: 200 keystrokes in a 4 MB buffer took 89 s in a debug build (measured by
  putting the old record_edit back temporarily). Parent redesign: changes are captured at the two
  edit primitives (insert_str, remove_chars) while a command runs; every buffer collects its own group
  (a command may edit several buffers); undo/redo replay never records itself. Same test: 0.38 s
  debug, 0.04 s release. tests/undo_perf.rs pins it (2 s bound). 100/100 tests, clippy clean, smoke 124.
  Open: no amalgamation limit (Emacs groups at most 20 self-inserts; recordings did not cover it);
  history is unbounded in memory.
- L7: T7 (1dcd8e6) verified by parent: 31/31 line-command recordings replayed (29 exact, 2 approved
  :diverge asserted, 0 skipped); 104/104 tests (the worker reported 88, a miscount); clippy clean;
  smoke 124. Host buffer calls return numbers or the touched range only (no whole-buffer copies);
  tests/line_commands_perf.rs pins a Ruby command on a 4 MB buffer. Runtime commands load before
  init.rb, so the user can rebind or redefine them.
- L8 (user, 2026-12-11): "it works nicely" — Hyper (Menu key), region, kill ring, undo and the line
  commands confirmed in the real window. Milestone 3 complete.
