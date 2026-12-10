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
    "one\n◆two\nthr▮ee\nfour" -> "one\nfour\n◆two\nthree▮" (features.org, :diverge).
  - H-d: fiachetti/duplicate-line (kill ring untouched, point at the same column in the copy).
  - H--: kill-whole-line. H-j: (join-line -1) (join with the next line). H-l: sort-lines.
  - C-<return>: fiachetti/open-line-below. C-S-<return>: fiachetti/open-line-above.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S3-S5 | record oracle cases with capture.el / record-interactive.sh | |
| T3 | S1 | inline: Hyper translation in Editor::handle_key (front-end independent) | 8c4c268 |
| T4 | S2 | mark, region, delete-selection, rectangle highlight | |
| T5 | S3 | kill ring commands | |
| T6 | S4 | undo-tree core | |
| T7 | S5 | Ruby buffer API + line commands in Ruby | |
| T8 | S1-S5 | verify: tests, recordings replayed, user hands-on check | |

## Log

- L1 (user, 2026-12-10): "yes" — to: "Do you want the editing basics next (Hyper key, undo, your line
  commands), or would you rather start with windows and splits?" (read as the recommended option).
- L2: Prerequisites added by the parent because the requested commands need them: mark/region (move
  region, sort-lines), kill ring (kill-whole-line). Deferred to keep the milestone reviewable: system
  clipboard, undo persistence, undo-tree visualizer, M-y.
