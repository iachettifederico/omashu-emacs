# Milestone 12: files and buffers

Port the user's files-and-buffers configuration (plus indentation defaults and word wrap) from
`~/.emacs.d/Readme.org`, with real Emacs as the oracle (port-from-emacs). Branch `feat/files-buffers-m12`.
Editor data lives in `~/.omashu-emacs` (L2); `~/.emacs.d` stays read-only.

## Specs

- S1: Save buffer. features.org: "Keys: =H-s=." Readme.org: `(global-set-key (kbd "H-s") 'save-buffer)`.
  Already bound (src/keys.rs H-s → save-buffer); verify and mark DONE.
- S2: File commands. features.org: "Keys (prefix =H-D=): =d= delete file + buffer (confirm); =r= rename file +
  buffer (VC-aware); =p= copy full path; =n= copy file name; =m= chmod." Readme.org § File commands, verbatim:
  - `fiachetti/delete-file-and-buffer`: when the buffer visits an existing file and
    `(yes-or-no-p (format "Really delete '%s'?" filename))`, `(delete-file filename)`, `(kill-current-buffer)`,
    `(message "Deleted %s" filename)`.
  - `fiachetti/rename-current-file`: `(read-file-name "Rename to: " old-name)`; `(if (vc-backend old-name)
    (vc-rename-file old-name new-name) (rename-file old-name new-name 1) (set-visited-file-name new-name t t))`;
    `(message "Renamed to %s" new-name)`.
  - `fiachetti/copy-file-path`: `(or (buffer-file-name) default-directory)`, `kill-new`, `(message "Copied: %s" path)`.
  - `fiachetti/copy-file-name`: `(file-name-nondirectory (or (buffer-file-name) ""))`, `kill-new`,
    `(message "Copied: %s" name)`.
  - `fiachetti/change-file-mode`: `(read-string (format "chmod (was %s): " current-mode))` with the symbolic
    current mode; "Relative specs like \"u+x\" are applied on top of the current modes."; `(message "Changed
    mode to %s for %s" new-mode file)`.
  kill-new reaches the system clipboard as in the user's Emacs. Prompts that complete (read-file-name) use the
  editor's Ivy minibuffer (AGENTS.md completion rule).
- S3: Create parent directories. features.org: "visiting a path whose directory doesn't exist creates it."
  Readme.org: "When visiting a file whose parent directory does not exist, automatically create the directory
  first. This allows opening paths like =foo/bar/baz.rb= without manually creating intermediate directories."
  (`fiachetti/make-parent-directory` on `find-file-not-found-functions`, `(make-directory parent t)`).
