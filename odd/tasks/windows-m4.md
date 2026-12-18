# Windows and splits — milestone 4

Engine requirement "Windows, splits and layout history" (features.org) plus the user's window
config (~/.emacs.d/Readme.org § Windows). Builds on main (M1-M3). Branch: feat/windows-m4.
Porting method: port-from-emacs (recordings in fixtures/, replayed through tests/support/oracle.rs).

## Specs

- S1: Window tree. The frame is split into windows; each window shows a buffer and keeps its own
  point and scroll position (two windows on the same buffer move independently, like Emacs).
  Core keys: C-x 2 split-window-below, C-x 3 split-window-right, C-x 0 delete-window,
  C-x 1 delete-other-windows, C-x o other-window. Edge cases and messages from recordings
  (e.g. deleting the only window).
- S2: windmove on the user's keys: "H-<left> windmove-left, H-<right> windmove-right,
  H-<up> windmove-up, H-<down> windmove-down". Behavior at the frame edge (message) from recordings.
- S3: "H-w balance-windows": equal sizes as Emacs computes them, from recordings.
- S4: "(winner-mode 1)": winner-undo / winner-redo on Emacs's default keys C-c <left> / C-c <right>,
  restoring earlier window layouts; messages from recordings.
- S5: Split side by side by default: "(setq split-height-threshold nil) (setq split-width-threshold 0)".
  Commands that show a buffer in another window (C-x 4 b, C-x 4 f) split side by side, as recorded,
  including from an already split frame: the selected window is split again (no reuse), so two
  windows become three, then four. Decided "Keep Emacs behavior" (L3).
- S6: Rendering: windows drawn with a separator; each window has a mode line (buffer name, modified
  flag, line number) that marks the selected window; the minibuffer and echo area stay at the frame
  bottom. Mode line content is a minimal subset of Emacs's default, not a port of it (decided L2).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S1-S5 | worker: window recordings with layout snapshots | 3a2965f |
| T3 | S1, S5 | 2 workers: window tree, commands, windows.json replay | 9fc69db |
| T4 | S2-S4 | worker: windmove, balance-windows, winner, window_layout(columns, lines) | 921bc02 |
| T5 | S6 | worker + parent test: render windows, mode lines, rectangles | ebd8f36 |
| T7 | S1, S3 | inline: fixes from hands-on check (L7) | cf600d4 |
| T6 | S1-S6 | verify: 117 tests, 13 window recordings replayed, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-11): "yes and also create a gh private repo and push" — to: "Do you want to merge
  the three branches into main first, then start windows and splits?" Merge and push done (main at
  32308eb, github.com/iachettifederico/omashu-emacs, private).
- L2: Parent scope decisions: a minimal per-window mode line is a prerequisite (the editor has none;
  windows are unusable without knowing which is selected). Its exact content is a simple subset, not a
  recorded port of Emacs's mode-line-format; to be refined later with the UI features.
- L3 (user, 2026-12-11): chose "Keep Emacs behavior" for C-x 4 b / C-x 4 f on an already split frame
  (offered: reuse the other window, keep Emacs behavior, split only if wide enough). T2 recordings
  (fixtures/windows, 10 cases, 80x24 frame, deterministic; ivy and undo recordings byte-identical after
  the recorder change) are therefore the spec as recorded. Exact strings: "Attempt to delete minibuffer
  or sole ordinary window", "No window up from selected window", "Winner undo (1 / 3)",
  "Winner undid undo", "No further window configuration undo information".
- L4: T3 (9fc69db) took three worker rounds: two partials skipped the fixture replay; a narrow
  "replay first" relaunch built it and it exposed a real bug (12/12 instead of Emacs's 12/11 split).
  6 window cases replay exactly; 4 skipped with reason "T4". The M-x counter test now computes the
  command count from Editor::builtin_command_names() instead of a literal. 107/107 tests.
  Known test risk: the window replay changes the process working directory (one test uses it).
- L5: T4 (921bc02): 10/10 window recordings replay, 0 skipped; 109/109 tests. Layout stored as ratios;
  Editor::window_layout(columns, lines) for any frame size; new splits refused below 10 columns / 4 lines.
- L6: T5 (ebd8f36): pure layout_frame_windows + 6 layout tests; mode line " <name>  <**|-->  L<n>";
  one-column dividers; filled cursor in the selected window, hollow box in the others; mode-line
  backgrounds, dividers, cursors and the candidate highlight are rectangles (glyph clipping retired).
  The retired clipping tests guarded M2 L15 (highlight bleed); parent added cell_rect + a test so that
  guard still exists. 114/114 tests, smoke 124. Needs the user's eyes: divider/mode-line look.
- L7 (user, 2026-12-11): "H-w is mostly working, but it's not making all the cols/rows of windows
  perfectly spaced. I'd like to be able to split the windows more, I could make only 3 splits with a
  pretty big window (frame)". Hypotheses: (1) balance-windows balances each split 50/50 instead of
  giving every window in a row/column the same size (nested same-direction splits were never
  recorded); (2) the minimum-size check for new splits uses the fixed 80x24 recording frame
  (80 -> 40 -> 20 -> 10 columns = 3 splits) instead of the real frame size. Added T7.
- L8: T7 (cf600d4), both L7 hypotheses confirmed. (1) Recorded 3 new balance cases (old 10 re-recorded
  byte-identical): Emacs gives every window of a same-direction combination an equal share (3 columns
  -> 27/27/26) and counts a nested other-direction split as one (the grid stays 40/40, 12/11, 20/20).
  balance_node weighted by all leaves (grid right column got 3/4); now axis_weight. RED: the old code
  failed the recorded grid case. (2) split, balance and windmove used the fixed 80x24 frame; the
  renderer now reports the real size via Editor::set_frame_size (default 80x24 keeps the replays).
  Also: windmove copied the whole buffer to find point's line/column; now uses Buffer::point().
  The replay test counts cases from the fixture instead of a literal. 117/117 tests, smoke 124.
  Known gap: windmove uses point's buffer line, not its screen line in a scrolled window.
- L9 (user, 2026-12-11): "now's better", then "fully fixed" — windows, spacing, splits, windmove, winner
  and mode lines confirmed in the real window. Milestone 4 complete.
