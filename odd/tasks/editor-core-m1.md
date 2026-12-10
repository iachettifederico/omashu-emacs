# Editor core — milestone 1 (walking skeleton)

Smallest slice that proves the architecture: Rust core, mruby config, GPU window.
Engine decisions live in `features.org` › Engine requirements. Porting method: `port-from-emacs` skill.

## Specs

- S1: Open a desktop window that shows a file ("a window opens, shows a file").
  `my-emacs <path>` loads the file into a buffer and draws it with a monospace font.
  A missing file opens an empty buffer that is created on save.
- S2: "lets you type": printable keys insert at point; Return inserts a newline;
  Backspace/Delete remove a character; arrow keys and C-a/C-e/C-f/C-b/C-n/C-p move point.
  Point is drawn as a cursor.
- S3: "and save": C-x C-s and H-s write the buffer to its file and show `Wrote <path>`.
  Writing is atomic (temp file + rename) so a failed save never truncates the file.
- S4: "loads an `init.rb` that binds a key to a Ruby command".
  At startup the editor evaluates `$XDG_CONFIG_HOME/my-emacs/init.rb` (or `--init <path>`).
  Ruby can define a command with a block and bind a key to it, e.g.:
  `Editor.command(:hello) { Editor.insert("hello") }` and `Editor.bind("C-c h", :hello)`.
  Pressing the key runs the block. A Ruby error is shown in the echo area, never crashes the editor.
- S5: GC safety: Rust never holds a Ruby value. Commands live in a Ruby-side registry,
  so mruby's GC keeps them alive; Rust refers to them by name only. A test runs a full
  GC between defining and calling a command.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: git init, devenv shell, cargo workspace skeleton | |
| T2 | S4, S5 | inline: mruby C shim + Rust FFI + GC test | |
| T3 | S2, S3 | inline: buffer (ropey), point, edits, atomic save + tests | |
| T4 | S2, S3, S4 | inline: key events, key sequences, keymap, command dispatch + tests | |
| T5 | S1, S2 | inline: winit + wgpu + glyphon window, text and cursor rendering | |
| T6 | S4 | inline: init.rb loading, end-to-end Ruby command via key | |
| T7 | S1–S5 | verify: run all tests, launch the window, smoke-test manually | |

## Log

- L1 (user, 2026-12-10): "yes, go ahead" — approving: "set up the engine plan and start on the first
  milestone (a window that opens, edits and saves a file, and loads an `init.rb` that binds a key
  to a Ruby command)".
- L2: Toolchain: no global Rust; devenv + direnv available (user's convention). nixpkgs mruby 4.0.0
  ships `libmruby.a` with MRB_WORD_BOXING. glyphon 0.12 → wgpu 30, winit 0.30.
- L3: FFI design: a small C shim wraps mruby macros so Rust never depends on `mrb_value` layout.
