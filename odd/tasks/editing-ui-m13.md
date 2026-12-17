# Milestone 13: editing and interface

Finish every remaining editing / interface / engine entry of `features.org` (L1), with real Emacs as the
oracle (port-from-emacs). Branch `feat/editing-ui-m13`. Editor data lives in `~/.my-emacs` (M12 L2); library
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
  "history persisted in =~/.emacs.d/undo= (kept out of project repos)" -> `~/.my-emacs/undo` (M12 L2).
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
- S11 Bookmarks: "=H-0= jump to bookmark (consult); =H-)= set bookmark." Stored in `~/.my-emacs`.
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
