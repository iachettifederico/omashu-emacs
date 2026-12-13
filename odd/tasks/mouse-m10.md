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
| T2 | S1, S5 | 4 workers + parent recorder fix: click/drag/double/triple, H-click | 5cd3ec4, 4b4ffbb |
| T3 | S2 | 3 workers: wheel scrolling, hscroll, bindable wheel; whole-frame C-wheel scale | 31d1909, f3db337 |
| T4 | S3 | worker: middle click (primary selection) and right click extend/kill | 897399f |
| T5 | S4 | workers + parent recorder fixes: dired click, candidates, mode-line/divider resize | 55a20c0, bb26715, 0fc22ee |
| T6 | S1-S5 | verify: 268 tests, independent verify + fixes, min/max sizes, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-12): "mouse integration". Offered four groups of Emacs default mouse behavior; user
  selected all four: "Click and drag", "Wheel scrolling", "Middle and right click", "Clicking on things".
  Emacs -Q defaults printed: mouse-wheel-scroll-amount (1 ((shift) . hscroll) ((meta)) ((control meta) .
  global-text-scale) ((control) . text-scale)), mouse-wheel-progressive-speed t,
  mouse-1-click-follows-link 450, mouse-drag-copy-region nil, select-enable-primary nil.
- L2: Recording route (5cd3ec4): emacs -nw -Q under script, xterm-mouse-mode on, menu bar off; raw SGR
  mouse bytes fed through unread-command-events from timers so input-decode-map decodes them with real
  timestamps (click counts, drags) on the top-level command loop; fresh buffers per case. 10 cases: click,
  past end of line, line-number gutter, other window, drag within/across lines/past bottom, double, triple,
  click deactivating a region. Limit: Emacs 31's xterm SGR decoder signals overflow-error on the C-M
  modifier sequence (backtrace in xterm-mouse--read-number-from-terminal), so mc/add-cursor-on-click
  cannot be recorded this way (fixtures/mouse-mc.cases.el kept, unrecorded); it will be ported from the mc
  source with direct tests.
- L3: T2 (4b4ffbb): Emacs-style mouse events (down/up/drag/double/triple, 500 ms, fuzz), bindable like
  keys incl. H-<mouse-1>; hit-testing pixel -> cell (renderer metrics) -> window/char position (gutter =
  line start, past end of line, mode line/minibuffer areas); mouse-set-point, drag region, select window,
  word/line selection, click deactivates the region; mc add-cursor-on-click toggles a fake cursor (direct
  tests). All 10 recordings replay through a strict setup interpreter. Suite exit 0; smoke 124.
- L4 (user, 2026-12-12): C-wheel text size: user chose "Whole frame" over per-buffer text-scale-adjust
  (deliberate divergence from Emacs: everything scales together, 1.2 per step). T3 status before this: wheel
  scrolling recorded (6 cases) and implemented; replay did not yet assert window-start; wheel bindings not
  dispatched; scale tracked but not drawn.
- L5: T3 (31d1909, f3db337): wheel scrolling recorded (6 cases; replay asserts window-start, hscroll and
  scale per window), S-wheel hscroll, wheel events bindable/overridable; C-wheel scales the whole frame
  (L4): one RenderMetrics source (font, line height, measured cell width, one-cell icons, rectangles, hit
  testing), rebuilt only when the factor changes; padding fixed. Suite exit 0; smoke 124.
- L6: T4 (897399f): right click recorded (4 cases): first click selects/extends only (no kill-ring copy;
  that needs mouse-drag-copy-region), a second click at the same position kills. The parent brief had
  wrongly said "copied"; the recording and the user's scope text agree. Middle click yanks PRIMARY at the
  click (terminal Emacs has no PRIMARY provider: direct tests with the in-memory backend). Wayland PRIMARY
  via wl-paste/wl-copy --primary (bounded, concurrent reads like the M6 clipboard); active regions published
  only after mouse region commands. Suite exit 0; smoke 124.
