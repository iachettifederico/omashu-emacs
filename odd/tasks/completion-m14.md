# Completion (M14)

Branch `feat/completion-m14`. Ports the completion entries of `features.org`: the rest of consult,
the vertico-ish minibuffer (Ivy-compatible), orderless, marginalia, embark, wgrep, corfu. Real Emacs
with the user's config records the expected behavior (port-from-emacs); MAYBE entries stay out.

## Specs

- S1 Consult commands: "=C-s= search lines in buffer; =C-x b= switch buffer; =C-x 4 b= switch buffer in
  other window; =M-y= yank from kill ring; =C-c f= find file recursively; =C-c r= ripgrep; =C-c m= imenu
  (jump to symbol)." Done before M14: C-s, M-y. Remaining: C-x b consult-buffer, C-x 4 b, C-c f
  consult-find, C-c r consult-ripgrep, C-c m consult-imenu, with consult's live preview.
- S2 Vertico minibuffer: "vertical candidate list; path-aware editing when completing files." Keys (file
  prompts): "=RET= enter dir; =DEL= delete char or dir; =M-DEL= delete word."
- S3 Orderless matching: "space-separated terms in any order; styles literal + initialism; files use
  partial completion. Prefixes: =~= flex, === literal, =!= exclude."
- S4 Marginalia annotations: "extra info next to candidates (docstrings, file sizes, modes...)."
- S5 Embark actions: "context actions on the thing at point or the current candidate; export consult
  results to a buffer." Keys: "=C-.= act; =C-;= do-what-I-mean; =C-h B= show bindings."
- S6 Project-wide search & replace: "ripgrep -> =C-.= export to grep buffer -> =C-c C-e= edit results ->
  save applies edits to all files (auto-save on)."
- S7 Corfu in-buffer completion: "auto popup after 0.05 s and 1 char; cycling; =RET= inserts." Note:
  "TAB is not bound in the popup — TAB always indents."
- S8 Completion section note (user): "I used to use ivy and it worked nicely for me. I think I want to
  re-think this entire section as we go to be more compatible with ivy". features.org: "decide feature
  by feature while implementing ... keep whichever is easier to understand."

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | S1 | worker: consult-buffer (C-x b, C-x 4 b), consult-find, consult-ripgrep, consult-imenu, live preview | |
| T2 | S3, S8 | worker: orderless matching in the completion engine | |
| T3 | S2, S8 | worker: file-prompt path editing (RET/DEL/M-DEL) on the Ivy-style minibuffer | |
| T4 | S4 | worker: marginalia annotations | |
| T5 | S5 | worker: embark act / dwim / C-h B, export to a buffer | |
| T6 | S6 | worker: grep buffer + wgrep edit/save across files | |
| T7 | S7 | worker: corfu popup with an in-buffer completion source | |
| T8 | S1-S8 | verify: suite, real-window tests, independent verify, features.org, HANDOFF, cmp | |

## Log

- L1 (user, 2026-12-17, verbatim): "finish everything! don't ask me, just finish every single feature
  marked for implementing. Ignore the maybes and the dropped ones"
- L2 (parent decision, S8): keep the existing Ivy-style minibuffer (M2: compact candidate lines with an
  N/M counter) as the presentation, and port each package's behavior onto it: vertico-directory's path
  editing (Ivy has the same DEL-goes-up), orderless matching (any order, plus Ivy's `!` exclusion),
  marginalia annotations (ivy-rich equivalent), embark (covers Ivy's M-o actions and ivy-occur export).
  Recordings use the user's real config (vertico/orderless/consult/embark/marginalia/corfu), so the
  behavior matches what the user runs today; only the layout stays Ivy's.
- L3 (parent decision, S7): until the M15 LSP exists, corfu's source is the buffer-word completion
  (dabbrev-style capf) recorded from Emacs; the M15 LSP plugs in as another source.
- L4 (T2): orderless ported from the user's config (completion-styles (orderless basic); files use
  partial-completion; matching styles literal + initialism; dispatch ~ flex, = literal, ! without-literal).
  By L2 it replaces Ivy's in-order regex: the M2 Ivy recording "file find" (Ivy: no match; orderless: find-file,
  find-file-other-window) is superseded and retired with this note. C-x C-f must pick CompletionStyle::File
  (editor.rs ~5424) once the T1 worker releases editor.rs.
- L5 (T2): the 16 M2 Ivy inputs were re-run under real orderless (fixtures/orderless.json ivy_inputs); the replay
  now checks orderless's results. That caught an engine bug: a bare "!" excludes everything (orderless-without-literal "").
  Flake: word_wrap visual_moves_on_a_megabyte (50 ms bound) took 102 ms at load average 8.6, passed alone and on
  a full rerun.
- L6 (T1 checkpoint): C-x b / C-x 4 b are consult-buffer, C-c f consult-find (fd, else find), C-c r consult-ripgrep
  entry, C-c m consult-imenu (RET fixed), C-x C-f uses CompletionStyle::File. Old tests that opened switch-to-buffer
  through C-x b now call the command through M-x (commands_minibuffer) or rebind C-x b for the M10 Ivy mouse
  recordings (oracle.rs). Remaining, split into small runs: consult-buffer recent-file/bookmark sources and
  narrowing with a recording replay; ripgrep #filter syntax, preview and RET; tree-sitter imenu for Ruby/JS/Rust.