- S4: Backups. features.org: "versioned backups in =~/.emacs.d/backup-files=, by copying; keep 6 newest and 2
  oldest." Readme.org: `backup-directory-alist` `(("." . "~/.emacs.d/backup-files"))`, `backup-by-copying t`,
  `delete-old-versions t`, `kept-new-versions 6`, `kept-old-versions 2`, `version-control t`.
  Directory per L2: `~/.omashu-emacs/backup-files` (Emacs's backup file naming and numbering, recorded).
- S5: Auto-revert. features.org: "global auto-revert when files change on disk." and "Keys: =<f5>= revert
  current buffer." Readme.org: `(global-auto-revert-mode 1)`, `(global-set-key (kbd "<f5>") 'revert-buffer)`.
  Git never blocks the UI analogue: file checks must not block the UI.
- S6: Save place. features.org: "reopening a file restores the last cursor position." Readme.org:
  `(save-place-mode 1)`. Data file per L2 under `~/.omashu-emacs`.
- S7: Scratch buffer. features.org (user note): "scratch buffer should be ruby so we can add on-the-fly
  configurations/tests"; "Keys: =C-x C-w= jump to =*scratch*=."; "New behavior: =*scratch*= is a Ruby buffer
  connected to the editor's live mruby VM, like Emacs's lisp-interaction-mode for elisp. You can evaluate the
  line, region or buffer and see the result inline. Anything defined there (commands, keybindings, settings)
  takes effect immediately; nothing is saved unless copied into the config." Keys follow lisp-interaction-mode
  (C-j, C-x C-e, C-M-x), recorded from Emacs for the shape of the inline result.
- S8: Indentation defaults. features.org: "spaces instead of tabs; 2-column indent for every language."
  Readme.org: `indent-tabs-mode nil`, `tab-width 2`, `c-basic-offset 2`, web-mode/css/js/typescript offsets 2.
- S9: Word wrap. features.org: "no line truncation; wrap at word boundaries." Readme.org: "Don't allow lines
  to overflow the screen", `(setq-default truncate-lines nil)`, `(setq-default word-wrap t)`. Cursor motion
  over wrapped lines recorded from Emacs.
- S10 (deferred, L2): Edit as sudo stays TODO.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | S1 | inline: doc, mirror, features.org IN-PROGRESS, verify H-s | (this commit) |
| T2 | S2 | worker: record file commands, implement H-D map | e7a2737 |
| T3 | S3 | worker: record and implement parent-directory creation | 68de5f3 |
| T4 | S4 | worker: record and implement versioned backups | 4b862b7 |
| T5 | S5 | worker: auto-revert polling + <f5> | ea4bcc5 |
| T6 | S6 | worker: save place | ecb4221, f020828 |
| T7 | S7 | worker: Ruby scratch buffer | ef4433e |
| T8 | S8 | worker: indentation defaults | 5024ffa (tab drawing in T9) |
| T9 | S9 | worker: word wrap | reverted (L26); work on wip/word-wrap 2f3a790 |
| T11 | S11 | worker: buffer position when switching back (C-x b, other window) | (this commit) |
| T12 | S12 | worker: editor server + omashu-emacs-client (after T6, T11) | 35cb24a, a43f0b5 |
| T13 | S13 | worker: test harness over the server (before T9) | bb75859 |
| T14 | S2-S4, S6, S12 | workers: fix L17 findings | 51c71f3, 9b7fdec, 17a65f8, (this commit) |
| T15 | S2, S4, S6, S12 | workers: fix L20 | 2eb3a9a, (this commit) |
| T10 | S1-S9, S11-S13 | verify: suite, independent verify (risk: data writes S2-S4), user hands-on check | verify L17, L20, L25 done |

## Log

- L1 (user, 2026-12-16): "cmp, then move on to the next feature". Choice offered; user selected "Files and
  buffers (recommended)": save buffer, file commands, create parent dirs, backups, auto-revert, save place,
  scratch buffer.
- L2 (user, 2026-12-16): data directory: "~/.omashu-emacs"; Ruby scratch buffer: "Yes, include it"; edit as sudo:
  "Defer it"; also include: "Indentation defaults", "Word wrap".
- L3 (explore): H-s and C-x C-s already run save-buffer (src/keys.rs:347,370; Buffer::save src/buffer.rs:575,
  message "Wrote <path>"). No backups, auto-revert, save place or parent-dir creation yet; dired polls mtimes
  (src/dired.rs:257). Ruby: Editor.eval (src/editor.rs:1072), Editor.command/bind, y_or_n_p, read_string.
  Clipboard: src/clipboard.rs; no Ruby kill-ring API. *scratch* is an empty fundamental buffer (src/buffers.rs:19).
- L4 (user, 2026-12-16): Emacs quirk: chmod "644" signals "Parse error in modes near ‘644’" (only symbolic modes
  convert). User chose: "Accept numbers too (Recommended)": diverge; octal modes like "644"/"755" set the mode
  directly; symbolic modes keep the recorded behavior. The 644 case is marked :diverge with this reason.
- L5 (user, 2026-12-16): save strategy. Emacs with backup-by-copying overwrites the file in place; the editor saved
  atomically (temp file + rename). User chose "Safe swap, keep links (Recommended)": keep the crash-safe atomic
  save, follow symlinks (replace the target, keep the link) and keep permissions; hard links and single-file bind
  mounts see a new inode (deliberate divergence). Also: the T4 recorder let Emacs fall back to
  ~/.emacs.d/%backup%~ (removed by the parent); recorders must isolate HOME / user-emacs-directory. The
  unwritable-backup fallback maps to the editor data directory (L2): ~/.omashu-emacs/%backup%~.
- L6 (parent review, T4): Editor::new enabled backups to ~/.omashu-emacs, so the test suite wrote 12 backups of /tmp
  files into the real home; backups now turn on only in main.rs (test pins it); the debris was removed.
- L7 (user, 2026-12-16): "something we should add is remembering the place in a buffer". Clarified (choice):
  "Both": save place across visits/restarts (S6, T6) AND, within a session, switching back to a buffer (C-x b, or
  in another window) returns to where the cursor was, as Emacs does (S11, T11).
- S11 (from L7): switching back to a buffer restores its cursor position like Emacs (per-window point, buffer
  point when the buffer was not shown), recorded from Emacs.
- L8 (T5): revert point/mark rule taken from Emacs 31 fileio.c (fetched with user approval into .cache/emacs-src):
  common prefix/suffix kept; the mark collapses to the start of the replaced middle; point scales with
  restore_window_points (start + inserted/oldsize * offset, truncated). 26 recorded cases replay.
- L9 (user, 2026-12-16): "we should add a small harness similar to playwright but for this version of emacs, what do
  you think? so you can test in an actual window. Does it make sense, is it worth it?" -> "hmm, that looks similar to
  an emacs client, right?" -> "let's implement that". Plan agreed: one server (Unix socket in a 0700 dir under
  $XDG_RUNTIME_DIR), client commands (emacsclient equivalent: open file, wait, -e Ruby) and test commands (keys,
  idle wait, state, wgpu screenshot) enabled only by a test flag. Runs after T6/T11, before T9 (word wrap).
