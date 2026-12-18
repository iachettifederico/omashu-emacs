# Dired — milestone 7

The user's dired setup (~/.emacs.d/Readme.org § Dired) plus Emacs's standard browsing and file
operations. Builds on main (M1-M6). Branch: feat/dired-m7. Porting method: port-from-emacs.

## Specs

- S1: Listing exactly as the config makes it: "(setq dired-listing-switches "-aBhl
  --group-directories-first")" (directories first, no backup files), "(add-hook 'dired-mode-hook
  #'dired-hide-details-mode)" (details hidden by default; `(` toggles them), header line with the
  directory. Opened by C-x C-f on a directory, C-x d, or RET on a directory. Exact visible text from
  recordings (owner/group and dates normalized in fixtures).
- S2: Navigation: RET opens the file or directory at point, `^` goes up, "(put
  'dired-find-alternate-file 'disabled nil)" (`a` opens in the same buffer, replacing the dired
  buffer), the user's `fiachetti/dired-top` / `fiachetti/dired-bottom` on M-< / M-> ("Jump to first
  real file" / "Jump to last file"), `n`/`p` and C-n/C-p move by line, point stays on file names.
- S3: Refresh: `g` re-reads the directory; "auto-revert-mode" in dired buffers with
  "auto-revert-verbose nil" (changes on disk appear without a message).
- S4: Marks and operations (user decision L2, "Browse + file operations"): `m` mark, `u` unmark,
  `U` unmark all, `d` flag for deletion, `x` delete flagged, `D` delete marked or at point, `+` create
  directory, `R` rename/move, `C` copy — prompts, confirmations ("yes or no" where Emacs asks) and
  messages exactly as recorded. Operations act on marked files, else the file at point.
- S5: Omit mode ON by default (user: "on by default, with one obvious toggle key"), pattern
  "(setq dired-omit-files "^\\.?#\\|^\\.$\\|^\\.[^\\.]")" (hides #autosave#/.#lock files, `.` and
  dotfiles, keeps `..`), "(setq dired-omit-verbose nil)"; toggled with H-. in dired buffers (user
  decision L2; shadows the global H-. mc/mark-next-like-this only in dired). A header hint shows how
  many entries are hidden (user request in features.org; not an Emacs feature, decided by the user).
- S6: `/` dired-narrow: "(use-package dired-narrow :bind (:map dired-mode-map ("/" . dired-narrow)))":
  type to filter the listing live; RET keeps the filter, C-g restores; behavior from recordings.
- S7: Look: diredfl colors with the user's overrides ("diredfl-dir-name" #66d9ef normal,
  "diredfl-file-name" #f8f8f2, "diredfl-symlink" #fd971f italic, "diredfl-exec-priv" #a6e22e,
  "diredfl-read-priv" #f92672, "diredfl-write-priv" #fd971f) and nerd-icons before names
  ("nerd-icons-dired-mode"; icon font FiraCode Nerd Font Mono per § Appearance / Nerd icons).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S1-S6 | 2 worker rounds + parent checks: dired recordings | a995d35 |
| T3a | — | worker: major modes, read-only buffers, mode-local keymaps | 457f6c1 |
| T3 | S1 | worker + parent main.rs: directory listing | b7b5c4b |
| T4 | S2, S3 | worker + parent harness fix: navigation, g, auto-revert | ff8b54a |
| T5 | S4 | worker + parent fixes: marks, operations, safety tests | c6928aa |
| T6 | S5, S6 | worker: omit toggle, hint API, dired-narrow | 609ed84 |
| T7 | S7 | worker (3 rounds): diredfl colors + nerd icons | 8c22b1a |
| T9 | S1-S7 | worker + parent tests: fixes from independent verify (L14) | 4f10a77 |
| T10 | S2, S3, S7 | worker + parent recording fix: hands-on fixes (L16) | ac2d7f1 |
| T11 | S1, S7 | 2 workers: free-space header, per-folder icons, line numbers | 6c45117 |
| T8 | S1-S7 | verify: 204 tests, 20 dired recordings, independent verify + fixes, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-11): "yes" — to "Do you want dired next?".
- L2 (user): scope "Browse + file operations (Recommended)"; omit toggle "H-.".
- L3: T2 recordings (fixtures/dired, 20 cases, all returned, deterministic, no home path or user name;
  owner/group -> user/group, run dir -> <RUN>). Visible listing (details hidden, omit on):
  "  <RUN>/fixture:" then "  ..", "  alpha-dir", "  beta-dir", "  empty-dir", "  alpha-link -> ",
  "  alpha.txt", "  beta.txt", "  run.sh" (directories first; omit hides ".", dotfiles, "#autosave#",
  ".#lock"; the backup "foo~" is excluded by -B). Details shown: "  drwxr-xr-x 2 user group 4.0K Jan  2
  2026 alpha-dir". Parent checks: "alpha-link -> " with the arrow but no target is real Emacs 31 (verified
  with invisible-p in a fresh dired buffer, not a recorder artifact). The interactive recorder renders
  Emacs's mark as ◆ even when the region is inactive; dired's mark is irrelevant to the listing, so the
  dired replay ignores ◆ in dired snapshots (documented normalization, not a weakened check).
