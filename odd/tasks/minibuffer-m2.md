# Minibuffer and completion — milestone 2

Engine requirement "Minibuffer and completion framework" (features.org), ivy-style, plus the first
commands that use it. Builds on milestone 1 (odd/tasks/editor-core-m1.md). Branch: feat/minibuffer-m2.

## Specs

- S1: Minibuffer. The echo line becomes an editable prompt: typed keys edit the input (insert, DEL,
  C-a/C-e, C-f/C-b), RET submits, C-g aborts with "Quit" and returns to the previous state.
  Ruby can read input: `Editor.read_string(prompt)` and `Editor.completing_read(prompt, candidates)`.
- S2: "Ivy-style only" (user, L1): candidates shown in a compact list under the prompt, the selected
  candidate highlighted, at most ivy-height (10) lines. Recorded (ivy 0.15.1, fixtures/ivy-interaction.json):
  the prompt starts with ivy's default counter `%-4d ` = number of matches padded to 4 columns, e.g.
  `"9    Pick: "`, `"2    Pick: fi"`, `"0    Pick: zzz"`, `"3261 M-x "`. Candidates keep the order given.
  The counter format is configurable from Ruby; `"(%d/%d) "` gives `"(1/9) Pick: "` (recorded).
- S3: Ivy matching (ivy--regex-plus), recorded in fixtures/ivy-matching.json: space-separated terms
  must all appear, in order (`"fi fi"` matches find-file; `"file find"` matches nothing); terms are
  regexps (`"^s"`, `"e$"`, `"."`); an invalid regexp such as `"["` matches everything; `!` starts
  exclusion terms (`"!buf"`, `"f !other"` and `"f ! other"` exclude matches of the excluded terms);
  input with an uppercase letter is case-sensitive (`"Find"` matches nothing), otherwise case-insensitive.
  The engine must reproduce every case in that fixture.
- S4: Selection keys while completing (recorded): C-n/C-p and down/up move the selection; no
  wrap-around (C-p on the first and C-n on the last candidate stay put); RET accepts the selected
  candidate; RET with no matches returns the typed input (`"zzz"`); TAB completes the common part of
  the matches (`"fi"` -> `"find-file"`, `"describe-f"` -> `"describe-function"`); C-g aborts.
- S5: "M-x": run any command by name, builtin or Ruby (from init.rb), via completion.
- S6: "C-x C-f find file": open a file with path completion from the current buffer's directory.
  Several buffers can be open; a new path opens an empty buffer created on save. Recorded: prompt
  `"6    Find file: <dir>/"` (dir abbreviated with `~`); candidates `./`, `../`, then directories, then
  files, alphabetically (`"./" "../" "dir/" "alpha.txt" "beta.txt" "quit.txt"`); the first candidate
  selected; TAB or RET on a directory enters it; DEL on an empty input goes up one directory; RET on a
  non-existent name opens a new buffer for it. Open question for T7: the recorder showed the prompt
  without the directory after entering a subdirectory; re-record before relying on that display.
- S7: "C-x b switch buffer": switch between open buffers via completion. Recorded: prompt
  `"Switch to buffer (default <other-buffer>): "`; candidates in buffer-list order (most recently
  selected first); the initial selection is the default (the most recent buffer other than the current
  one, index 1), so RET right away switches back to the previous buffer.
- S8: "y/n prompt for quit", decided "Simple y/n only" (L10): C-x C-c with no modified file buffers
  quits at once. Otherwise ask once, in the minibuffer y/n prompt (T4):
  "Save modified buffers before quitting? (y or n) ". y saves every modified file buffer and quits; if
  any save fails, the error is echoed and the editor stays open. n quits without saving. C-g cancels
  quitting and echoes "Quit". Replaces the milestone-1 "press C-x C-c again" workaround.
  Deliberate divergence from Emacs 31 (per-buffer choice menu, then "Modified buffers exist; exit anyway?").

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, Engram mirror | |
| T2 | S2-S4, S6-S8 | worker + parent: oracle recordings in fixtures/, exact specs (S8 deferred to T7) | e18d5bd |
| T3 | S6, S7 | worker: buffer list, current buffer, rendering the current one | 591cd70 |
| T4 | S1, S8 | worker: minibuffer core, completion/y-n kinds, Fiber-based Ruby reads | ac02792 |
| T5 | S2-S4 | worker: ivy matching, selection state, TAB, counter (pure, oracle-tested) | 01cec84 |
| T6 | S2 | worker + parent fix: render minibuffer and candidate list | 3451af3 |
| T7 | S5-S7 | worker + parent test updates: M-x, C-x C-f, C-x b | 0a42e08 |
| T9 | S8 | inline: single y/n save question on quit | 737a290 |
| T8 | S1-S8 | independent verify + parent fixes; user hands-on check passed | a1d2407 |

## Log

- L1 (user, 2026-12-10): "minibuffer and completion is fine next". Answers:
  "Ivy-style only" for completion; scope "M-x, C-x C-f find file, C-x b switch buffer, y/n prompt for quit".
