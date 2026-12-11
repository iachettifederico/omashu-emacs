# More highlighted languages — milestone 8

Tree-sitter highlighting for Markdown and ERB templates (.html.erb), extending milestone 5.
Builds on main (M1-M7). Branch: feat/syntax-langs-m8.

## Specs

- S1: Languages. User request (L1): "I'd like to add org, md, json, yaml and .html.erb to the tree
  sitter languages". JSON and YAML already highlight since milestone 5. Org is deferred (L2). New:
  Markdown (.md, .markdown) and ERB (.html.erb; the user's config: `("\\.html\\.erb\\'" . web-mode)`).
- S2: Highlighting uses each grammar's standard tree-sitter highlight queries (milestone 5 S2):
  tree-sitter-md block + inline grammars (inline parsed over the block tree's `inline` nodes), and
  tree-sitter-embedded-template with HTML parsed over its `content` nodes and Ruby over its `code`
  nodes, both with the existing HTML and Ruby queries.
- S3: Colors come from the user's theme recorded from real Emacs (fixtures/record-theme.el):
  markdown-mode faces for Markdown captures and web-mode's block delimiter face for `<% %>`, since
  those modes open these files in the user's Emacs. HTML and Ruby inside ERB use the same faces as
  .html and .rb files. Fenced code blocks are not highlighted in their own language
  (markdown-mode's default markdown-fontify-code-blocks-natively is nil).
- S4: Incremental and viewport-only like milestone 5 S4: edits update every tree; typing in a large
  Markdown or ERB file stays fast.
- S5: Rendering keeps the cell grid, cursor, region, windows and line numbers intact (milestone 5 S5).

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S3 | inline: record markdown-mode and web-mode faces into theme.json | d7686d9 |
| T3 | S2, S4 | worker + parent perf fix: injection layers; Markdown | d9f6bfa |
| T4 | S2, S3 | worker: ERB (embedded-template + HTML + Ruby), per-language faces | d9f6bfa |
| T5 | S1-S5 | verify: independent verify + fix, perf bounds, user hands-on check passed | done |

## Log

- L1 (user, 2026-12-11): "everything looks good. Once we finish this slice, I'd like to add org, md,
  json, yaml and .html.erb to the tree sitter languages".
- L2: Org's tree-sitter grammar (milisims, archived; nvim-orgmode fork) does not parse inline markup,
  ships only example queries, and its Rust binding requires tree-sitter < 0.21. The user's Emacs
  highlights org with org-mode font-lock, not tree-sitter. Options offered: port org-mode's
  highlighting from Emacs recordings (recommended), compile the org grammar, or defer. User chose
  "Leave org for later".
- L3: T2 re-recorded fixtures/theme.json with markdown-mode and web-mode loaded: 24 new faces, existing
  faces unchanged. Confirmed in Emacs: .md opens markdown-mode; markdown-fontify-code-blocks-natively is nil.
- L4: T3/T4 (d9f6bfa). Worker built languages, layers, faces and tests (RED: Language::Markdown/Erb missing).
  Its perf test was rejected: it used a fenced-code-only Markdown file (no inline text) and moved the
  shared Ruby perf helper's typing point to end of file, weakening existing benchmarks; prose Markdown
  at 1 MiB took >120 s for 50 keystrokes (combined inline layer over every paragraph, rebuilt per key).
  Parent fix: inline Markdown is parsed lazily at highlight time, only for visible inline nodes; helper
  reverted. Measured: Markdown block reparse is ~15-100 ms per key at 1 MiB (tree-sitter-md's block
  scanner), ~7 ms at 200 KiB; ERB ~60 ms per key at 200 KiB, ~6 ms at 50 KiB. Bounds set per realistic
  size like the existing 200 KiB Ruby case: Markdown 200 KiB and ERB 50 KiB, 50 keys < 2 s, 60 visible
  lines < 20 ms. Suite exit 0, 215 passed, 2 ignored; smoke 124.
  Faces: headings markdown-header-face-1..6 (extra query patterns carry the level), markers
  markdown-header-delimiter-face, list/blockquote markers their faces, other markup markdown-markup-face,
  code blocks markdown-pre-face, code spans markdown-inline-code-face, URLs/links/titles/italic/bold their
  markdown faces; ERB delimiters web-mode-block-delimiter-face; HTML and Ruby inside ERB unchanged.
- L5: Independent verify (static; isolated copy blocked by tracked .claude/skills symlinks): S1, S2, S4, S5 met;
  S3 gap: inline link titles ([text](url "title")) matched only by the block query. Fixed in ba2daf6 by
  moving the pattern to the inline query; verifier probes committed as tests/syntax_m8_verifier.rs (title
  probe RED before the fix; ERB empty-range/recreation probe passes). Shared face mapping confirmed
  unchanged for existing languages; Cargo.lock adds only the two MIT grammars. Suite exit 0.
- L6 (user, 2026-12-11): "the colors look beautifully" (hands-on check of Markdown and ERB colors).
