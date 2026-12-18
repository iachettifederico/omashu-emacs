# Milestone 13: editing and interface

Finish every remaining editing / interface / engine entry of `features.org` (L1), with real Emacs as the
oracle (port-from-emacs). Branch `feat/editing-ui-m13`. Editor data lives in `~/.omashu-emacs` (M12 L2); library
editors never touch `$HOME` (M12 L6). Completion (M14), IDE (M15) and Org (M16) follow in their own milestones.

## Specs

Quotes are from `features.org` (the user's inventory) unless marked otherwise.

- S1 Word wrap: "no line truncation; wrap at word boundaries." Readme.org: `(setq-default truncate-lines nil)`,
  `(setq-default word-wrap t)`. Carries M12 T9 (branch `wip/word-wrap` 2f3a790, rules in M12 L19, L21-L26):
  wrap in every window (L19 decision), tabs 2 cells (L18 decision), hscroll composes with wrapping (L23), and
  the blocking M12 L25/L26 performance bound: a 1 MB unbroken line renders a frame in < 50 ms (debug), with
  point at its start or end.
- S2 Interface tweaks: "no startup screen, no toolbar/menu bar/scroll bar, y/n prompts, no cursor blink, no
  bell, show matching parens, global line numbers, highlight current line." Remaining: "matching-paren display,
  no-bell, y/n prompts everywhere".
- S3 Dead characters: "dead-key input for accented characters." (`iso-transl`: the `C-x 8` compose prefix and
  dead keys.)
- S4 Undo tree remainder: "persistence to disk, C-x u visualizer, 20-char self-insert amalgamation limit";
  "history persisted in =~/.emacs.d/undo= (kept out of project repos)" -> `~/.omashu-emacs/undo` (M12 L2).
- S5 Ruby path <-> constant: "=foo/bar_baz= <-> =Foo::BarBaz= on region or symbol at point." Keys (Ruby):
  "=H-o n= path -> constant; =H-o p= constant -> path." (`fiachetti/ruby-path-to-constant`,
  `fiachetti/ruby-constant-to-path`.)
- S6 Format / reindent buffer: "format picks buffer-local formatter, else LSP formatter, else Org tag
  alignment, else reindent. Reindent = strip trailing whitespace + indent + untabify." Keys: "=H-== format;
  =H-+= reindent." (LSP formatter arrives with M15; until then the chain skips it.)
- S7 Define keybinding on the fly: "=H-k= runs =global-set-key= interactively."
- S8 Font: "Inconsolata Medium, size 15; icons use FiraCode Nerd Font Mono."
- S9 Font size adjust: "change default font size in 0.5 pt steps." Keys: "=H-[= increase; =H-]= decrease."
- S10 Which-key: "after 0.4 s idle on a prefix, show possible continuations (alphabetical, descriptions up to
  60 chars, as many columns as fit)."
- S11 Bookmarks: "=H-0= jump to bookmark (consult); =H-)= set bookmark." Stored in `~/.omashu-emacs`.
- S12 Edit as sudo: "reopen the current file with root privileges (no custom key)." (`sudo-edit`.)
- S13 Major modes and file associations: "=.js=/=.jsx= -> =js-ts-mode=; =.html=/=.html.erb= -> web-mode;
  Makefile, YAML, Nix, Dockerfile and Ledger journal associations."
- S14 Indent bars: "draws vertical guides at each indentation level in code buffers." User note: "This one was
  dropped because I didn't like how it looked, but I'd like to be able to use this concept"; "Reimplement with a
  different look, chosen when we build it (for example thinner or dimmer guides, or highlighting only the
  current level). Tree-sitter can compute levels instead of counting columns."
