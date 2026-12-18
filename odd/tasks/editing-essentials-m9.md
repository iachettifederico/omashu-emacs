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
- S5: Granular expand region (user, L7), a deliberate divergence from expand-region: "I'd like it to be more
  granular and I'd expect not to have to repeat H-e to highlight the same piece of content." Each H-e selects
  the next larger syntactic unit containing the selection (tree-sitter syntax tree), also stopping at inner
  units (string content, `#{...}` interpolation, a body without its delimiters) and at the current line
  without indentation; a step never selects the same range twice. User examples on demo.rb (verbatim in L7):
  line 9 on `title`: `title` -> `@title = title` -> method content -> entire method; line 14 on `upcase`:
  `upcase` -> `title.upcase` -> `#{title.upcase}` -> string content -> entire string -> entire line without
  indentation -> (method content, same range, skipped) -> entire method. Scope (user choice): all
  tree-sitter languages; buffers without a grammar keep the recorded Emacs behavior (S2).
- S4: Rendering: extra cursors and their regions are drawn; line numbers, hl-line and the cell grid
  keep working (milestone 7 S7, milestone 5 S5).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S1 | worker + parent review: electric pairs (recordings first) | b1780bd, bb8e76e |
| T3 | S2 | 3 workers + parent review: expand region (recordings first) | a0a7ea9 |
| T4a | S3 | 6 workers + parent diagnosis: multiple cursors engine | e234049, 0c1607b |
| T4b | S4 | worker: draw fake cursors and regions | b0ef7dd |
| T6 | S3 | inline: C-M-s-<Upper> -> H-<Upper>, C-<right>/C-<left> by word (L7) | 63afe25 |
| T7 | S5 | worker: granular expand region on the syntax tree (L7) | a318b18 |
| T5 | S1-S5 | verify: 243 tests, independent verify + fixes, user hands-on check passed | done |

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
- L3: T3 expand region (a0a7ea9). 25 real-Emacs recordings (fundamental/text, ruby, js-json; Rust skipped:
  rust-mode unavailable in emacs -Q) via fixtures/record-expand-region.el (F5/F6 bound to
  er/expand-region / er/contract-region, execute-kbd-macro; last-command history reset verified and
  recorded). Parent rejected the first implementation: char-index slicing of &str (panics on non-ASCII),
  byte/char offset mixing, Ruby blocks only for lines starting with class/def/do, whole-buffer copies per
  press, minified code. Rewrite: rope char indices, scans bounded to 64 KiB around point, shared lexical
  scanner from electric.rs, Ruby blocks ported from ruby-mode-expansions (do/class/module/def/if/unless/
  while/until/case/begin, brace blocks). 9 added recordings (non-ASCII, do at line end, nested
  module/class/def, if, JSON) were RED against the rejected code. 20 expansions in 1 MiB Ruby: 183 ms.
  A worker's rustfmt run on three files was reverted (1,431 -> 82 inserted lines; formatted-equivalence
  check empty). Suite exit 0, 221 passed, 2 ignored; smoke 124.
- L4: T4a multiple cursors engine (0c1607b; recordings e234049). 21 real-Emacs cases (fixtures/record-multiple-cursors.el,
  batch execute-kbd-macro, F5-F9 mapped to the Hyper commands, package copy in .cache/mc-elpa so workers stay
  in the repo). Engine ported from mc's design: fake cursors per buffer hold Buffer markers (adjusted inside
  insert/delete) plus their own kill ring; each command runs at the real cursor, then at each fake cursor by
  swapping its state in and running the same command through dispatch; mc's ignore-errors (a failing fake
  cursor is dropped, its message swallowed); run-once list; one undo step. Parent diagnoses: edit-lines uses
  the mark's column (mc starts at the mark); C-d is delete-char (ignores the region, "End of buffer" at end;
  it was unbound before); newline deletes trailing horizontal whitespace before point (electric-indent-mode,
  also single cursor); fake cursors at equal positions compared sorted (overlay order is not semantic).
  Wrong parent diagnosis corrected: yank's "Mark set" is real; execute-kbd-macro suppresses push-mark's
  message, so the recorder now reproduces it (24 message-only fixture changes). Follow-up: check the other
  execute-kbd-macro recorders (expand-region) for the same artifact if they ever compare messages.
  Perf: 100 cursors in 1 MiB, 20 keystrokes 1.48 s (< 2 s). Suite exit 0, 225 passed, 2 ignored; smoke 124.
