# Vertico candidate order on every prompt

Minibuffer prompts must order and match candidates the way the user's Emacs (Vertico + Orderless, file category
`partial-completion`) does. Branch `fix/vertico-sort`. Oracle: real Emacs recordings (port-from-emacs skill).

## Specs

- S1 (user): "the autocomplete's fuzzy finder should be better at finding the closest candidate. If I write `cod` and I
  have `code` and `.code` in the list, `code` is the right choice"
- S2 (user, scope): "it should work like that on any autocomplete, right?" — answered "Yes, all prompts like Emacs":
  apply Vertico's `vertico-sort-history-length-alpha` (history first, then length, then alphabetical) on every prompt
  where the user's Emacs applies it; prompts whose Emacs command supplies its own order (consult recency, line/grep
  order, kill-ring) keep it. Each prompt's order comes from a real Emacs recording, never hand-written.
- S3 File prompts: prompts whose Emacs counterpart is `read-file-name` (Dired create-directory/copy/move/rename, Ruby
  `read_file_name`) match with `partial-completion` (Readme.org:733-735 `completion-category-overrides`) and sort like
  Vertico, as `find-file` already does; `cod` must not match `.code`.
- S4 History: where Vertico ranks history first, the editor keeps the matching minibuffer history (e.g.
  `extended-command-history`, `file-name-history`) and ranks it the same way, as recorded.

## Tasks

- T1 S2-S4 Record the oracle: for each prompt below, record real Emacs (interactive recorder, Vertico + Orderless
  loaded, isolated HOME) with a candidate set containing `code` and `.code` (or names of the prompt's kind), input
  `cod`, with and without history; report any quirk. Prompts: yas choice "Choose: " (editor.rs:3168), "Choose a
  snippet: " (3193), "Yank from kill-ring: " (4284), M-x (4323), Dired create-directory (6689) and copy/move/rename
  (6712), consult-find (7005), switch-to-buffer-other-window (7113), Ruby `read_file_name` (7796), Ruby completion
  read (7831). Commit: 1e0e6fe
- T2 S3 File prompts use File style + Vertico sort; replay T1 recordings. Complete (2026-12-19): File style combines partial-completion with history-length-alpha for Dired, find-file and Ruby file reads; `tests/vertico_sort_m17.rs` replays the recorded file cases. Commit: b7035e8
- T3 S2/S4 Non-file prompts use Vertico sort where recorded, with minibuffer history; replay T1 recordings. Complete (2026-12-19): generic, YAS and M-x histories drive Vertico ordering; Consult async/buffer source-order prompts remain unsorted and replay in `tests/vertico_sort_m17.rs`. Commit: b7035e8
- T4 Docs/features.org/HANDOFF; full suite, clippy, nix build. Commit: —

## Log

- L1 (user, 2026-12-18): "the autocomplete's fuzzy finder should be better at finding the closest candidate. If I write
  `cod` and I have `code` and `.code` in the list, `code` is the right choice"
- L2 (user answer): where seen: "Find file (C-x C-f)".
- L3 (user, 2026-12-18): "it should work like that on any autocomplete, right?"; answer "Yes, all prompts like Emacs".
- L4 (parent): C-x C-f could not reproduce it: File style (partial-completion) with candidates `.code/`, `code/`,
  `.codex/` and input `cod` shows only `code/` (probe test, removed). Orderless prompts with input order do reproduce
  it: `cod` -> [".code/", "code/"] when the source list is alphabetical. Only project-find-file uses
  HistoryLengthAlpha (editor.rs:6857, empty history); `Completion::with_style` cannot combine File + a sort today
  (completion.rs:54-90); no file-name/command minibuffer history exists. Existing file-prompt oracle:
  fixtures/file-prompt-m14.cases.el, recorder fixtures/record-file-prompt-m14.sh (needs EMACS_ORACLE_ELPA and
  RECORD_INTERACTIVE_RUN_BASE), replay tests/file_prompt_m14.rs.
- L5 (T1, 2026-12-19): Re-recorded all 22 cases in `fixtures/vertico-sort-m17.json` through the
  isolated-HOME interactive recorder with Vertico, Orderless (`literal` + `initialism`), and the user's file-category
  override. Each case snapshots empty input and `cod`; Vertico index 0 is the selected candidate. `yas-choose-value`
  (`Choose: `), `yas-insert-snippet` (`Choose a snippet: `), M-x (`execute-extended-command`), and the Ruby
  completion-read counterpart use history-length-alpha: `cod` is `[code, .code, codex]` without history and
  `[codex, code, .code]` with `codex` history. M-x has unrelated orderless matches after those three commands.
  `consult-yank-pop` keeps kill-ring source order (`[.code, code, codex]`, then `[codex, .code, code]` after the
  ring is reordered); `consult-buffer-other-window` (the configured C-x 4 b binding) keeps Consult source order
  `[codex, .code, code]` regardless of `buffer-name-history`.

  All Dired file prompts the editor ports have no-history and history cases: `dired-create-directory`,
  `dired-do-copy`, and `dired-do-rename` (Dired's move/rename command). They show `[code/, codex/]` without history
  and `[codex/, code/]` with history. `.code/` never matches file-category `partial-completion`. The first recording
  seeded bare `codex`, which Vertico could not associate with the absolute completion base. `vertico-sort--history`
  trims an absolute `file-name-history` item to the next component following that base, so seeding
  `<dir>/codex/` ranks `codex/` first, as recorded.

  `consult-find` is driven with `C-a C-k #cod` (the initial `#` is Consult's async split prefix) and a 3-second
  case-local wait: both history states return `[code, codex]`, so Consult keeps its async source order rather than
  `consult--find-history`. The fixture creates `.code`, but the recorded Consult finder omits this hidden path.
  The Ruby `read_file_name` counterpart now uses a trailing-slash `default-directory` and retains that base while
  typing `cod`; it records `[code/, codex/]` without history and `[codex/, code/]` with absolute
  `file-name-history` `<dir>/codex/`. There are no remaining recording failures.
- L6 (T2/T3, 2026-12-19): Added `Completion::with_style_and_display_sort`, so Dired, find-file and Ruby `read_file_name` retain File/partial-completion while applying Vertico history-length-alpha. In-session histories are `minibuffer-history` for generic/YAS completions, `extended-command-history` for M-x, and absolute `file-name-history` for file prompts; file entries are trimmed to the next component below the prompt base. Accepted values follow `read-from-minibuffer`: skip only when equal to the current history car; otherwise Emacs `add-to-history` with `history-delete-duplicates=nil` pushes a new leading occurrence, and Vertico ranks the first occurrence. `Editor::read` has one non-completion caller, the `YesOrNo` quit question at `editor.rs:3267`, so it remains outside the sort behavior. `Readme.org` has no `savehist-mode`, so persistence is intentionally out of scope. RED: repeated generic acceptance retained `code` ahead of the reaccepted `codex`; Consult/YAS source-order replay coverage was absent. GREEN: `tests/vertico_sort_m17.rs` replays repeated history, real YAS choice/insert flows, Consult buffer-other-window source order, Consult async find source order, and the prior file/M-x/Yank cases. M15's old batch recorder stubs `completing-read`; its unchanged `fixtures/snippets-m15.json` remains byte-identical while `fixtures/snippets-m15-vertico.json` records only the real Vertico + Orderless YAS choice order (`/bin/sh`, `/bin/bash`, `/usr/bin/env ruby`) through the isolated interactive recorder; `tests/snippets_m15.rs` reads that oracle. The existing `C-n RET` still selects `/bin/bash`.