- L4: T2 (a995d35): after the recorder changes (:visible-text, :normalize) ivy-interaction, undo, windows,
  consult, line-commands and kill-ring re-record byte-identical to HEAD.
- L5: T3 worker stopped: the `^` recording listed the recorder's own run directory (environment-dependent).
  Parent moved the fixture into its own parent (.cache/dired-parent/fixture) and replaced a today-only
  date normalization ("Dec 11 HH:MM") with any recent-format date. The re-recording then exposed four
  recorder defects: (1) the owner/group regex corrupts symlink lines with details shown
  ("alpha-link -> alpha.txt" became "user group alpha.txt"); (2) snapshots read the buffer current at
  setup, not the selected window's buffer after `^`/RET/`a`; (3) two runs differ (line 656);
  (4) 4 lines still contain /home/, the user name or "dired-parent". Sent to a recorder-fix worker.
- L6: Dired oracle fixed (036bf4c): owner/group normalization anchored to ls -l columns (symlink line intact:
  "alpha-link -> alpha.txt" with details shown); :capture-selected snapshots the selected window's buffer
  (RET, ^, a); a race in "create existing directory error" fixed with :wait 1; ~-abbreviated paths
  normalized; parent omits "." too because omit is now enabled from dired-mode-hook (every dired buffer,
  S5). Two runs byte-identical, 20/20 returned, no /home/, user name or "dired-parent" in the JSON;
  ivy-interaction, undo, windows, consult byte-identical to HEAD (consult needed one retry: rg result
  order is asynchronous). Parent view: "  <RUN>:" / "  .." / "  fixture".
- L7: T3+T4 worker: two rounds built the dired replay (tests/dired_replay.rs, fixture tree with the parent
  and fixed mtimes; RED: C-x d undefined) but wrote no editor code. Committed the harness (the test is
  expected to fail until T3/T4 land). Split the rest into narrow tasks: T3a engine (major modes,
  read-only buffers, mode-local keymaps), T3b listing, T4 navigation.
- L8: T3 listing (b7b5c4b): C-x d; `ls -aBhl --group-directories-first` via reader thread + timeout; two
  materialized text forms (details hidden / shown) so no hidden columns exist in drawn text and the cursor
  cannot drift; omit on by default; 3 listing replays GREEN, 17 navigation/operation cases skipped
  (T4/T5/T6). 10,000-entry directory well under the bound (whole test 0.38 s). Parent: `omashu-emacs <dir>`
  opens dired (Editor::dired, main.rs). 169 passed, 2 ignored; smoke 124 for a dir and a file.
- L9: T4 (ff8b54a): 10 dired recordings replay (listing + navigation + refresh); auto-revert polls the
  directory mtime at most once a second on tick and re-lists only on change. Parent fix: the worker
  aligned one case's snapshots by name (snapshot_offset for "point and next previous movement");
  replaced by a data-driven rule (one extra snapshot = initial state, compared before any key; other
  count mismatches are errors), which also checks the initial listing. 171 passed, 2 ignored.
- L10: T5 operations (4cc562c): all 8 operation recordings replay (prompts, messages, errors, filesystem
  trees). Emacs edits the listing in place (rename keeps the line, copy inserts near point, delete
  removes the line; only g re-sorts). Parent fixes: (1) move_dired_to_entry now updates the selected
  window's point (windows keep their own point; the stale one was restored); (2) after delete, point
  keeps its line number (the line that replaced the deleted one) - the worker chose the next *entry*,
  which can be a file hidden by omit (no line). Non-empty directories are refused (no recursive-delete
  recording). Safety tests pending.