- L7 (T1b): the M6 consult recordings (fixtures/consult.json) ran consult under Ivy, which has no consult preview
  and orders ripgrep results differently; the new C-c r recording uses the user's real config (vertico, orderless).
  Parent decision (L2): re-record the M6 consult cases under the real config and make every consult replay agree;
  never keep two contradicting oracles.
- L8 (T1b): the re-recorded project-find-file order (README.md, .gitignore, src/beta.txt, src/alpha.txt,
  untracked.txt, nested/deep/gamma.txt) is vertico's vertico-sort-history-length-alpha (minibuffer history, then
  length, then alpha), not project enumeration: project.rs stays. The sort lives in the completion engine and applies
  to prompts recorded under the real config (project-find-file now; others as T3 re-records them). Consult async
  sources (ripgrep) keep arrival order, as consult disables sorting for them.
- L9 (T1b): ripgrep runs without --sort in Emacs (consult) and here, so its result order is arrival order and not
  deterministic; two recordings showing beta before alpha were luck, and the code had been sorting to mimic each
  recording (M6 a custom path sort, then a reverse sort). Parent decision: the editor sorts ripgrep results by path,
  then line (deterministic, readable); replays compare ripgrep candidate lists as sets where the recorded order is
  only arrival order, and drive preview/RET by candidate text.
- L10 (T1c): the devenv Emacs has no tree-sitter API; the system Emacs 31.1 has it, and the user's grammars live in
  the Nix emacs-packages-deps lib dir (ruby, javascript, rust all load via treesit-extra-load-path). Recorders that
  need ts-modes take EMACS_ORACLE_BIN (the tree-sitter Emacs) and EMACS_ORACLE_TREESIT (the grammar dir) from the
  environment, never hard-coded store paths. Replaces the timeout recordings.
- L11 (T3): vertico lists no "./" or "../" file candidates (fixtures/file-prompt-m14.json), while the four M10 find-file
  mouse recordings (fixtures/mouse-candidates.json) were made under Ivy and select "./" / "../". The user's config does
  not enable vertico-mouse. Parent decision: keep M10's candidate clicking (an existing feature of this editor) on
  the vertico candidate list; those four replays assert the clicked row's candidate in the vertico list instead of
  Ivy's literal names. Other M10 mouse cases stay exact.
- L12 (T4): marginalia annotations are a separate display-only field on candidate lines (text stays the candidate);
  the renderer composes them at the recorded column. Merging them into `text` broke file-completion tests and would
  make candidate text depend on file mtimes.
- L13 (T5): embark oracle committed. C-h B replays compare the format "KEY  command" and ordering rules on our own
  keymap (Emacs's global map differs), like which-key L23. Buffer export needs a minimal Ibuffer-style listing in
  the recorded format. Implementation split: T5b act/dwim/bindings, T5c export (grep-mode buffer for T6 wgrep, buffer
  list).
- L14 (T7): corfu oracle recorded in batch (fixtures/corfu-m14.json). The user's own capfs are tags (prog) and ispell
  (text), which would offer little here, so per L3 the source is buffer words until the M15 LSP. Timer-driven popup
  display was not replayable in batch; corfu's own eligibility (1 char, 0.05 s, no empty prefix) was recorded instead.
- L15 (T7): the corfu TAB recording inserts a literal tab only because the batch recorder used prog-mode/text-mode
  without an indent function; the user's TAB is M12's recorded indentation, which stays authoritative. The corfu
  fact is "TAB is not bound in the popup", so the replay asserts that TAB with the popup open closes it (if corfu does)
  and produces exactly the buffer the editor's own TAB produces without a popup.
- L16 (T8 closing verify of f531ea7..208c5c8, source-level; the verifier could not run tests): HIGH: wgrep checks only
  the edited line, then saves the whole open buffer, so an external change to another line of that file is overwritten
  (editor.rs ~3541-3562); consult-buffer/imenu preview indexes the unfiltered sources with the filtered index
  (editor.rs ~2503). MEDIUM: CRLF lines always look stale; wgrep reports counts without names and counts before the save
  succeeds; consult-find re-enumerates the project synchronously per keystroke; the real C-x C-f still adds ./ ../
  (the replays used another entry path); file "partial completion" is a subsequence match; the mouse replay dropped
  exact state checks for all clicked cases, not just the four L11 ones; corfu walks the current word before its cap.
  Parent decision: wgrep refuses a file whose disk content changed since its buffer was read (names reported), first.
- L17 (T8): wgrep safety fixed (open files whose disk content changed are skipped and named; CRLF kept; failures
  named; changed counted after the save). window_word_wrap actual_window_wraps_continuations_and_draws_two_cell_tabs
  ("right padding strip has no overflowing text pixels") flaked a second time (L22), passed 3/3 on rerun: tracked as
  its own item to diagnose before M14 closes.
- L18 (flake diagnosis): reproduced at fixed width 656 (10 px cells, 63 columns). The pixel in the right padding strip
  is hl-line #121212, not text: full-row fills (hl-line, region, highlights) paint the internal padding, as Emacs never
  does. Fix: clip fills to the text area at the source.
- L19 (flake fixed): the test-server screenshot now returns the state of the same redraw, and wait_idle waits until the
  presented size equals the surface config; tests take geometry from the paired state and assert PNG size = state
  size. Fills are clipped to the text area as Emacs does. Verified: window_word_wrap 10/10, all 8 window test files,
  suite 0, clippy clean.
