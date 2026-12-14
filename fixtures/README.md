# Fixtures: recordings of real Emacs

Expected behavior for the new editor, recorded from real Emacs 31.1 with `emacs -Q`
(plus ivy 0.15.1 from GNU ELPA where noted). Tests replay these; never edit the JSON by hand.
Specs that quote them: `odd/tasks/minibuffer-m2.md` (S2-S4, S6, S7).

| Files | Covers | Recorder |
|---|---|---|
| `ivy-matching.cases.el` / `.json` | S3 ivy matching | `fixtures/record-ivy-matching.el` (`emacs --batch -Q -l fixtures/record-ivy-matching.el`) |
| `ivy-interaction.cases.el` / `.json` | S2, S4, S6, S7 (S8 cases timed out, see below) | `record-interactive.sh` |
| `line-commands.cases.el` / `.json` | Editing M3 S5: user line commands, whole-line kill, join, and sort | `capture.el` |
| `kill-ring.cases.el` / `.json` | Editing M3 S3 and S2 delete-selection behavior | `capture.el` |
| `undo.cases.el` / `.json` | Editing M3 S4 undo-tree command-loop boundaries | `record-interactive.sh` |
| `windows.cases.el` / `.json` | Windows M4 S1-S5: layouts, navigation, winner, and other-window display | `record-interactive.sh` |
| `consult.cases.el` / `.json` | Navigation M6 S2-S5: consult-yank-pop, project files, ripgrep, and line search | `record-interactive.sh` (Vertico) |
| `dired.cases.el` / `.json` | Dired M7 S1-S6: visible listings, navigation, refresh, marks, file operations, omit mode, and dired-narrow | `record-interactive.sh` |
| `electric-pairs.cases.el` / `.json` | Editing essentials M9 S1: electric delimiters, region wrapping, balance preservation, and newline behavior | `capture.el` |
| `expand-region.cases.el` / `.json` | Editing essentials M9 S2: recorded semantic selection growth/shrink, including history reset; Ruby and js-json entries are marked `:diverge` for M9 S5's user-approved tree-sitter granularity | batch recorder below (`<f5>` maps to `H-e`; `<f6>` maps to `H-E`) |
| `multiple-cursors.cases.el` / `.json` | Editing essentials M9 S3/S4: cursor selection, command-loop edits, quit/return, and fake-cursor snapshots | `record-multiple-cursors.el`; F5..F9 map to the documented Hyper commands |

For multiple-cursor replay, fake-cursor lists are compared after sorting both the recording and
editor result by `(point, mark)`.  Emacs overlay enumeration order is not semantic when cursors
share a start position, while those coordinates are.

## Magit recordings

`magit-status.cases.el` / `.json` records Magit M11 S1/S8: full-frame status,
sections, staging, discard, visits, refresh, and commit/abort.
`magit-transient.cases.el` / `.json` records M11 S6's `c`, `P`, `F`, `f`, `l`,
`d`, `b`, `z`, `r`, `V`, and `i` popups, their window layouts, and `C-g`
returns to unchanged status.  It additionally records commit's `-a`/`--all`
infix as active and the `c c` COMMIT_EDITMSG template with its staged-diff
window.  Every transient snapshot has a `category` data field (`magit-transient-popup`
or `magit-commit-editor`) for data-selecting replay tests.  The commit editor
records `git-commit-summary-max-length` as 1000 and the face at summary column
60; the long-summary snapshot is `git-commit-summary`, not a too-long warning.

Run the status fixture (the no-argument default) or another case/output pair:

```sh
bash fixtures/record-magit.sh
bash fixtures/record-magit.sh fixtures/magit-transient.cases.el fixtures/magit-transient.json
```

The wrapper runs every case in a fresh `emacs -nw -Q` command loop.  It uses only
the repository-local `.cache/magit-elpa` copy (Magit, magit-section, with-editor,
llama, cond-let, and dash); transient is supplied by Emacs.  It creates an empty
`mktemp -d` directory below `${TMPDIR:-/tmp}` and leaves it in place for
inspection.

`magit-support.el` builds each case's throwaway repository below that case's
`.cache/magit-repos/<case>/`, plus a local bare origin when required.  Every Git
invocation ignores global and system configuration, uses a private cache-home,
fixed identity and dates, `main`, no signing, and no hooks.  The same isolated
fixed environment is installed in recording Emacs's `process-environment`, so
Magit's asynchronous `git commit` inherits the fixed author and committer dates;
without that, its created commit hash made the two commit recordings vary between
runs.  It builds untracked,
unstaged, staged, stash, and ahead-commit state through Git, rather than fixture
text.  Its normalizer replaces repository and machine-specific paths with stable
tokens.  Snapshots contain visible buffer text, point line/column, current Magit
section type/value, selected windows, and `git log --format=%s` after each action.

