# Editing essentials — milestone 9

Electric pairs, expand region and multiple cursors (features.org), recorded from the user's Emacs.
Builds on main (M1-M8). Branch: feat/editing-essentials-m9.

## Specs

- S1: Electric pairs. features.org: "auto-insert matching delimiters, keep them balanced." Config
  (§ Auto close parenthesis): `(use-package elec-pair :ensure nil :hook (after-init . electric-pair-mode)
  ... (setq electric-pair-preserve-balance t))`. Behavior per major mode (text, Ruby, Rust, JSON...) is
  recorded from real Emacs: inserting an opener inserts the closer, typing the closer skips over it,
  DEL between an empty pair deletes both, quotes, the region wrapped by an opener, and balance
  preservation.
- S2: Expand region. features.org: "grow selection semantically (word -> expression -> block -> defun)
  or shrink it." Keys: "=H-e= expand; =H-E= contract." Config: `(expand-region-fast-keys-enabled nil)`.
  Expansion steps per language recorded from real Emacs (expand-region's per-mode expansions).
- S3: Multiple cursors. features.org: "simultaneous editing at several points." Keys: "=C-c a= mark all
  like this; =C-c C-a= / =C-M-<return>= edit lines; =H-.= mark next; =H-,= mark previous; =H->= skip to
  next; =H-<mouse-1>= (also raw =C-M-s-<mouse-1>=) add cursor at click." Editing commands (self-insert,
  DEL, C-d, movement, C-k, yank, kill-region...) apply at every cursor as recorded from real Emacs;
  C-g / RET leave multiple-cursors mode as in the user's Emacs.
- S4: Rendering: extra cursors and their regions are drawn; line numbers, hl-line and the cell grid
  keep working (milestone 7 S7, milestone 5 S5).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S1 | worker + parent review: electric pairs (recordings first) | b1780bd, bb8e76e |
| T3 | S2 | worker: expand region (recordings first) | |
| T4 | S3, S4 | worker: multiple cursors (recordings first) | |
| T5 | S1-S4 | verify: tests, independent verify, user hands-on check | |

## Log

- L1 (user, 2026-12-11): "no, let's move to something else, what else do we have open?" Offered
  milestones; user chose "Editing essentials (Recommended)": electric pairs, expand region and multiple
  cursors. Note: `H-.` is mc/mark-next-like-this globally; in dired `.` (not `H-.`) toggles omit since
  milestone 7 L26, so there is no conflict.
- L2: T2 electric pairs (bb8e76e). 36 batch recordings (fundamental, text, ruby, js-json: openers, closer
  skip, empty-pair DEL, region wrap, quotes per mode, RET between braces, preserve-balance) and 9
  interactive undo recordings (each pair insertion, region wrap, empty-pair DEL and brace newline is one
  undo step). Parent review rejected the first balance check (current line only: "foo(\n  bar|)" typing
  "(" must pair); now a lexical scan across lines skipping strings/comments, bounded to 64 KiB each side
  (Emacs scans the whole buffer; known limit). Buffers now get Emacs major-mode names from their file
  extension (ruby-mode, js-json-mode, ...). Interactive recorder defect fixed in b1780bd: its snapshot
  bookkeeping set deactivate-mark, dropping the user's region (batch execute-kbd-macro proved Emacs wraps
  "(word)"); all five existing interactive fixture sets re-recorded byte-identical. Suite exit 0, 219
  passed, 2 ignored; smoke 124.
