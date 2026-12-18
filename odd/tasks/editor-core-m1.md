# Editor core — milestone 1 (walking skeleton)

Smallest slice that proves the architecture: Rust core, mruby config, GPU window.
Engine decisions live in `features.org` › Engine requirements. Porting method: `port-from-emacs` skill.

## Specs

- S1: Open a desktop window that shows a file ("a window opens, shows a file").
  `omashu-emacs <path>` loads the file into a buffer and draws it with a monospace font.
  A missing file opens an empty buffer that is created on save.
- S2: "lets you type": printable keys insert at point; Return inserts a newline;
  Backspace/Delete remove a character; arrow keys and C-a/C-e/C-f/C-b/C-n/C-p move point.
  Point is drawn as a cursor.
- S3: "and save": C-x C-s and H-s write the buffer to its file and show `Wrote <path>`.
  Writing is atomic (temp file + rename) so a failed save never truncates the file.
- S4: "loads an `init.rb` that binds a key to a Ruby command".
  At startup the editor evaluates `$XDG_CONFIG_HOME/omashu-emacs/init.rb` (or `--init <path>`).
  Ruby can define a command with a block and bind a key to it, e.g.:
  `Editor.command(:hello) { Editor.insert("hello") }` and `Editor.bind("C-c h", :hello)`.
  Pressing the key runs the block. A Ruby error is shown in the echo area, never crashes the editor.
- S5: GC safety: Rust never holds a Ruby value. Commands live in a Ruby-side registry,
  so mruby's GC keeps them alive; Rust refers to them by name only. A test runs a full
  GC between defining and calling a command.

- S6: Quit with C-x C-c (Emacs save-buffers-kill-terminal). Unmodified buffer: exit at once.
  Modified buffer (divergence until the minibuffer exists): echo
  "Buffer modified; C-x C-s to save, or C-x C-c again to quit without saving"; a second consecutive
  C-x C-c exits; any other command cancels. Closing the window still exits.
- S7: The space bar inserts a space (winit reports it as NamedKey::Space).
- S8: The window sets Wayland app_id / class "omashu-emacs" so compositors (Hyprland) can identify it.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: git init, devenv shell, cargo workspace skeleton | f6734ec |
| T2 | S4, S5 | worker: mruby C shim + Rust FFI + GC test | 3c2d46e |
| T3 | S2, S3 | worker: buffer (ropey), point, edits, atomic save + tests | 1c44245 |
| T4 | S2, S3, S4 | worker: key notation, keymaps, dispatcher, builtins + tests | db56ee6 |
| T5 | S1, S2 | worker: winit + wgpu + glyphon window, text and cursor rendering | e504ebe |
| T6 | S2, S3, S4 | worker: Editor wiring, init.rb, winit key conversion | bf4d00f |
| T8 | S6, S7, S8 | inline (worker stalled on a permission prompt): quit, space, C-g, app_id | 6d94e49 |
| T7 | S1–S8 | verify: 38/38 tests, clippy, hyprctl, user hands-on check | done |

## Log

- L1 (user, 2026-12-10): "yes, go ahead" — approving: "set up the engine plan and start on the first
  milestone (a window that opens, edits and saves a file, and loads an `init.rb` that binds a key
  to a Ruby command)".
- L2: Toolchain: no global Rust; devenv + direnv available (user's convention). nixpkgs mruby 4.0.0
  ships `libmruby.a` with MRB_WORD_BOXING. glyphon 0.12 → wgpu 30, winit 0.30.
- L3: FFI design: a small C shim wraps mruby macros so Rust never depends on `mrb_value` layout.
  - The shim MUST be compiled with the exact defines from `$MRUBY_PREFIX/lib/libmruby.flags.mak`
    (`-DMRB_USE_SET -DHAVE_MRUBY_IO_GEM -DMRB_USE_RATIONAL -DMRB_USE_COMPLEX -DMRB_USE_BIGINT
    -DMRB_USE_DEBUG_HOOK`): they change `mrb_state` layout. Link `-lmruby -lm`.
    `build.rs` must parse the `-D` flags from that file at build time, never hardcode them:
    devenv's nixpkgs gives a different mruby store path than the system one.
  - mruby 4.0 renamed compile contexts: `mrb_ccontext_new/free`, `mrb_ccontext_filename`
    (`mrbc_*` are macros). Errors land in `mrb->exc`.
  - Shape: one native host callback (Ruby calls `Editor.__host(name, *string_args)` → Rust
    closure → optional string result); everything else (`Editor.command`, `Editor.bind`,
    `Editor.insert`, the command registry hash) is a Ruby prelude evaluated at startup.
    Rust calls commands by name through a Ruby `Editor.__run(name)` that rescues errors.
- L4: `.envrc` writes are blocked by the session safety policy; run tools via
  `devenv shell -- <cmd>`. The user can add `.envrc` with `use devenv` themselves.
- L5: Skeleton committed by parent: `Cargo.toml`, `build.rs` (stub), `src/{lib,main,buffer,keys}.rs`,
  `src/ruby/mod.rs`. Each task owns its module files.
- L6: T2/T3 verified by parent: `cargo test` 10/10 pass (5 buffer, 5 ruby), clippy clean.
  Nix mruby 4.0 omits generated `mruby/presym/id.h`; `src/ruby/mruby/presym/id.h` defines the
  four `MRB_SYM_*` the shim uses via runtime interning (same symbol ids; a missing one fails to compile).
  Known noise: gcc `_FORTIFY_SOURCE` warning at -O0 in debug builds.
- L7: Slice boundary: commits f6734ec..06cbf08 (T1-T3, ~1000 lines incl. tests) form review slice 1;
  T4-T6 form slice 2. Added `src/render.rs` stub and `pub mod render` for T5.
- L8: T4/T5 verified by parent: `cargo test` 22/22, clippy clean. S1 visually confirmed from a
  screenshot: window "omashu-emacs — Cargo.toml" shows the file text and a block cursor at 1:1.
  Text looks small on the HiDPI monitor; revisit font scaling with the Font feature.
- L9: T6 verified by parent: `cargo test` 27/27, clippy clean, borrows released before Ruby calls.
  port-from-emacs oracle not used for M1 (walking skeleton, new Ruby API; Emacs messages pinned by T4 tests).
  Hyper is not reported by winit; tracked under features.org "Menu key as Hyper".
  T7 automated part done; interactive typing in the real window needs the user (no synthetic input on their desktop).
- L10 (user, 2026-12-10, after trying the window): "- space is not working
  - it opens in firefox, is that correct?
  - I don't know how to quit. Other than that it looks good so far"
  Diagnosis: render.rs key conversion has no NamedKey::Space arm (S7); no app_id set, Hyprland
  likely places the class-less window with Firefox (S8, to be confirmed by the user); no quit binding (S6).
- L11: T8 done inline after the worker stalled 30 min on an outside-worktree permission prompt.
  RED observed (missing `should_quit` / `convert_key`), GREEN: `cargo test` 38/38, clippy clean.
  Extra bug found and fixed: C-g ran `keyboard-quit` through Ruby ("Unknown command"); now echoes "Quit".
  S8 checked with hyprctl: class omashu-emacs, title "omashu-emacs — x.txt", grouped 0, opened on the current workspace.
- L12 (user, 2026-12-10): "everything works now" — hands-on check of S1-S8 in the real window passed.
  Milestone 1 complete. Review slices: 1 = T1-T3 (f6734ec..06cbf08), 2 = T4-T6 (56af165..1a2030e), 3 = T8 (6d94e49..).
