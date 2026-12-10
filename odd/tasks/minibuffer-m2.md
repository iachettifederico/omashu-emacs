# Minibuffer and completion — milestone 2

Engine requirement "Minibuffer and completion framework" (features.org), ivy-style, plus the first
commands that use it. Builds on milestone 1 (odd/tasks/editor-core-m1.md). Branch: feat/minibuffer-m2.

## Specs

- S1: Minibuffer. The echo line becomes an editable prompt: typed keys edit the input (insert, DEL,
  C-a/C-e, C-f/C-b), RET submits, C-g aborts with "Quit" and returns to the previous state.
  Ruby can read input: `Editor.read_string(prompt)` and `Editor.completing_read(prompt, candidates)`.
- S2: "Ivy-style only" (user, L1): candidates shown in a compact list with an N/M counter in the
  prompt, the selected candidate highlighted, at most ivy-height lines. Exact format, height and
  ordering come from recordings of real ivy (port-from-emacs), not from memory.
- S3: Ivy matching (ivy--regex-plus): space-separated terms, each matched in order; "!" introduces
  exclusion terms. Exact semantics from recordings of real ivy.
- S4: Selection keys while completing: C-n/C-p and down/up move the selection, RET accepts the
  selected candidate, TAB completes the common part (ivy-partial-or-done), C-g aborts.
  Exact behaviors (wrap-around, TAB, empty-match RET) from recordings.
- S5: "M-x": run any command by name, builtin or Ruby (from init.rb), via completion.
- S6: "C-x C-f find file": open a file with path completion from the current buffer's directory.
  Several buffers can be open; a new path opens an empty buffer created on save. Ivy file-completion
  keys (DEL at an empty input goes up one directory, entering a directory descends) from recordings.
- S7: "C-x b switch buffer": switch between open buffers via completion; ordering from recordings.
- S8: "y/n prompt for quit": replaces the "press C-x C-c again" workaround (milestone 1, S6) with
  Emacs's save prompt for modified buffers when quitting. Exact prompt text and accepted answers
  from recordings of `save-buffers-kill-terminal`.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, Engram mirror | |
| T2 | S2-S4, S6-S8 | worker: record real ivy/Emacs behavior into fixtures/ (port-from-emacs) and write exact specs | |
| T3 | S6, S7 | multiple buffers: buffer list, current buffer, rendering the current one | |
| T4 | S1, S8 | minibuffer core: prompt, input editing, read_string, y/n question, Ruby API | |
| T5 | S2-S4 | completion engine: ivy matching, selection state, TAB, counter (pure, oracle-tested) | |
| T6 | S2 | render minibuffer and candidate list | |
| T7 | S5-S8 | commands: M-x, C-x C-f, C-x b, quit prompt | |
| T8 | S1-S8 | verify: tests, oracle replays, user hands-on check | |

## Log

- L1 (user, 2026-12-10): "minibuffer and completion is fine next". Answers:
  "Ivy-style only" for completion; scope "M-x, C-x C-f find file, C-x b switch buffer, y/n prompt for quit".
- L2: ivy is not installed in ~/.emacs.d/elpa (the user's git history has no ivy config either).
  For recordings, install ivy into a temporary package directory under /tmp; never touch ~/.emacs.d.
