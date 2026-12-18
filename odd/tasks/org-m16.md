# M16 Org

Ports the user's `§ org-mode` config (`~/.emacs.d/Readme.org:941-1061`) to the editor. The editor has no Org mode
yet, so the base mode is built first, limited to what the five TODO entries need. Recordings from real Emacs with the
user's elpa are the oracle. Clocking and export to other file types are MAYBE: out of scope.

## Specs

- S1 Base Org mode (prerequisite of every entry): `.org` files open in org-mode; headings, TODO keywords, emphasis,
  links, lists and blocks get the doom-one faces (`doom-themes-org-config`, Readme.org:106-113); TAB / S-TAB cycle
  folding as Org's defaults do; `C-c C-c` on a src block evaluates it (S4).
- S2 Block templates (features.org): "shortcuts for src, quote, verse, comment, example, export and center blocks."
  Exact alist (Readme.org:943-963): `-` src, `q` quote, `v` verse, `r` src ruby, `l` src emacs-lisp, `s` src sh,
  `C` comment, `e` example, `h` export html, `a` export ascii, `c` center, `E` export. Interaction as Org's
  `C-c C-,` (org-insert-structure-template) records it.
- S3 Org eye candy: `org-modern` with its defaults, hooked on org-mode (Readme.org:981-987).
- S4 Org Babel (features.org): "native fontification in src blocks; execute Ruby, Emacs Lisp, Org and Mermaid (via
  =mmdc=). Mermaid runs without confirmation; others ask." Confirm function: `(not (member lang '("mermaid")))`.
- S5 Shot macros (features.org): "renumber ={{{shot(N)}}}= macros in order; insert a new one and renumber." Logic of
  `fiachetti/populate-org-shots` / `fiachetti/insert-and-populate-org-shots` (Readme.org:1007-1036).
- S6 HTML export highlighting: `htmlize` (Readme.org:1038-1042), i.e. Org's HTML export (`C-c C-e h h`) colors src
  blocks with htmlize's output.

## Tasks

- T1 S1, S2, S5 oracle: Org core (faces, folding cycles), templates, shot macros. Recording-only worker.
- T2 S1 base Org mode + S2 templates + S5 shot macros, against T1. Worker.
- T3 S3, S4, S6 oracle: org-modern display, babel per language (results, confirm prompt, fake mmdc), HTML export.
- T4 S3 org-modern rendering. Worker.
- T5 S4 Babel. Worker.
- T6 S6 HTML export + htmlize. Worker.
- T8 Engine entry "Major/minor modes and hooks" (IN-PROGRESS in features.org): finish it. File-type -> mode selection
  for .org; a Ruby API to toggle global minor modes over the existing native ones (electric-pair, show-paren,
  indent-bars, which-key, auto-revert, ...); an after_init hook; :around advice on commands (Editor.advise),
  the mechanism the user's config uses (e.g. the rspec-runner advice). Worker, after T2.
- T7 Verify, features.org, HANDOFF, push (after T8).

## Log

- L1 (user, 2026-12-17): "finish everything! don't ask me, just finish every single feature marked for implementing.
  Ignore the maybes and the dropped ones"
- L2 (parent): No Org mode exists (explore handoff); the base mode is scoped to what S2-S6 depend on. No per-face
  height or variable pitch in the renderer; the user's config sets none for Org, so none is added.
- L3 (parent): `mmdc` is not installed on this machine. Babel's mermaid path is tested with a fake `mmdc`; tell the
  user to install mermaid-cli for real diagrams. Recordings use the user's elpa (org-modern, ob-mermaid, htmlize).
- L4 (parent): the T3 recording shows ob-org execution failing with "Wrong type argument: consp, nil" in batch, likely
  a recorder-environment artifact (M14 L15: fallback artifacts do not set behavior). T5 re-records the org-block case
  with a fixed recorder before implementing it; the other babel, org-modern and export cases stand.
- L5 (parent): re-recorded properly (org-babel-execute-src-block with point in the body), ob-org still fails with
  "Wrong type argument: consp, nil" in this Org version, so it is real but useless. The user lists Org as an
  executable language, so the editor follows ob-org's documented defaults (org-babel-default-header-args:org =
  :results "raw silent"): the value is the block body, shown in the echo area, nothing inserted.
- L6 (parent): batch htmlize has no colors (bold/italic only). The recording fixes the HTML structure; span colors
  come from the editor's doom-one faces, as a GUI export would produce them (`color: #rrggbb;` before the weight).
- L7 (T1 oracle): `<s TAB` does not expand under the user's config (org-tempo not loaded), so the editor does not add
  it; templates come from `C-c C-,` (org-insert-structure-template). Startup visibility is showeverything; TAB cycles
  FOLDED -> CHILDREN -> SUBTREE, S-TAB OVERVIEW -> CONTENTS -> SHOW ALL, as recorded.
