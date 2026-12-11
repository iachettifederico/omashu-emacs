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
| T3 | S2, S4 | inline: injection layers in syntax.rs; Markdown | |
| T4 | S2, S3 | inline: ERB (embedded-template + HTML + Ruby) and per-language face mapping | |
| T5 | S1-S5 | verify: tests, perf, user hands-on check | |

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