- L11: T5 safety tests (c6928aa): symlink delete keeps target; no/C-g leave the tree byte-identical; copy and
  rename into a subdirectory; non-empty directory refused; g re-sorts. Marks survive g (unrecorded;
  documented by a test).
- L12: T6 (609ed84): all 20 dired recordings replay, 0 skips. H-. toggles omit per buffer; narrow is a literal
  case-sensitive substring filter (RET keeps, C-g and g restore); Editor::dired_header_hint() gives the
  display-only suffix " (N hidden — H-. to show)" (renderer draws it in T7).
- L13: T7 (8c22b1a): 14 diredfl faces recorded in the true-color frame with the user's overrides (theme diff
  limited to new entries); line-part classification via a read-only per-line decoration API (viewport
  only); icon mapping from nerd-icons in Emacs (dir U+E6AD, .txt U+F15C, .rb U+EB48, .rs U+E7A8, .sh
  U+E795, fallback U+F016). Parent caught that the worker suppressed icons whenever the Nerd font's
  advance differed from the cell — always the case here (12.3 px vs 10 px), so the user would never have
  seen icons; now icon spans use a scaled per-span font size (16.25 px) so each icon is exactly one cell
  (RED: drift to 33.8 px instead of 30 px). Header hint drawn display-only. Also removed the unused
  Finished payload in src/process.rs and simplified duplicated test branches (clippy clean apart from
  unused test-harness helpers). 182 passed, 2 ignored.
- L14: Independent verify (static; isolated copy blocked by the tracked .claude/skills symlinks) found:
  data loss/crash - (1) opening dired overwrites an existing buffer with the same name (even a modified
  file buffer); (2) RefCell double borrow when omit hides the entry at point (editor.rs:994); (3) hidden
  (omitted/narrowed) marked files are acted on (Emacs omit deletes those lines, so their marks do not
  count); (4) batch delete removes files before a later item is refused; (5) dangling-symlink
  destinations skip the overwrite question and copy writes through them. Behavior - (6) regular names
  containing " -> " parsed as symlinks (use the mode string); (7) ls gets the directory without "--";
  (8) R/C with several marked files silently do nothing (Emacs prompts for a target directory);
  (9) an existing directory destination should become dir/basename. Test debt - the unchanged-tree
  helper ignores contents; the dired harness still dispatches actions by case name. Added T9.
- L15: T9 (4f10a77): all 9 code findings fixed; each has a test that FAILS on the pre-fix src (parent ran
  the new tests with src/ checked out from before the fixes): buffer collision and hidden marks
  (worker), omit crash ("RefCell already mutably borrowed" at editor.rs:994), batch delete, dangling
  destination, arrow names, ls "--", multiple marks, directory destination (parent, tests/
  dired_safety_l14.rs, tests/dired_ls_args.rs). Unchanged-tree helper now compares contents and link
  targets. Assumed wording "Rename * [N files] to: " / "Copy * [N files] to: " (not recorded).
  Remaining debt: the dired harness dispatches actions by case name. Full suite green.
- L16 (user, 2026-12-11, hands-on): "it's very slow, the icons are on the right and there's no
  highlighting on the current file". Parent measurements (release unless noted): dired keypress 7.7 µs,
  frame layout 16 µs, shaping 40 lines with icons 0.38 ms (4.3 ms debug), 0 redraws while idle
  (opt-in OMASHU_EMACS_FRAME_STATS=1 counter added) - no redraw loop, cause still unknown. Findings:
  icons are placed at decoration.name.start, likely in details-shown coordinates; current-line
  highlight is the user's global-hl-line-mode (features.org Interface tweaks), never implemented;
  Editor::next_deadline ignores dired auto-revert, so in the real window auto-revert never runs.
  Added T10.
- L17: T10 (ac2d7f1): icons were placed using details-shown coordinates (hidden view now uses the
  materialized name range: icon at column 2, name at 4; tested with details and a split window);
  selected-window current-line rectangle (global-hl-line-mode); next_deadline includes dired
  auto-revert; OMASHU_EMACS_FRAME_STATS=1 prints per-phase averages/maxima. Parent fix: the worker
  hand-wrote hl-line "#1c1f24" into theme.json (the recorder never produced hl-line: the face only
  exists once the hl-line library is loaded). Recorder now loads hl-line; the real recording is
  #121212, and line-number-current-line gains background #121212 (doom-ir-black inherits it when
  hl-line is loaded, as in the user's Emacs). Slowness cause still unknown; asked the user to run with
  frame stats. 196 passed, 2 ignored.