- L7: T5 (0fc22ee). Recordings: fixtures/mouse-targets (6, isolated runs via fixtures/record-mouse-isolated.sh: quick
  click on a dired name opens it in the OTHER window = mouse-2 via mouse-1-click-follows-link; slow/header
  click only sets point; mode-line and divider drags resize with minimums) and fixtures/mouse-candidates (8
  ivy cases: find-file click finishes or enters a directory, wheel moves the selection, outside clicks keep
  ivy active, switch-buffer click selects that buffer). Parent recorder fixes: per-case fresh Emacs;
  setq (not let) for timer-time state; a worker typo corrupting point<mark snapshots; privacy: candidate
  fixture first committed with absolute home paths (local only) — normalized at record time and the
  fix squashed into bb26715 before any push; branch history checked clean. Replay harness bug: get-buffer-create selected the buffer.
  Gap: no dedicated pixel tests for mode-line/divider/candidate hit areas (cell-level replays cover them;
  pixel->cell is shared and tested in T2/T3). Suite exit 0; smoke 124.
- L8: Independent verify (static; isolated copy blocked by tracked .claude/skills symlinks) found: drawn first row
  hit the second line (row origin off by one between drawing and input) and HiDPI input not converted to
  logical pixels; resize ignored nested minimums and could panic on small frames; divider drags lost the
  boundary after the first motion; S-wheel hscroll was state-only (not drawn or hit-tested); same-cell
  jitter counted as a drag. Fixed in 71e489e; 5 regression tests failed on the old code (parent-run RED),
  1 HiDPI test new API. Three existing tests encoded the off-by-one and were corrected with comments.
  Suite exit 0, clippy clean, smoke 124.
- L9 (user, 2026-12-12): "I made it very small and it crashed. We could limit the smallest size". Probe: editor
  logic survives tiny frames (0x0..10x2) but C-wheel down had no floor (factor 0.00009 after 50 steps: near-zero
  font and cell width) and a tiny non-zero window gives drawing negative areas. Fixed in 8bff960: C-wheel down
  stops at MIN_FONT_SIZE 8 px (5 steps below 20 px); the window has a minimum inner size (padding + 20 columns
  x 6 lines at the current metrics), updated when the scale changes. Suite exit 0, clippy clean, smoke 124.
- L10 (user, 2026-12-12): "now's better, but we should limit the biggest font as well because it can grow too
  much". Fixed in d9a71d2: C-wheel up stops at MAX_FONT_SIZE 72 px (7 steps above 20 px); the minimum window
  size grows with the font, so an unbounded font could also demand a window larger than the screen.
- L11 (user, 2026-12-12): "good". Milestone 10 closed; features.org: Multiple cursors DONE (click to add cursor).
- L12 (user, 2026-12-12): "middle click should work as linux does that it pastes the latest selected thing from anywhere. I don't know how that works, but I use it all the time". PRIMARY publication now covers keyboard-created active buffer regions: it is debounced for 200 ms through `next_deadline`/`tick`, with one background clipboard write after a stable burst and an immediate publish before `C-w` removes the selected text. `C-x h` and `H-e` participate. Mouse-completed regions continue to publish immediately at button release, as their selection is stable; middle click yanks PRIMARY, including text this editor just published.
- L13 (user, 2026-12-12): "I could paste into the new app, but not from it (using middle click)". Diagnosis: an
  active but EMPTY region (e.g. after C-SPC) was published as "", clearing the system PRIMARY, and unchanged
  regions were republished after every command (mouse motion included), so a running editor kept wiping
  other selections. Fixed in e392c81 like select-active-regions/use-region-p: only non-empty regions, only when
  the text changed (a new selection always publishes). Also wl-copy no longer inherits stdout/stderr (its
  long-lived server held launching terminals/test pipes open). Opt-in end-to-end Wayland test added
  (cargo test --test primary_selection -- --ignored); it needs no other editor instance running.
