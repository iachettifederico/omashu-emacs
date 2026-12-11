# Clipboard and project navigation — milestone 6

System clipboard + M-y, and the user's project/search commands (~/.emacs.d/Readme.org § Completion
UI / Consult, § Global keybindings / Finding files, § Search and replace / Consult ripgrep).
Builds on main (M1-M5). Branch: feat/navigation-m6. Porting method: port-from-emacs.
Display stays ivy-style (minibuffer-m2): consult commands provide candidates, prompts and actions;
our completion engine shows them.

## Specs

- S1: System clipboard, Emacs defaults (the config does not change them): killing or copying text
  (C-w, M-w, C-k, H--) also sets the system clipboard; C-y inserts text copied in another program
  (when the clipboard changed since our last kill, it becomes the newest kill, like
  interprogram-paste-function). Wayland (the user's session).
- S2: "M-y consult-yank-pop". Consult's doc: "If there is a recent yank act like `yank-pop`." (C-y M-y
  replaces the yanked text with the previous kill, no prompt; repeated M-y keeps cycling).
  "Otherwise select string from the kill ring and insert it" (completion prompt with preview).
  Prompt, candidate order and cycling from recordings.
- S3: "(global-set-key (kbd "H-f") 'project-find-file)": find a file in the current project (the Git
  repository containing the current buffer's file, Emacs project.el's VC backend: tracked and
  untracked-but-not-ignored files), with completion; prompt and candidate format from recordings.
- S4: "(global-set-key (kbd "H-g") #'fiachetti/consult-ripgrep-project)" and
  "(global-set-key (kbd "H-G") #'fiachetti/consult-ripgrep-dir)": ripgrep the project root / the
  current buffer's directory, live while typing; candidates show file, line and text; choosing one
  opens the file at that line. Prompt, input syntax and candidate format from recordings.
  ripgrep runs as an asynchronous process: typing never waits for it (first external process in
  the editor: engine requirement "Async processes and external tools").
- S5: "("C-s" . consult-line)": search lines of the current buffer with completion; moving the
  selection previews the line in the buffer; RET jumps there; C-g returns to where point was.
  Prompt, candidate format and initial selection from recordings.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S2-S5 | 2 workers: consult recordings (vertico) | b73a5a6 |
| T3 | S1, S2 | worker + parent fixes: system clipboard + M-y | e9eae0e |
| T4 | S3 | worker + parent fix: project root + H-f | d545dcb |
| T5 | S4 | worker + parent tests: async process engine + ripgrep H-g / H-G | 1b7e21e |
| T6 | S5 | worker: consult-line C-s with preview | d545dcb |
| T8 | S1-S5 | worker + parent: fixes from independent verify (L8) | 8d6b413 |
| T9 | S1-S5 | worker: region highlight + per-frame copies (L10) | 12eeed7 |
| T7 | S1-S5 | verify: 159 tests, 7 consult recordings, independent verify + fixes, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-11): "yes" — to: "Do you want clipboard plus project navigation as the next
  milestone?" (clipboard + M-y; H-f, H-g/H-G, C-s). Other consult bindings in the config (C-c f
  consult-find, C-c r consult-ripgrep, C-c m consult-imenu, consult-buffer on C-x b) are not in scope.