- S15 Engine entries: Core language, Front end, Text buffers and editing primitives, Keymaps/prefix keys/event
  translation, Major/minor modes and hooks, Persistent state and file I/O, Faces/fonts/icons/rendering,
  Extension/config language ("loading and reloading the config while the editor runs, and evaluating Ruby
  snippets live (the equivalent of =C-M-x= / =M-:=)"). Close each by checking its "Needs:" list against what
  exists; build the missing engine pieces they name that no feature milestone covers (config reload, `M-:`).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: doc, mirror, features.org IN-PROGRESS | |
| T2 | S1 | worker: word wrap from wip/word-wrap, row-limited layout, perf bound | |
| T3 | S2 | worker: show-paren, no bell, y/n everywhere | |
| T4 | S4 | worker: undo persistence, C-x u visualizer, amalgamation limit | |
| T5 | S3 | worker: C-x 8 and dead keys | |
| T6 | S5, S7 | worker: Ruby path<->constant, H-k | |
| T7 | S6 | worker: format/reindent | |
| T8 | S8, S9 | worker: font family + size adjust | |
| T9 | S10 | worker: which-key | |
| T10 | S11 | worker: bookmarks | |
| T11 | S12 | worker: edit as sudo | |
| T12 | S13 | worker: file associations, web-mode, Makefile, Dockerfile, ledger | |
| T13 | S14 | worker: indent bars | |
| T14 | S15 | inline + worker: engine entries (config reload, M-:) | |
| T16 | S6, S7, S10 | inline/worker: Ruby host bridges run_command + read_key_sequence (after T2) | |
| T15 | S1-S15 | verify: suite, real-window tests, independent verify, cmp | |

## Log

- L1 (user, 2026-12-17): "finish everything! don't ask me, just finish every single feature marked for
  implementing. Ignore the maybes and the dropped ones". Plan: M13 editing/interface/engine, M14 completion
  (ivy-compatible per the user's features.org note), M15 IDE, M16 Org. No questions to the user; the parent
  decides open points and logs them.
- L2 (T6): H-k (S7) needs a Ruby host primitive that reads a key sequence (src/editor.rs read kinds are string,
  completion, yes-or-no only); it moves after T2 together with which-key (T9), which needs key-level access too.
- L3 (T2): lazy IncrementalRows render cut a 1 MB line from ~230 to ~95 ms/frame; the rest is Buffer::line_text
  copying the whole logical line every frame. Next: a bounded line-slice API in src/buffer.rs (after T12 releases
  buffer.rs); also fix the cursor-visibility regression and a cached (char offset, byte) row start for deep rows.
- L4 (T6): H-o n / H-o p path <-> constant done in Ruby (src/ruby/runtime/ruby_paths.rb), 8 of 9 recorded cases
  replayed. The "outside ruby mode" recording is a capture.el artifact (an undefined key aborts the keyboard macro, so
  `n` never runs); interactively Emacs beeps at H-o and inserts `n`, as the editor does; that case is skipped.
- L5 (T7): Ruby cannot run built-in commands (no Editor.run_command); format/reindent (T7), H-k (T6/S7) and which-key
  (T9) need host bridges in src/editor.rs: Editor.run_command(name) and a key-sequence reader. Added as one small
  task (T16) right after T2 releases editor.rs.
- L6 (T2): IncrementalRows reimplementations kept diverging from WrapLayout (space breaks, tab after an overlong
  token). Parent decision: WrapLayout's line algorithm is the only wrapping logic; the incremental path runs it on a
  bounded slice from a known row boundary ((rows+2) x width chars) and drops the last row when the slice ends before
  the line, so parity holds by construction; a seeded parity test against WrapLayout is the gate.
- L7 (user, 2026-12-17): "something we need to add for ruby buffers is the ability to use seeing is believing. C-c
  C-c should run seeing is believing on the current buffer and H-; should add the `# =>` mark at the end of the
  line". New feature (not in the Emacs config; gem not installed system-wide): added to features.org; built in M15
  (IDE), which provides the per-project environment (direnv/devenv) the gem runs in.
- L8 (user, 2026-12-17): "`# =>` should be properly aligned and leave at least 1 space at the end of the original
  line". Parent rule: marks in a chunk of consecutive code lines share one column, one space past the chunk's
  longest line; H-; adds/realigns; C-c C-c runs the gem with --alignment-strategy chunk.
- L9 (T2 review): (1) the real-window H-o n fix had widened symbol bounds to `/` and `:`, contradicting the Emacs
  recording (symbol at point stops at `/`, so a whole path converts via the region): reverted, window test selects
  the region. (2) 937ae47 made .html use the ERB highlighter; .html keeps Html highlighting under the mode name
  web-mode (fixed). Lesson: every commit runs the FULL suite, not only its own tests.
- L10 (T2 verify of 86fd113, not pushed): HIGH: CRLF lines hang wrapping (wrap.rs:206-212 stops at \r without
  advancing); save_window_top_lines -> set_top_screen_row resets wrap_source every frame (editor.rs:1738, windows.rs:150);
  mouse mapping wraps from line start and ignores wrap_source after a distant jump (editor.rs:1027). MEDIUM:
  IncrementalRows still diverges after an overlong token followed by spaces (x*4200 + "   tail", widths 16/76/100)
  and the parity test never reached the incremental path (lines < 4096); line numbers vanish under tab-aware
  hscroll (render.rs:692, scalar vs display cells); C-n/C-p and wheel/mouse still lay out whole lines.
  Pre-existing: tab region geometry is scalar-based (ends at col 7 not 8).
- L11 (T13, parent decision per the user's "different look"): indent bars are 1-px lines at each level's left
  cell edge, line-number foreground at ~35% opacity; the innermost block around point at ~70%; code buffers only;
  levels from tree-sitter block depth with a leading-space fallback; computed for visible rows only.
- L12 (T13): indent bars need src/buffer.rs (a viewport-bounded query over the maintained Syntax: block depth per
  line with leading-space fallback) and src/editor.rs (attach it to render inputs as private metadata, like FaceRun);
  queued after the T2 editor.rs worker releases editor.rs.
- L13 (T6/T7): H-k recorded by batch execute-kbd-macro (terminal f24 marker broke read-key-sequence); format/reindent
  recorded for Ruby/JS/JSON/CSS. Gap: the buffer-local formatter hook is process-global until a Ruby buffer-local
  state primitive exists (revisit in M15 with the LSP formatter). Amalgamation: undo-tree groups 21/21/3 for 45
  inserts (recording wins over the nominal 20); tests/undo_perf.rs now expects 10 undos for 200 inserts.
- L14 (T10): bookmarks recorded (fixtures/bookmarks.json: default name = file name, consult prompt "Bookmark: ",
  jump restores file+position, same name overwrites). Needs Ruby host actions in editor.rs: data_read/data_write_atomic
  for a fixed leaf under State::data_directory (none when unset) and file_visit_at(path, pos) via find_file; queued
  after the T2 row-index worker.
- L15 (T2, parent decision after two partial runs): RowIndex rows come only from WrapLayout run on a slice that starts
  at a known row start (overlapping slices; the last rows of a slice that does not reach the line end are discarded;
  carry the start column if tabs make the suffix layout differ). Wheel bound: the first deep event may build the
  index once per buffer revision (Emacs is also O(line) there), bounded separately; the remaining events must stay
  under 50 ms total. This narrows the parent-set L10 bound only; correctness bounds are unchanged.
- L16 (T2): suffix-layout parity needed overlong-token state, not tab columns: WrapLayout::continuing + the two-scalar
  continues_overlong rule. Accepted deviation from L15: RowIndex keeps every resolved row (not sparse checkpoints;
  ~3 MB for a 1 MB line), and IncrementalRows keeps its own continuation code; both are covered by the seeded parity
  tests at 9k/40k/70k+ and render parity. Gate: full suite 0, clippy clean, window tests green.
- L17 (T2 re-verify of 78bd4a4, not pushed): fixed: CRLF hang, wrap_source reset, mouse start, tab region (ordinary).
  HIGH: IncrementalRows (second implementation) still diverges (x*4200 + 20 spaces + tail, widths 8/16); renderer
  suffixes (render.rs:664, editor.rs:573/1094) use IncrementalRows::new and drop the overlong state. MEDIUM: RowIndex
  key is (name, revision, line, width): not a buffer identity; line number lost when hscroll lands inside a tab
  ("\ta", hscroll 1); wheel up/down asymmetric because a retained wrap_source after a distant jump is not a true row
  start. Parent decision: IncrementalRows becomes a slice chain over WrapLayout::continuing (one wrap rule); every
  retained wrap_source is snapped to a true row start (RowIndex, O(line) once per revision per L15); RowIndex keys on
  a per-Buffer unique id.
- L18 (T2 re-check of b984ece): all five L17 items fixed. Advisory (pre-existing, not blocking): IncrementalRows over
  multi-line text can omit the empty row WrapLayout emits after a newline (x*4088 + "\r\ntail words", width 8);
  editor callers pass single logical lines (no LF), so no user path hits it. Word wrap pushed to main.
- L19 (T11): sudo-edit recorded (fixtures/sudo-edit.json, uncommitted: buffer protected.conf, file
  /sudo:root@localhost:<path>, no prompt in batch). Needs a hidden-input minibuffer kind (src/minibuffer.rs, masked view)
  and Ruby host actions for sudo open/save in src/editor.rs; resumes after the T3/T8 worker releases those files.
- L20 (T3): the Dired recordings (M12) were made without the user's global (fset 'yes-or-no-p 'y-or-n-p), so they
  answer "yes RET"; S2 makes y/n apply everywhere. Parent approved re-recording Dired with the fset (recordings win,
  but they must reflect the real config); only confirmation prompts/keys may change.
- L21 (T11): the independent sudo verify was blocked by a content filter; the parent reviewed the risky path itself and
  found a HIGH bug: with a cached sudo credential (or NOPASSWD) `sudo -S tee` reads no password, so the password line
  prepended to tee's stdin was written into the saved file. Fix: sudo_run validates with `-k -p "" -v` (password
  only) and runs the operation with `-n` (content only). The stand-in helper now models the credential cache; the
  save test was RED on bb7c462 (file began with the password) and is GREEN.
- L22 (T4): C-x u visualizer replays the undo-tree recording (drawing, p/n/b/f live, q, C-q). Flake observed once:
  window_word_wrap actual_window_wraps_continuations_and_draws_two_cell_tabs "right padding strip has no overflowing
  text pixels" failed once, then passed on 2 reruns of the same build; watch it at T15.
- L23 (T9): which-key oracle via the interactive recorder at 80 columns: rows are "key : description" (not an arrow),
  header "C-x- Control-X-prefix (1 of 8) [C-h paging/help]". Parent decision: paging is recorded on C-x itself (8
  pages) with C-h n / C-h p instead of a generated prefix; only 80 columns are recorded (the recorder fixes 80x24);
  layout rules are generalised from it.
- L24 (T15 closing verify of a29ef23..491e723, source-confirmed, not run): HIGH: show-paren copies the whole buffer
  every frame (editor.rs:1905 buffer.contents(), show_paren.rs:8 Vec<char>, unbounded scan); undo visualizer
  placement recurses twice into the same subtree (undo_visualizer.rs:30-31) so a linear history is exponential;
  C-x C-c save-and-quit saves sudo buffers through Buffer::save (editor.rs:2200, buffers.rs:285). MEDIUM: font
  bounds not enforced when H-[ composes with C-wheel (editor.rs:1059, render.rs:102); sudo reopen drops buffer-name
  uniqueness (buffer.rs:240, buffers.rs:60); C-q restores the node but not the preferred redo branch (buffer.rs:765,
  undo.rs:89); which-key omits continuations that are prefixes with only deeper bindings (keys.rs:228).
- L25 (user report): the desktop launcher failed because omashu-emacs required a file argument; with no file it now
  starts in *scratch* (src/main.rs), tested by unit tests and a real no-argument launch on workspace 2.
- L26 (user launcher): a second instance while one already owns the server socket now opens without a server and
  echoes "Unable to start the omashu-emacs server: another omashu-emacs is already running it" (Emacs warns and continues
  too); verified by a unit test and two simultaneous no-file launches on workspace 2.
- L27 (user, while closing): installing the launcher clobbered the binary through an old symlink (fixed, 14f6f06);
  opening features.org crashed the renderer: the rectangle vertex buffer was fixed at 4096 vertices (now grows,
  a1dc92b; window_harness regression RED on the old code). M13 closed: features.org c755b83, HANDOFF updated.