- L2: ivy is not installed in ~/.emacs.d/elpa (the user's git history has no ivy config either).
  For recordings, install ivy into a temporary package directory under /tmp; never touch ~/.emacs.d.
  (Revised: installed in the repo's gitignored .cache/ivy-elpa, version 0.15.1.)
- L3: T2 worker returned partial twice. Parent fixes: matching fixture regenerated with
  ivy--regex-plus + ivy--case-fold-p (ivy--filter outside a session uses ivy--regex); the interactive
  recorder ran every case in one Emacs (leaking quit prompts) and hardcoded ivy-count-format
  "[%d/%d] "; replaced by assets/record-interactive.sh (one fresh `emacs -nw` per case in `script`,
  pristine fixtures, per-case timeout). 16/20 cases recorded.
- L4: The 4 save-prompt cases timed out: Emacs 31 asks with a choice menu the recorder's key
  injection did not answer, and batch mode just signals Quit. Re-record S8 during T7 (longer delay
  before the first snapshot, wider frame to read the full prompt).
- L5: T2 done (e18d5bd): interactive recordings deterministic across two runs (0 diff lines outside
  run-directory paths); matching fixture reproduces byte-for-byte.
- L6: T3 (591cd70) and T5 (01cec84) verified by parent: 48/48 tests, clippy clean. T5 replays all 16 matching
  cases and the 7 ivy-read interaction cases from the fixtures. New dependencies: regex, serde_json (dev).
- L7: T4 (ac02792) verified by parent: 56/56 tests, clippy clean; mruby has Fiber. Ruby reads are
  synchronous in user code (Fiber.yield in Ruby, resumed from Rust). Parent fix: Emacs 31 default
  y-or-n-p (y-or-n-p-use-read-key nil) answers a wrong key with (minibuffer-message "Please answer y or n"):
  no period, shown as " [Please answer y or n]" after the input for 2 s while the question stays.
  T6 must render it that way. Known gap for T7: after C-g, a different error raised by the resumed
  Ruby command is dropped together with the expected Quit; Rust on_done callbacks get no &mut Editor yet.
- L8: T6 (3451af3) and T7 (0a42e08) verified by parent: 67/67 tests, clippy clean, window smoke test exit 124.
  Parent fixes: render windows candidates around the selection (a test fed 12 lines); updated
  milestone-1 tests that pinned old contracts: keys_core used M-x as its "undefined key" example (now
  M-q; M-x runs execute-extended-command), ruby_embedding now expects the new ("command", name) host
  call that lets M-x list Ruby commands. S6 deviation: after entering a subdirectory the prompt shows
  "Find file: <that dir>/" (not re-recorded; check by hand).
- L9: S8 recording failed twice: Emacs 31's save question is a choice menu ("Save file <path>?  > "
  with Yes, No, Skip This Buffer And Mark It Unmodified, View This Buffer, View This Buffer And Quit,
  View Changes In This Buffer, Save This But No More, Save All Buffers, No For All) that does not
  consume injected keys; source confirms the follow-up "Modified buffers exist; exit anyway? " via
  yes-or-no-p. Moved to T9, waiting for the user to choose the prompt style.
- L10 (user, 2026-12-10): chose "Simple y/n only" for the quit save question
  (offered: classic y/n keys, Emacs 31 menu, simple y/n only).
- L11: T9 (737a290): RED 5 failing quit tests, GREEN 71/71, clippy clean. Milestone-1 quit tests rewritten
  for the S8 decision (the press-again expectation is gone by request); failed save on y keeps the editor open.
- L12: Independent verify (gentle-ai-verify) could not run cargo (its isolated copy rejects the tracked
  .claude/skills symlinks); parent runs cover execution. Static findings fixed in a1d2407, test-first:
  S6 TAB on a unique directory now enters it in find-file only (plain completing_read TAB still only
  completes, as recorded for "describe-f"); S6 prompt abbreviates $HOME to "~" (whole components only);
  S2 `Editor.counter_format = "(%d/%d) "` from Ruby. Risk items: deps = regex + serde_json(dev) and
  transitives only; save path writes only modified file buffers, failed save keeps the editor open;
  milestone-1 test changes all trace to L8/L10/L11; no RefCell borrow across Ruby or callbacks.
  Known inherited limitation: Buffer::save syncs the directory after rename, so a reported failure can
  follow a completed rename. Result: 75/75 tests, clippy clean, smoke exit 124.
- L13 (user, 2026-12-10): "the cursor is not working right. If I hit space several times, the cursor
  moves faster than the space". Cause: render.rs placed the cursor at column * FONT_SIZE * 0.6 (12 px)
  while Inconsolata's advance is 0.5 em (10 px), so it drifted 2 px per character (any character,
  most visible with spaces). Fixed in c2aa5e9: cell width measured by shaping text; RED reproduced the
  report (glyph at 10 px vs cursor at 12 px), GREEN 77/77. The candidate highlight bar used the same guess.
- L14 (user, 2026-12-10, screenshot): "the minibuffer is not where it should be". Two causes, fixed in
  ac65c1d test-first: (1) render.rs appended the minibuffer rows right after the visible buffer lines, so a
  short buffer pulled it up while cursor and highlight used the bottom rows; compose_screen_lines now
  pads the buffer area to its full height. Earlier layout tests checked the bottom rows alone, never the
  composed screen. (2) find-file joined "./" and "../" literally ("/tmp/omashu-emacs-try/./../../../././dev/");
  normalize_directory resolves them like expand-file-name ("/dev/"). 81/81, clippy clean, smoke 124.
- L15 (user, 2026-12-10, screenshot): "now I see the highlighted row, but a highlight right below".
  Cause: highlight and cursor are drawn with full-block glyphs taller than LINE_HEIGHT, so they bled
  into the next row. Fixed in bfffeaf: each is clipped to its cell (cell_clip_rect). 83/83, smoke 124.
  Follow-up worth doing later: draw backgrounds and the cursor as real rectangles (quad pipeline)
  instead of glyphs; needed anyway for region highlighting and multiple cursors.
- L16 (user, 2026-12-10): "yies" — the highlight is limited to the selected row and the checklist
  (M-x, C-x C-f, C-x b, quit question) works. Milestone 2 complete.
