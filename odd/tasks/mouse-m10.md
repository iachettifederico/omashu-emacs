# Mouse integration — milestone 10

Emacs's default mouse behavior in the GUI (the user's config only adds mc/add-cursor-on-click).
Builds on main (M1-M9). Branch: feat/mouse-m10.

## Specs

- S1: Click and drag. User scope (L1): "Click moves point and selects the window; drag selects;
  double-click a word, triple-click a line; H-click adds a cursor." Emacs defaults: mouse-1 sets point and
  selects the clicked window; drag-mouse-1 sets the region (mouse-drag-copy-region nil: no kill-ring copy);
  double-mouse-1 selects a word, triple-mouse-1 a line; the user's config binds H-<mouse-1> and
  C-M-s-<mouse-1> to mc/add-cursor-on-click (feature from milestone 9 S3).
- S2: Wheel. User scope: "The wheel scrolls the window under the mouse; C-wheel changes text size."
  Emacs default mouse-wheel-scroll-amount = (1 ((shift) . hscroll) ((meta)) ((control meta) .
  global-text-scale) ((control) . text-scale)), mouse-wheel-progressive-speed t.
- S3: Middle and right click. User scope: "Middle click pastes the primary selection at the click; right
  click extends the region, and a second right click kills it." (mouse-yank-primary; mouse-save-then-kill;
  select-enable-primary nil by default.)
- S4: Clicking on things. User scope: "Dired file names open on click, minibuffer candidates are
  selectable, and dragging the mode line or window dividers resizes windows." (mouse-1-click-follows-link
  450.)
- S5: Behavior recorded from real Emacs where a recording route exists (emacs -nw with xterm-mouse-mode
  or synthesized mouse events); pixel-to-position mapping follows the renderer's layout (line-number
  gutter, icons, windows, mode lines).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S1, S5 | worker: mouse events, hit-testing, click/drag/double/triple, H-click (recordings first) | |
| T3 | S2 | worker: wheel scrolling and C-wheel text scale | |
| T4 | S3 | worker: middle click (primary selection) and right click extend/kill | |
| T5 | S4 | worker: dired click, minibuffer candidates, mode line/divider drag resize | |
| T6 | S1-S5 | verify: tests, independent verify, user hands-on check | |

## Log

- L1 (user, 2026-12-12): "mouse integration". Offered four groups of Emacs default mouse behavior; user
  selected all four: "Click and drag", "Wheel scrolling", "Middle and right click", "Clicking on things".
  Emacs -Q defaults printed: mouse-wheel-scroll-amount (1 ((shift) . hscroll) ((meta)) ((control meta) .
  global-text-scale) ((control) . text-scale)), mouse-wheel-progressive-speed t,
  mouse-1-click-follows-link 450, mouse-drag-copy-region nil, select-enable-primary nil.