- L5: T4b (b0ef7dd): visible fake cursors drawn with mc/cursor-face (recorded inverse-video, embedded via
  include_str like theme.json), incl. end of line; active fake regions with the region face, clipped and
  offset by the line-number gutter; O(visible cursors). 5 layout tests. NOT done: H-<mouse-1> /
  C-M-s-<mouse-1> add-cursor-on-click (the GUI has no click-to-buffer-position plumbing yet).
  Suite exit 0, 230 passed, 2 ignored; smoke 124.
- L6: Independent verify (static; isolated copy blocked by tracked .claude/skills symlinks) found: read-only
  opener panic at point 0; undo/redo insertions skipped marker adjustment; marker slots never reused and
  orphaned on exit; symmetric quote closer inserted instead of skipping; Ruby block detection fooled by
  strings, object.class and modifier if/unless; execute-extended-command missing from the run-once list;
  RET vs <return> (mc binds <return>; terminal recordings sent RET). Fixed in 7f31d5d, each with a failing-first
  test; new Emacs recordings for quote skipping, Ruby false openers and <return> (existing recordings
  unchanged). The M-x recording was a batch-macro artifact (no minibuffer interaction mid-macro): removed,
  covered by a direct test. GUI Return now sends <return> and falls back to RET when no <return> binding is
  active, like Emacs's function-key translation. Suite exit 0, 237 passed, 2 ignored; smoke 124.
- L7 (user, 2026-12-12, hands-on check): "C-M-s- should be translated to H-" (screenshot: "C-M-s-E is
  undefined"); "C-<right> and C-<left> should jump by word"; "Expand region almost almost works as I expect,
  but, for example in the /tmp/omashu-emacs-try/demo.rb file if I position myself on line 9 over the `title`
  local and hit H-e it highlights `title`, but if I press it again it highlight the entire method. I'd expect
  to first highlight `title`, then `@title = title` then the method content and then the entire method.
  On line 14, if I stand over `upcase` (the method call) first it higlights `upcase`, then `title.upcase`,
  then the string content then the string and then the entire method, i'd expect `upcase` -> `title.upcase`
  -> `#{title.upcase}` then the string content then the entire string then the entire line (without the
  indentation spaces, then the method content (in this case that's the entire method's content, so we're
  there (no extra highlighting, so the H-e in this case shouldn't be needed) and then the entire method
  In other words, I'd like it to be more granular and I'd expect not to have to repeat H-e to highlight the
  same piece of content." Parent restated the rule (S5); user chose "All highlighted languages". Fixed
  inline in 63afe25: uppercase letters with C-M-s- translate to H-<Upper> (Shift consumed by the
  character), C-<right>/C-<left> bound to forward-word/backward-word. 240 passed.
- L8: T7 (a318b18): grammar buffers expand to the smallest strictly larger candidate among named
  tree-sitter ancestors, delimited inner content ("...", (...), [...], {...}, #{...}, bodies) and the current
  statement line without indentation; equal ranges never repeat. User examples (demo.rb lines 9 and 14)
  are tests, plus Rust and JSON sequences. 18 ruby/js-json Emacs recordings kept with :diverge "user L7:
  granular syntax-tree expansion"; text/fundamental recordings still compared. Full suite exit 0; smoke 124.
- L9 (user, 2026-12-12): "it works as I asked, one more thing, in a trailing if/unless/etc if I'm higlighting
  the full condition, the next expansion should be the keyword instead of the entire line. It might be useful
  if I want to remove the entire condition". Done in 28151bc: tree-sitter *_modifier nodes offer the clause from
  the keyword through the end (`if number.positive?`), before the line. Suite exit 0.
- L10 (user, 2026-12-12): "perfect, yes, you can cmp". Milestone 9 closed; features.org: Electric pairs and
  Expand region DONE, Multiple cursors IN-PROGRESS (mouse add-cursor-on-click remains).