The shared interactive recorder accepts `RECORD_INTERACTIVE_PACKAGE_DIR` for a
repository-local package cache and `RECORD_INTERACTIVE_RUN_BASE` for a caller-made
empty scratch directory.  Defaults remain the Ivy route; the Magit wrapper uses
the latter so it never mutates `.cache/run`.  Cases may set `:end-delay` when
the final labelled snapshot must settle before the recorder's `C-]` recursive-edit
sentinel.  Magit's abort case uses this after `C-c C-k`: its labelled post-cancel
snapshot (with an unchanged Git log) is the oracle.  The later sentinel can make
the sleeping editor protocol finish a commit, which is recorder teardown rather
than user-observable command behavior, so no post-sentinel snapshot is recorded.

## Mouse buttons

`mouse-buttons.cases.el` / `.json` records SGR middle/right button numbers (middle = 1,
right = 2) through `record-mouse.el`. The four right-click cases record Emacs's default
`mouse-save-then-kill`: the first click selects or extends a region, and a consecutive click
at the same position kills it and adds the killed text to the kill ring. The first click does
not copy to the kill ring; that behavior requires Emacs's non-default `mouse-drag-copy-region`.

Terminal Emacs has no PRIMARY selection provider, so `mouse-yank-primary` cannot be genuinely
recorded on this route. Its documented default is covered by direct in-memory clipboard tests:
it inserts PRIMARY at the click when `mouse-yank-at-point` is nil, leaves point after the inserted
text, and publishes active mouse regions to PRIMARY. PRIMARY publication is lazy: it occurs only
when a mouse command changes a region, never while every keyboard event is handled.

## Mouse wheel divergence

`mouse-wheel.json` records Emacs's buffer-local `text-scale-mode-amount`. Per user decision
(mouse-m10 L4), this editor deliberately applies C-wheel's same 1.2-step amount to the whole
frame. The wheel recordings use one buffer for text scale, so their recorded amount remains the
fixture oracle; the renderer's changed frame metrics are covered by direct tests.

## Mouse candidate recordings

`mouse-candidates.cases.el` / `.json` records Ivy 0.15.1 mouse behavior through the same
SGR command-loop route as the other mouse fixtures.  Each case sends `C-x C-f` or `C-x b`
as its first raw action, then sends mouse bytes while Ivy owns the minibuffer.  Candidate
snapshots opt into `:capture-minibuffer t`, which records whether the minibuffer remains
active, Ivy's index and text, and its selected candidate.  The recording shows that a
candidate click invokes Ivy's finish action, wheel moves the selection, and a click outside
the minibuffer leaves the session active.

## Re-recording

```sh
# once: install ivy into the gitignored cache
emacs --batch -Q --eval '(progn (setq package-user-dir (expand-file-name ".cache/ivy-elpa") package-archives (quote (("gnu" . "https://elpa.gnu.org/packages/")))) (package-initialize) (package-refresh-contents) (package-install (quote ivy)))'

# interactive cases: one fresh terminal Emacs per case
.agents/skills/port-from-emacs/assets/record-interactive.sh fixtures/ivy-interaction.cases.el fixtures/ivy-interaction.json
.agents/skills/port-from-emacs/assets/record-interactive.sh fixtures/undo.cases.el fixtures/undo.json
.agents/skills/port-from-emacs/assets/record-interactive.sh fixtures/windows.cases.el fixtures/windows.json
CASE_TIMEOUT=90 .agents/skills/port-from-emacs/assets/record-interactive.sh fixtures/consult.cases.el fixtures/consult.json

# batch command and kill-ring recordings
emacs --batch -Q -l .agents/skills/port-from-emacs/assets/capture.el fixtures/line-commands.cases.el fixtures/line-commands.json
emacs --batch -Q -l .agents/skills/port-from-emacs/assets/capture.el fixtures/kill-ring.cases.el fixtures/kill-ring.json
emacs --batch -Q -l .agents/skills/port-from-emacs/assets/capture.el fixtures/electric-pairs.cases.el fixtures/electric-pairs.json

# expand-region uses `execute-kbd-macro` so each listed action gets a snapshot and
# `last-command` has the same meaning as interactive use.  The recorder binds its
# fixture F5/F6 events to the editor keys H-e/H-E for Rust replay.
emacs --batch -Q -l fixtures/record-expand-region.el fixtures/expand-region.cases.el fixtures/expand-region.json

# multiple-cursors is loaded only from the repository-local cached package.  The recorder
# binds `mc/list-file` to a fresh TMPDIR file, so user custom run-once/run-for-all lists
# are not loaded; the package defaults are the oracle.
scratch=$(mktemp -d "${TMPDIR:-/tmp}/mc-record.XXXXXX")
TMPDIR="$scratch" emacs --batch -Q -l fixtures/record-multiple-cursors.el fixtures/multiple-cursors.cases.el fixtures/multiple-cursors.json
```

`execute-extended-command` is not recorded in the multiple-cursors batch fixture:
`execute-kbd-macro` cannot interact with its minibuffer before continuing the macro,
so its empty-command error is a recorder artifact. Its run-once behavior is covered by
a direct editor test instead.

Interactive recordings use a fixed 80-column by 24-line terminal frame (`TERM=xterm-256color`)
set by `record-interactive.sh`. Window snapshots record `window-edges` total edges in terminal
columns and lines, including decoration space rather than body edges.

## Dired recordings