- L18 (user, 2026-12-11): screenshot of their real Emacs ("emacs feels much much faster and it looks
  like this"), then, with our release build: "done, feels much faster". Cause of the slowness: debug
  builds of the rendering dependencies. Parent: [profile.dev.package."*"] opt-level = 2 so cargo run is
  fast too. Visual gaps from the screenshot: line numbers (global display-line-numbers), the dired
  header free-space suffix "(20 GiB available)" (dired-free-space = first; display-only, absent from
  buffer text, so recordings never showed it), per-folder icons (nerd-icons-icon-for-dir by name and
  kind: code U+F44F, Desktop U+F4A9, Documents U+F19F6, Downloads U+F024D, .config U+E5FC; git repos
  differ). Added T11.
- L19: T11 part 1 (9c4346d): free space via df -Pk (bounded 250 ms, once per listing read), Emacs format
  (file-size-human-readable BYTES (quote iec) " " "B") -> "20 GiB"; header order: free space, then the
  hidden-count hint. Folder icons from nerd-icons-dir-icon-alist (Downloads U+F024D, code U+F44F, Desktop
  U+F4A9, Documents U+F19F6, .config U+E5FC, git repo U+F0401, symlinked dir U+E0ED, plain U+E6AD),
  classified once per listing read. Dev builds now optimize dependencies (4 MB nested edits: 147 ms -> 39
  ms in debug). Line numbers pending.
- L20: parent re-verification after the cargo-clean race: suite exit 0, 199 passed, 2 ignored; smoke 124.
  The commits made during the race contained the worker-verified code and are good.
- L21: T11 line numbers (6c45117): gutter recorded from a terminal Emacs frame with display-line-numbers-mode
  ((line-number-display-width) after redisplay): number width 2 for 9 and 10 lines, 3 for 99/100, 4 for
  1000, plus one leading pad and one separating space; width follows the largest visible line number per
  window. Text, cursor, region, hl-line (text area only), dired icons and syntax spans shift by the gutter;
  mode line, minibuffer and echo area unchanged; current-line number uses line-number-current-line.
  Parent ran the suite after the worker's last test fix: exit 0, 203 passed, 2 ignored; smoke 124.
- L22 (user, 2026-12-11): "when I search for a file and I try to open `.` it should open the directory in
  dired". Fixed in 04a8379: RET on "./" opens dired (ivy finishes with the directory); "../" still moves the
  prompt up. The milestone-2 test asserting "./ stays" encoded the pre-dired assumption and was updated.
- L23 (user, 2026-12-11): "everything looks good. Once we finish this slice, I'd like to add org, md, json, yaml
  and .html.erb to the tree sitter languages". Milestone 7 complete (JSON and YAML already highlighted
  since milestone 5; org, Markdown and .html.erb are the next milestone).
- L24 (user, 2026-12-11): "if we're on dired and I hit C-x C-f, it should start looking from the directory
  we have in dired". Fixed in 7d70a33: current_directory() (Emacs default-directory) prefers the dired
  buffer's directory, so C-x C-f, C-x 4 f, C-x d, H-f project root and H-G ripgrep all start there.
  RED: prompt showed "Find file: ~/code/omashu-emacs/".
- L25 (user, 2026-12-11): "wouldn't be a better solution to set the current directory when we open dired?"
  then "yes, please". Done in deb76f8: Buffer::default_directory (Emacs's buffer-local default-directory) is
  set when a buffer is created (file: its directory; dired: the directory shown) and inherited by new
  buffers (C-x b newname, *scratch*, *Messages*); current_directory() just reads it (process cwd only for
  buffers with none). The process working directory is never changed (shared by all buffers, child
  processes and parallel tests). 209 passed, 2 ignored.
- L26 (user, 2026-12-11): "Change the omit mode to use `.` instead of `H-.` and then you can commit".
  Omit toggles with `.` in dired buffers (mode-local; shadows Emacs's dired-clean-directory there, and `.`
  still self-inserts elsewhere); the header hint reads "(N hidden — . to show)". Supersedes L2's H-. choice.
