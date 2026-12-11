# Syntax highlighting — milestone 5

Engine requirement "Tree-sitter parsing" and feature "Tree-sitter modes" (features.org), plus Rust.
Builds on main (M1-M4). Branch: feat/syntax-m5.

## Specs

- S1: Languages. The user's config (§ Tree-sitter support) remaps Ruby, JSON, JavaScript, CSS, HTML,
  Nix and YAML to tree-sitter modes with `treesit-font-lock-level 4`; the user asked: "Add Rust to
  the list of languages please". Language chosen by file name: Ruby (.rb, Gemfile, Rakefile, .gemspec,
  .rake), JSON (.json), JavaScript (.js, .jsx — config: "JS and JSX select js-ts-mode"), CSS (.css),
  HTML (.html), Nix (.nix), YAML (.yml, .yaml), Rust (.rs). Other files stay unhighlighted.
- S2: Highlighting decides colors with each grammar's standard tree-sitter highlight queries
  (decided "Standard tree-sitter queries", L2), not Emacs's font-lock rules.
- S3: Colors come from the user's theme, `doom-ir-black` with bold and italic enabled (§ Appearance /
  Theme), recorded from real Emacs (face foreground, background, weight, slant of the font-lock faces
  and default) into a fixture, and mapped from tree-sitter capture names to those faces.
- S4: Incremental: edits update the syntax tree incrementally (tree-sitter edit + reparse) and only
  visible lines are highlighted per frame. Typing in a 4 MB Ruby file stays fast (same bound style
  as tests/undo_perf.rs).
- S5: Rendering draws colored spans (and bold/italic when the theme says so) without breaking the
  cell grid, cursor, region, windows or minibuffer (milestone 2 L13-L15 and milestone 4 rules).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S3 | inline: theme.json from a true-color frame | d330b2d |
| T3 | S1, S2, S4 | worker + parent perf diagnosis: syntax module | 54e4fd1 |
| T4 | S3, S5 | worker: theme mapping + colored rendering | 77c4fb6 |
| T5 | S1-S5 | verify: 129 tests, perf, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-11): "syntax higlyghting is a good next step. Add Rust to the list of languages please".
- L2: Finding: the user's Emacs has no tree-sitter grammars installed (treesit-language-available-p
  is nil for all eight languages), so their *-ts-mode remaps fall back to the regex modes. User chose
  "Standard tree-sitter queries (Recommended)" over porting Emacs's *-ts-mode rules or the regex modes.
- L3: T2 recorded fixtures/theme.json (37 faces). First attempt in batch was wrong (no color display:
  colors nil, default "unspecified-fg"); recorded in a 24-bit terminal frame instead, deterministic.
  Guard verified: with COLORTERM unset and TERM=xterm-256color the recorder refuses to write.
  Key colors: default #f6f3e8 on #000000, keyword #96CBFE, string #A8FF60, comment #5B6268,
  function-name #FFD2A7, type #FFFFB6, cursor #96CBFE, region #353535.
- L4: T3 (54e4fd1). Crates: tree-sitter 0.25.10, -ruby 0.23.1, -json 0.24.8, -javascript 0.25.0,
  -css 0.25.0, -html 0.23.2, -nix 0.3.0, -yaml 0.7.2, -rust 0.24.2, streaming-iterator 0.1.9.
  Edits reach the tree at the same two primitives as undo; reparse once per command with the old tree;
  rope-chunk callback (no copies). Overlap rule: innermost span wins, ties go to the later pattern.
  Perf (parent-measured, release): cost grows with the number of top-level nodes. Nested 4 MB Ruby
  0.17 ms/edit; 200 KB top-level classes ~1.2 ms/edit; 60 visible lines highlighted in 0.44 ms.
  Known limitation: huge flat files (4 MB of top-level comments) ~80 ms/edit, kept as an #[ignore]
  benchmark; fix = background parsing (concurrency, its own task). 123 tests, 1 ignored.
- L5: T4 (77c4fb6): capture->face table in src/theme.rs; UI colors from theme.json (default, cursor,
  mode lines, vertical-border, minibuffer-prompt, candidate = highlight); highlights requested only for
  visible window lines; bold/italic keep the cell grid (test). 128 passed, 1 ignored, smoke 124.
- L6 (user, 2026-12-11): "it works. What I'd like to change is in the minibuffer when I'm selecting the
  file the selected file has no contrast" (screenshot: light-blue row, near-white text). Cause: the
  candidate row uses `highlight`'s background (#96CBFE) with the default foreground (#f6f3e8);
  `highlight` pairs it with #1B2229. Fix: use the theme's own ivy-current-match face (recorded).
- L7: Fixed in a97b44f: recorded ivy-current-match (#2257A0, no foreground -> default #f6f3e8) and ivy
  match faces into theme.json (other faces unchanged); the selection bar and its text use that face;
  test asserts the exact colors and WCAG contrast >= 4.5:1 (about 7:1). 129 passed, 1 ignored.
- L8 (user, 2026-12-11): "it works" (highlighting) and, after L7, "yep, now's better". Milestone 5 complete.
  Follow-ups offered, not started: ivy matched-character faces (recorded), background parsing.
