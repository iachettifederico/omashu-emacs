//! omashu-emacs core library. Modules are filled in by milestone-1 tasks
//! (see odd/tasks/editor-core-m1.md).

pub mod backup; // M12 S4: Emacs-style versioned backups
pub mod buffer; // M1 T3
pub mod clipboard; // M6 T3: system clipboard integration
pub mod corfu; // M14 T7: bounded in-buffer completion popup
pub mod dired; // M7 T3
pub mod direnv; // M15 T1: directory listing
pub mod electric; // M9 S1: recorded electric pairs
pub mod elisp_subset; // M15 S5: closed embedded-elisp evaluator
pub mod expand_region; // M9 S2: semantic region expansion history
pub mod git; // M11 T3: asynchronous Git process queue and Magit-style logs
pub mod hover; // M15 S3: delayed LSP hover child-frame popup
pub mod magit; // M11 T4: asynchronous status sections
pub mod lsp; // M15 T3: non-blocking JSON-RPC language-server transport
pub mod marginalia; // M14 T4: display-only completion annotations
pub mod buffers; // M2 T3: buffer list
pub mod completion; // M2 T5: ivy-style completion engine
pub mod editor; // T6
pub mod icons; // M7 T7: display-only Dired Nerd Font icons
pub mod invisible; // M16 S1: display-only source ranges for links and folding
pub(crate) mod indent_bars; // M13 S14: private indentation-guide render metadata
pub mod keys; // T4
pub mod killring; // M3 T5: internal kill ring
pub mod minibuffer; // M2 T4
pub mod mouse; // M10 T2: front-end-independent mouse gestures: modal input
pub mod org; // M16 S1: base Org fontification and outline parsing
pub mod org_export; // M16 S6: recorded Org HTML export
pub(crate) mod org_babel; // M16 S4: Babel source-block evaluation
pub mod org_modern; // M16 S3: org-modern display replacements
pub mod multiple_cursors; // M9 S3: fake cursor state and marker updates
pub mod render; // T5
pub mod save_place; // M12 S6: persisted file cursor positions
pub(crate) mod scratch; // M12 S7: Ruby scratch evaluation ranges
pub mod snippets; // M15 S5: yasnippet loading and expansion
pub mod server; // M12 S12: private editor server and client protocol
pub mod sib; // M15 S6: Seeing Is Believing annotation alignment
pub mod show_paren; // M13 S2: point-local matching delimiter display
pub(crate) mod revert_diff; // M12 S5: fileio.c REPLACE point/mark mapping on file reverts
pub mod project; // M6 T4: Git project discovery
pub mod recentf; // M14 T1: persistent Consult recent-file source
pub mod process; // M6 T5: asynchronous external processes
pub mod ripgrep; // M6 T5: Consult-compatible ripgrep command construction
pub mod rspec; // M15 S4: recorded RSpec runner and spec/source mapping
pub mod ruby; // T2
pub mod syntax; // M5 T3: incremental Tree-sitter parsing and query highlights
pub mod theme; // M5 T4: recorded Emacs theme and capture mapping
pub mod transient; // M11 T6: transient popup menus
pub mod trash; // M11 T5c: freedesktop.org trash for Magit untracked discard
pub mod undo; // M3 T6: per-buffer branching undo
pub(crate) mod undo_visualizer; // M13 S4: undo-tree text diagram
pub mod undo_persist; // M13 S4: versioned undo history persistence
pub mod windows; // M4 T3: frame-level window tree
pub(crate) mod wgrep; // M14 T6: writable grep exports
pub mod which_key; // M13 S10: delayed key-continuation popup
pub mod wrap; // M12 S9: visual word-wrap layout