- L2: T2 first attempt partial. Causes: consult's preview hooks fail under ivy-mode ("Symbol's function
  definition is void: nil", 6 timeouts) -> record with vertico, the user's real setup (our display is
  ivy-style; recordings supply consult's prompts, candidates and behavior); the fixture .gitignore
  contained a literal "\n" (ignored file not ignored); C-y M-y without a prompt is correct consult
  behavior (S2 rewritten from consult-yank-pop's docstring).
- L3: T2 done (fixtures/consult, 7 cases, vertico; deterministic; ivy/undo/windows recordings
  byte-identical after the recorder's opt-in :capture-vertico). Recorded strings:
  - M-y after C-y: no prompt, cycles "third kill" -> "second kill" -> "first kill". M-y without a
    yank: prompt "Yank from kill-ring: ", candidates newest first ("third kill", "second kill", "first kill").
  - project-find-file: prompt "Find file in <~-abbreviated root>/: ", candidates relative paths, untracked
    included, ignored excluded, order: "untracked.txt" ".gitignore" "README.md" "nested/deep/gamma.txt"
    "src/alpha.txt" "src/beta.txt".
  - consult-ripgrep: prompts "Ripgrep (Project <name>): " (project root) and "Ripgrep (…/<root>/src): "
    (directory); initial input "#"; min input 3, refresh delay 0.2 s; candidates "path:line:text"
    relative to the searched directory; RET opens the file at the line.
  - consult-line: prompt "Go to line: ", candidates are plain line text starting at point's line and
    wrapping around (initial index 0); moving the selection previews (point moves); RET stays; C-g
    restores the original point.
- L4: T3 (e9eae0e): arboard 3.7.0 (wayland-data-control) with wl-copy/wl-paste fallback (500 ms timeout);
  M-y replays both recorded cases; real Wayland round trip passes (ignored test, run by hand).
  M-y preview not implemented (no minibuffer preview hook yet; T6 adds one for consult-line).
  Two parent fixes: (1) /home was 100% full - target/ was 26.8 GB of full-debuginfo test binaries, so
  ld.lld died with Bus errors; cargo clean + [profile.dev] debug = "line-tables-only" -> 3.5 GB after a
  full rebuild. (2) Editor::new used the real system clipboard, so tests read and wrote the user's
  clipboard and raced each other (killring_m3 yanked another test's text); Editor::new now uses an
  in-memory clipboard and main.rs uses Editor::with_system_clipboard. 133 passed, 2 ignored.
- L5: T4+T6 (d545dcb): project root = nearest .git ancestor; files from `git ls-files -co
  --exclude-standard` on invocation only; no project -> "No project found" (project.el text, not
  recorded); consult-line preview via a minibuffer selection-change hook, C-g restores point. 5 consult
  cases replay; the 2 ripgrep cases are skipped explicitly until T5. Parent fix found in review: the git
  listing waited for exit before reading stdout, deadlocking once output exceeds the ~64 KB pipe
  buffer (RED: 3000-file repo "timed out"); now a reader thread + 5 s timeout. 139 passed, 2 ignored.
- L6: consult oracle (parent, emacs --batch with consult-20260118.744):
  consult-ripgrep-args "rg --null --line-buffered --color=never --max-columns=1000 --path-separator /
  --smart-case --no-heading --with-filename --line-number --search-zip"; the builder appends
  "-P" "-e" <pattern> <dir>. One word -> the word; several words -> "^(?=.*alpha)(?=.*beta)" (all words,
  any order). Split style perl: the first character is the separator ("#"): "#async#filter" -> async
  "needle" + local completion filter after the second "#"; grep options go after " -- " inside the async
  part ("#word -C3"). Input is an Emacs regexp translated to PCRE (consult--regexp-compiler).
  consult-async-min-input 3, refresh-delay 0.2 s, input-throttle 0.5 s, input-debounce 0.2 s.
  --null means each output line is "path\0line:text".
- L7: T5 (1b7e21e): ProcessManager (reader thread per child -> channel; winit EventLoopProxy wakes the
  UI; generations drop stale output; new search kills the previous rg; C-g/RET/drop kill and reap).
  consult args, perl split ("#async#filter"), PCRE lookaheads for several words, min input 3,
  debounce 0.2 s (input-throttle 0.5 s not modeled); limited Emacs-regexp translation (literal,
  ".", ".*", "\(", "\)", "\|"). All 7 consult recordings replay, 0 skips. Parent added the two
  missing tests: dropping the manager kills and reaps a running child (passed as is) and rg missing
  from PATH (RED: generic message) -> Emacs wording "Searching for program: No such file or directory, rg".
  No leftover rg processes after the suite. 147 passed, 2 ignored; target/ 4.0 GB.
- L8: Independent verify (static only: isolated copy rejects the tracked .claude/skills symlinks) found:
  (1) debounce deadline expiry is not handled in render.rs, so a search may not start until the next
  event; (2) generations restart per search session, so queued old output can match a reopened search;
  (3) drain() calls blocking child.wait() after stdout EOF (UI waits on a child that closed stdout);
  (4) wl-paste fallback waits before reading (pipe deadlock again) and wl-copy writes stdin before any
  timeout; (5) consult-line preview picks the first identical line, not the selected one; (6) M-y
  picker preview missing; (7) S3 prompt only partially asserted, S4 initial "#" not asserted;
  (8) arboard reads have no application timeout. Sent to a fix worker (T8), reproduction first.
- L9: T8 (8d6b413). All 8 findings fixed: Editor::next_deadline/tick run on ResumeTimeReached; one
  monotonic generation + process-id check; drain uses try_wait (reaps later); wl-paste read on a thread,
  wl-copy written from a thread and killed on timeout; consult-line tracks line numbers per candidate;
  M-y picker previews; exact prompt + minibuffer contents replayed; arboard calls bounded to 500 ms on a
  helper thread (after a timeout the backend stays with the thread; kill ring keeps working).
  RED evidence (parent ran the new tests against the pre-fix src): drain, duplicate preview, M-y
  preview and slow clipboard tests FAIL; deadline/generation/wl fallback tests do not compile pre-fix
  (new API). Parent correction: the worker had hard-coded the M-y preview into the harness over the
  recording; replaced by a :diverge marker on that case (its vertico state was not captured: index nil
  in every snapshot) and consult_m6 now requires exactly that one divergence. Needs user confirmation
  at the hands-on check. 154 passed, 2 ignored; no leftover rg; target/ 4.1 GB.
- L10 (user, 2026-12-11, hands-on check): "C-space is not highlighting the selection". Regression from
  milestone 4: ebd8f36 (per-window rendering) dropped the region_segments call that milestone 3 drew
  (main 32308eb render.rs:522); no test checked that the renderer draws the region. Review of the same
  path found Editor::render_window_inputs copies the whole buffer every frame (substring(0, point) for
  point's line/column and every line of the buffer); speed tests never render, so nothing caught it.
- L11: T9 (12eeed7): region rectangles (selected window only, clipped, theme `region` #353535) are part of
  the pure layout; background_rectangles() lists every background rect, and a test requires the region
  ones, so dropping region drawing again fails. render_window_inputs now passes only visible lines and
  computes point's line/column from the rope. 200 renders of a 4 MB buffer: old 446 s (debug), new
  0.26 s debug / 0.01 s release (tests/render_perf_m6.rs). 157 passed, 2 ignored, smoke 124.
- L12 (user, 2026-12-11): "it works" — after the region fix, answering the check that also asked about
  the M-y preview; recorded as acceptance of the M-y preview :diverge (L9). Milestone 6 complete.
- L13 (user, 2026-12-11): "and the clipboard as well" — system clipboard confirmed in the real window.