- S12 (from L9): editor server and client, like Emacs's server + emacsclient (features.org "Emacs server", was
  MAYBE): the running editor listens on a private Unix socket; `omashu-emacs-client FILE` opens FILE there and waits
  until the user finishes the buffer (Emacs: C-x # server-edit), `-n` no wait, `+LINE[:COL]`, `-e RUBY` evaluates
  in the live VM and prints the result. Behavior recorded from real emacsclient where it applies. Security: socket
  dir 0700, owner-only; refuse other users.
- S13 (from L9): test harness, "similar to playwright": with a test flag only, the server also accepts key
  injection through the real window-event translation path, wait-until-idle, state queries (buffer, point, windows,
  echo area) and screenshots read back from the wgpu frame; a small Rust client for tests; window tests run on
  Hyprland workspace 2 and form a separate, opt-in test group.
- L10 (user, 2026-12-16): save place quirk reported (Emacs stores (dired-filename . FILE) for Dired buffers, not a
  numeric point). User chose "Yes, include Dired (Recommended)": reopening a directory in Dired puts the cursor back
  on the file that was selected, as Emacs does. Added to S6, done after the file-place replay (T6).
- L11 (T6): Emacs quirk reproduced, not changed: fiachetti/dired-top lands on `..`, which saveplace records as
  <dir>/..; reopening cannot find that entry and stays at Dired's initial point. Reported to the user.
- L12 (T11): five recorded cases (C-x b back, per-window point in split windows, switching to a buffer shown in
  the other window, revisit after kill via save place, C-x 4 b) already match Emacs with no code change. The
  parent-added winner case was dropped: its recording was a recorder artifact (winner saves configurations from
  the command loop); winner is covered by milestone 6.
- L13 (T7): parent review found a data-loss bug (C-x C-w replaced a *scratch* reached via C-x b and typed in);
  the editor-owned *scratch* is now Ruby from creation and never replaced (test pins it). Ruby parsing of the
  scratch welcome text is deferred to the first edit to keep editor startup fast. mruby has no interrupt hook:
  a runaway loop in *scratch* blocks the editor (known limit).
- L14 (T8): recorded 18 indentation cases (Ruby, JS, CSS, JSON, html-mode, text; -Q has no web-mode, so no ERB case)
  and literal-tab columns (ab\tc -> 2, 4, 5). Finding: TAB is unbound in the editor today (KeyBase::Tab is
  Undefined), so no indentation command exists; literal tabs render as raw characters. Implementation needs
  src/keys.rs (TAB, indent-region) and src/render.rs (tab stops of width 2 with a source<->display column map);
  it runs after T13 releases those files.
- L15 (T12/T13): server + omashu-emacs-client merged (a43f0b5). Window harness: `omashu-emacs --test-server SOCKET FILE`
  enables keys/wait_idle/state/screenshot; run the window tests with
  `devenv shell -- cargo test --test window_harness -- --ignored` (Hyprland workspace 2). Its first screenshot found
  a real bug: solid fills (cursor, region, hl-line, mode-line, background) were sRGB-encoded twice (cursor drawn
  #CAE7FF instead of #96CBFE); fixed by linearizing theme colours on sRGB surfaces. Dependencies build without
  debug info (target/ 20 GB -> 4.5 GB).
- L16 (T8): TAB (indent-for-tab-command, spaces only), RET indentation and indent-region (C-M-\, M-x) from
  tree-sitter block depth x 2 for Ruby/JS/CSS/JSON/HTML; literal tabs count as 2 columns in logical columns.
  18 recorded cases replay. Drawing literal tabs 2 columns wide moves to T9 (render).
- L17 (T10, independent verify vs d8d3509, reproduced in scratch copies): HIGH: (1) H-D d/r/m act on whatever buffer
  is current when the prompt answers (a server open in between made "y" delete the other file); (2) rename clears
  the modified flag (quit then loses edits); (3) C-x # kills a server buffer after a FAILED save (and completes on
  cancel); (4) backup pruning collides for a!b vs a/b; (5) rename can overwrite a destination created after the
  check (TOCTOU; Ruby passes overwrite=true); (6) fallback %backup%~ follows a symlink and truncates its target.
  MEDIUM: socket dir accepts symlinks/creates before 0700 (Emacs rejects symlinks); stale-socket cleanup removes
  regular files; unbounded request size/connections; save place resets the point of an already-live buffer;
  places file cannot store names with tab/newline; startup (main.rs Buffer::open) skips parent-dir creation;
  chmod rejects u= / u+s; client ignores trailing args with -e and sends cwd-relative paths; harness cannot send
  RET. Accepted as parity, not fixed: auto-revert runs on the main thread like Emacs's timer, stat only, reading
  only changed files. Weak tests named: S2 never asserts buffer_killed; S4 hand-writes backup lists; S7 shape test
  only reads JSON; S6 Dired results partly hard-coded; S12 new-buffer setup pre-creates the file.
- L18 (T9, pending user check): the word-wrap recorder set tab-width with setq-local BEFORE switch-to-buffer, so
  Emacs drew 8-column tabs; fixed (locals after switching) and re-recorded: tabs are 2 columns. Quirk to report:
  tab-width is buffer-local, so the user's init `(setq tab-width 2)` only affects the buffer current during
  init; their real Emacs most likely still draws file tabs 8 wide. Followed the stated intent ("2 char wide for
  TAB") for now; the user decides on return (keep 2, or match Emacs's effective 8).
- L19 (T9, pending user check): Emacs quirk recorded: side-by-side windows narrower than
  truncate-partial-width-windows (default 50) TRUNCATE long lines (with horizontal scrolling) even with
  truncate-lines nil; the narrow-right recording shows every position past column 19 clamped at [19,0]. The
  editor follows the user's stated intent ("Don't allow lines to overflow the screen") and wraps in every
  window; the narrow-right case is a recorded divergence. Wrapping rule confirmed on all wrapping cases: a
  continued row holds W-1 text cells (W = recorded tty window-body-width = GUI width + 1), with break whitespace
  allowed in the last cell.
- L20 (T10 re-verify of 53ad5ce): FIXED (reproduced): fallback backup symlink, socket-dir symlink + 0700, stale
  cleanup of regular files, oversized requests; a!b vs a/b collision fixed. NEW HIGH (reproduced): a file named
  `!important` loses backup history (decoding `!!!` is ambiguous; every save overwrites version 1) -> match
  backups by encoding this file's own prefix, as Emacs does, never by decoding. Regressions by reading: a
  confirmed overwrite ("rename anyway" y) is refused and the test asserts that; rename no longer updates the
  window's buffer name; waiting omashu-emacs-client times out after 30 s; C-x # still saves/kills the CURRENT
  buffer (pre-existing race). Weak test left: tests/save_place.rs Dired outcomes hard-coded.
- L21 (T9): word wrap replaces the old truncating renderer (S9 + L19). Three hand-written layout tests in
  tests/render_windows_m4.rs encoded truncation: the two region tests may be updated to the wrap-rule layout
  (commented); the third exposed a real regression (a window with no room for text reporting 1 text column) and
  stays unchanged. Recorded Emacs tests never change expectations for wrapping.
- L22 (T9): with lines wrapping in every window (S9 + L19), no line extends past the right edge, so horizontal
  scrolling (S-wheel hscroll from milestone 10) becomes a no-op in wrapped windows; the hand-written hscroll
  regression test is updated to that. If the user later chooses Emacs's narrow-window truncation (L19), hscroll
  returns for truncated windows.
- L23 (T9): L22 reversed. tests/mouse_wheel.rs replays an Emacs recording (emacs -Q, where truncate-lines is nil)
  in which S-wheel sets window-hscroll to 1 in a window whose lines wrap: Emacs keeps horizontal scrolling with
  continuation lines. So hscroll composes with wrapping: each visual row is drawn from the hscroll column and
  clicks map through hscroll; the hscroll regression test is restored unchanged.
- L24 (T9): the real-window harness caught a crash the headless suite missed: drawing panicked on body rows below
  the end of the buffer ("every body row has a visible source map"); those rows now draw empty. Real-window
  mouse injection was declined as new harness scope; continuation-row clicks are proven headless.
- L25 (T10 final verify, baseline 53ad5ce, candidate 33e3ae4): L20 data fixes FIXED (leading-! backups by
  reproduction; confirmed overwrite, window name after rename, waiting client, C-x # capture, Dired place tests by
  the parent on a clean 33e3ae4 checkout: 26 passed). Word wrap (6009e00) regressions: HIGH quadratic per-frame
  wrapping of long unbroken lines (40k chars ~0.36 s/layout), wrap_row reset each frame, point invisible deep in a
  long wrapped line; MEDIUM Dired header suffix lost, Magit faces shifted twice and line numbers dropped under hscroll.
- L26 (parent decision, user AFK): the long-line fix needs a row-limited incremental layout (1 MB line still
  ~230 ms/frame vs the 50 ms bound). So main must not freeze on minified files: word wrap (6563298, 6009e00) is
  REVERTED on the branch and main (7a3cbff, 5bce0ae); all its work, the later fixes for the review findings and the
  RED 1 MB performance tests are kept on branch `wip/word-wrap` (2f3a790) to resume. S9/T9 stays open.
- L27 (user, 2026-12-17): "finish everything! don't ask me, just finish every single feature marked for
  implementing. Ignore the maybes and the dropped ones". Parent decisions in place of the open questions: L18 tab
  width stays 2; L19 lines wrap in every window. M12 closes here (T10 done); word wrap (T9, branch
  wip/word-wrap) moves to milestone 13 as its first task.