- L8 (T1 oracle): faces recorded (93 runs). Frameless batch resolves inherited org faces as unspecified-fg, so the
  recording keeps the face NAMES per run plus the doom-one palette; the editor maps names to doom-one colors through
  src/theme.rs (same approach as L6).
- L9 (parent): "Major/minor modes and hooks" is IN-PROGRESS in features.org (remaining: global minor modes and
  advice/overrides), so it is in scope (L1). Added as T8 here because Org needs the same mode/hook machinery.
- L10 (T2, independent verify of hidden text): the first cut projected rows without a display<->source map (lost
  cursor/region after links, wrong mouse hits on wrapped rows), let word motion and deletions leave point inside
  hidden markup, and undo skipped range maintenance. Redesign: per-row column->source maps (none for plain buffers, so
  their render path is unchanged), one post-command point normalization, and Org ranges recomputed after every
  mutation including undo.
- L11 (T2, re-verify): partial. The remaining gaps share one cause: consumers computing geometry from raw text while
  rendering uses projected text. Required design: one display-line builder (projected text, scalar->source map, cell
  columns) used by render, cursor/region/fake cursors, mouse, scrolling, visual motion and the row index; a
  window-level fast path that is the pre-change code when a buffer has no ranges; point normalization only at the
  command boundary (set_point no longer snaps); incremental per-edit Org range updates.
- L12 (parent, after the final hidden-text review): L11's "structurally the pre-change code" for plain buffers is
  relaxed to: behavior identical and no per-redraw/per-keystroke ALLOCATIONS or line scans; empty-range checks are
  acceptable. Remaining blockers are fixed before folding: multi-line undo/redo range refresh, upward scrolling and
  needless top-reset in the projected scroll branch, mouse on long hidden targets, visual-motion goal column,
  row_source_map allocations for plain buffers, corfu acceptance normalization. Org links stay line-local (Org's
  own link syntax may not span lines in practice).
- L13 (a3 folding): in org buffers <backtab> (S-TAB) runs org-global-cycle, because org-mode-map binds it
  (org-shifttab) and a major-mode map beats the user's global yas <backtab>, exactly as in their Emacs; snippets
  expand there via C-<tab>. An ACTIVE snippet field still wins TAB (yas-keymap is an overlay map), and org-cycle off
  headings dispatches the ordinary indent-for-tab-command so the snippet/corfu chain keeps working.
- L14 (T2b, corrected by L17/L18): C-u is now Emacs's universal-argument (C-u multiplies by 4, digits after it set the
  number), read by Ruby commands through Editor.prefix_argument (the shot macros' numeric ARG). Commands that ignore
  the prefix are unchanged. The user's config does not rebind C-u.
- L15 (T4): org-modern-mode is a buffer-local minor mode (M-x org-modern-mode), enabled by an :org_mode hook in
  Ruby (the user's (org-mode . org-modern-mode)). The S1 replays turn it off because the core oracle was recorded
  without it. All 112 recorded org-modern runs replay; renderer approximations: :box borders drawn as their recorded
  colors without a border, and (space :align-to) stretches as plain spaces.
- L16 (parent, T6 review): the HTML recording captured the machine owner's full name as the default author
  (batch user-full-name), and it was pushed with M15 (origin/main, private repo whose URL already holds the name).
  The push scan missed it: it was case-sensitive and dropped whole lines containing fiachetti/. Fixed forward:
  "Recorded Author" placeholder in fixture/test/export constant, recorder sets user-full-name, the scan is now
  case-insensitive and strips only the fiachetti/ token. History rewrite of main needs a force-push: offered to the
  user, not done. Also: production export no longer embeds the 420 KB fixture (const head/CSS).
- L17 (T7 closing verify): not ready to push. P1 advice double-mirrors multiple cursors; P2 early-return commands
  bypass advice; removing the last advice breaks native commands; electric-pair gate ignored with multiple cursors;
  Org face mapping overwrote SHARED theme faces (builtin/constant/string) so plain Ruby buffers changed color; L14 was
  wrong (C-u C-h B already existed) and C-u interception swallowed user C-u sequences and left a stale prefix after
  self-insert. All sent to one fix run. Init loading before the startup file matches Emacs and stays.
- L18 (closing fixes): shared theme faces restored to fixtures/theme.json (Org replays compare face names);
  advised native commands mirror multiple cursors once; removing the last advice unregisters it; electric-pair gate
  covers multiple cursors; C-u is the keymap command universal-argument (user C-u bindings and C-u C-h B work, the
  prefix clears after every command); early-return commands honor advice.
- L19 (re-verify of L18): advised early-return commands lost their original, and C-u multiplied once per fake
  cursor; both sent back. A user binding on `C-u 2` stays shadowed: in Emacs, digits after C-u belong to
  universal-argument-map, so that is the faithful behavior.