Dired cases create an isolated tree in each recorder run directory: directories, fixed-size files,
dot/lock/autosave/backup files, an executable, and a symlink. Fixture files receive the fixed
`2026-01-02 03:04` mtime. Recorded output replaces the per-run parent with `<RUN>` and its fixture
with `<RUN>/fixture` (including home-abbreviated minibuffer paths); unrelated home paths become
`<HOME>`. Only the owner and group columns of anchored `ls -l` entries are normalized to
`user`/`group`, preserving file names and symlink ` -> target` text. Recent timestamps from files
created during a case are normalized to the fixed date. Dired snapshots opt into `:visible-text t`,
so `dired-hide-details-mode` invisible detail properties are excluded while the `▮` point marker
remains. Cases that change buffers additionally use `:capture-selected t` with `:capture-buffer`
to render the selected window's buffer at the instant of each snapshot; existing cases retain the
setup-buffer behavior unless they opt in.

### Dired quirks

- The details-visible snapshot includes GNU `ls` layout and normalized owner/group fields; its text is
  deliberately a recording rather than a hand-written listing expectation.
- Renaming onto an existing file prompts `Overwrite …? [Type yn!q or C-h]`; answering `n` restores
  the listing rather than signalling a command-loop error.
- Creating an existing directory reports `Cannot create directory …: file exists` as a message.

## Consult recordings

Consult cases opt into `:capture-vertico t` and enable `vertico-mode` in their setup. Consult's
preview hooks fail under Ivy, while Vertico is the user's real completion UI; the editor still uses
its Ivy-style display and the recordings provide Consult's command behavior. Vertico snapshots
contain `prompt`, `contents`, property-free `candidates`, `vertico_index`, and `vertico_total`.
Cases that need to observe previews also set `:capture-buffer t`.

Ripgrep is asynchronous. Its cases set `consult-async-min-input` to 3 and the refresh delay to
0.2 seconds, then wait 2 seconds after typing before snapshotting. Use `CASE_TIMEOUT=90` while
recording this group.

### Consult quirks

- `consult-ripgrep` inserts `#` as its initial minibuffer input; searches therefore appear as
  `#needle` in the recording.
- `consult-yank-pop` immediately after `C-y` follows `yank-pop`: no minibuffer opens and each
  successive `M-y` replaces the prior yank. Without a prior yank it opens `Yank from kill-ring:`
  and previews candidates.
- `consult-line` starts at the current line, previews the newly selected line in the source buffer,
  and restores the original point after `C-g`.

The matching fixture must be computed the way an ivy session does:
`(ivy--re-filter (ivy--regex-plus input) candidates)` with `case-fold-search` bound to
`(ivy--case-fold-p input)`. Plain `ivy--filter` outside a session uses `ivy--regex` and is wrong.

## Approved expand-region divergence

M9 S5 supersedes the Ruby and js-json-mode recording steps with strict, granular Tree-sitter candidates. Those cases retain their Emacs recordings and each carries `:diverge "user L7: granular syntax-tree expansion"`; the replay oracle skips only their recorded comparisons. Fundamental and text-mode cases remain the S2 oracle.

## Recorded quirks

- `fiachetti/move-line-or-region-down` does nothing when the line below the selected
  line or region is the final line without a trailing newline. The region case has the
  S5-approved `:diverge` marker for the editor's decided fix.
- `undo-tree-redo` restores `abc` at point-minimum after undoing a self-insert run;
  a redo attempted after typing on a new branch leaves that new text unchanged.
- At the beginning of undo-tree history `C-/` signals "No further undo information"; redo with
  nothing to redo (e.g. after typing on a new branch) signals "No further redo information".
  These are command-loop errors, recorded in `command_errors` (cases set `:capture-errors t`).
- In the Windows recording, `C-x 4 b` and `C-x 4 f` split right from one window with the configured
  thresholds, but from an already split frame each command adds another right-side window rather
  than reusing the visible other window. `C-x 0` on the sole window reports an error; winner's
  empty-history result is a message rather than a command-loop error.

## Known gaps

- The four `quit modified buffer y/n/bang/q` cases record `"outcome": "timeout"`: Emacs 31's save
  question did not consume the injected keys. Not needed: the user chose a single y/n question
  instead (odd/tasks/minibuffer-m2.md, S8 and L10).
- Find-file prompts contain the per-case run directory (`.cache/run/ivy-interaction/<n>/`); tests
  must compare the prompt relative to that directory.
- `M-x` candidates depend on Emacs's command list; only the prompt shape (`"3261 M-x "`) is meaningful.

## Theme (`theme.json`)

Resolved colors of the user's theme (doom-ir-black, bold and italic enabled) for the faces the
editor uses, including `hl-line` for global current-line highlighting. Record in a 24-bit color terminal frame; batch Emacs has no color display and the
theme's display-conditional specs would not apply (almost every color comes out nil):

```sh
script -qec "TERM=xterm-direct COLORTERM=truecolor emacs -nw -Q -l fixtures/record-theme.el" /dev/null
```

The recorder refuses to write unless `display-color-cells` is 16777216 (doom themes pick
different colors on 256-color displays); `display_colors` in the JSON records it.
