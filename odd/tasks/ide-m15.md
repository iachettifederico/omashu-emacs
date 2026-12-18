# IDE (M15)

Branch `feat/ide-m15`. Ports the IDE entries of `features.org`: direnv/devenv environments, the Ruby LSP
(LiveTyping) with hover popups, RSpec, snippets and the new Seeing Is Believing. Real Emacs records UI
behavior where it exists (port-from-emacs); external tools are replaced by stand-in executables in tests.

## Specs

- S1 direnv environment: "per-buffer environment loaded from the project's =.envrc=." User: "I'm using
  direnv and devenv, so we must take both into configuration". "devenv: used through direnv (=use devenv= in
  =.envrc=), so loading direnv covers it. Running =devenv up= / devenv tasks from the editor is out of scope."
  "Engine note: evaluating devenv can take seconds, so loading the environment must be async and cached per
  project; it must never block editing. Processes started from a buffer (LSP, rspec, ripgrep) must inherit
  that buffer's environment."
- S2 Ruby LSP (LiveTyping): "starts the LiveTyping standalone LSP for Ruby buffers at project root
  (=LIVETYPING_HOME= overrides the checkout path); runtime-aware completion/hover." (=eglot=,
  =fiachetti/eglot-live-typing-contact=.)
- S3 Ruby hover popups: "LSP hover docs in a popup at point (max 800x600 px, 0.6 s delay)." Keys: "=H-o h= help
  at point." (=eldoc-box=.)
- S4 RSpec: "run/rerun/toggle spec <-> source, verify file/all/single, rerun failed. Inside the screencasts
  project, uses the LiveTyping runner without Bundler; kills old compilation before rerunning." Keys (prefix
  =H-r=): "=r= rerun; =t= toggle; =v= verify; =a= / =H-a= verify all; =s= verify single; =f= run last failed."
- S5 Snippets: "snippets in prog/text/conf modes; recompile + reload on demand." Keys: "=<backtab>= expand;
  =C-<tab>= insert snippet; =S-<f7>= recompile." "Snippet sets in =~/.emacs.d/snippets=: adoc, dockerfile,
  emacs-lisp, fundamental, haml, html, js-ts, makefile, markdown, org, rhtml, rjsx, ruby-ts (largest), slim,
  snippet, web, yaml."
- S6 Seeing Is Believing (user): "something we need to add for ruby buffers is the ability to use seeing is
  believing. C-c C-c should run seeing is believing on the current buffer and H-; should add the `# =>` mark at
  the end of the line". "Runs in the buffer's project environment (direnv/devenv), like RSpec and the LSP."
  User (2026-12-17): "`# =>` should be properly aligned and leave at least 1 space at the end of the original
  line". Marks in a chunk of consecutive code lines share one column: one space past the longest line of the
  chunk; H-; realigns the chunk's marks; C-c C-c uses the same alignment (the gem's
  `--alignment-strategy chunk`).
- S7 Engine needs this milestone closes: buffer-local Ruby state (M13 L13: the buffer-local formatter hook,
  and the LSP formatter in the format chain), child-frame popups (S3), JSON-RPC and per-project environments
  ("Async processes and external tools": "spawn processes, stream output into buffers, JSON-RPC for LSP,
  per-project environment variables").

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | S1, S7 | worker: async cached direnv env per project; spawned processes inherit it | |
| T2 | S7 | worker: buffer-local Ruby state primitive; format chain picks the buffer-local formatter | |
| T3 | S2, S7 | worker: LSP client (stdio JSON-RPC): initialize, didOpen/didChange, completion (corfu source), formatting | |
| T4 | S3, S7 | worker: hover request + popup at point (0.6 s, max 800x600 px), H-o h | |
| T5 | S4 | worker: RSpec runner, compilation buffer, H-r keys | |
| T6 | S5 | worker: snippets (yasnippet format, user snippet dirs), expand/insert/recompile | |
| T7 | S6 | worker: Seeing Is Believing run + H-; marks with chunk alignment | |
| T8 | S1-S7 | verify, real-window checks, features.org, HANDOFF, cmp | |

## Log

- L1 (user, 2026-12-17, verbatim): "finish everything! don't ask me, just finish every single feature marked
  for implementing. Ignore the maybes and the dropped ones"
- L2 (parent): tools on this machine: ruby, ruby-lsp, direnv and rspec are installed; the seeing_is_believing gem
  and a LiveTyping checkout are not. The LSP command follows the user's config (LiveTyping at LIVETYPING_HOME);
  tests use stand-in executables (a scripted JSON-RPC server, a fake seeing_is_believing honoring the gem's
  flags, a fake rspec) and never touch real projects. UI behaviors (eglot/eldoc-box/rspec-mode/yasnippet/
  compilation buffers) are recorded from real Emacs with stand-ins where the tool itself is not needed.
- L3 (parent): order: T1 (env) and T2 (buffer-local state) first, since T3-T7 run processes in the buffer's
  environment and the LSP formatter plugs into the format chain.
- L4 (T3): no Emacs recording captures LSP wire behavior; the oracle is the LSP spec. Real Emacs records only the
  user-visible parts (the server command fiachetti/eglot-live-typing-contact builds, the mode-line indicator, how
  completion/formatting/hover results show). Tests drive a scripted fake server in Ruby (system ruby).
- L5 (correction to L2): LiveTyping is installed at the config default ~/ai/livetyping (exe/live-typing), with a
  fixture project ~/ai/live_typing_lsp_fixture. The command is the user's fiachetti/eglot-live-typing-contact:
  ruby <LIVETYPING_HOME or ~/ai/livetyping>/exe/live-typing --root <project-root> lsp, for ruby-mode and ruby-ts-mode
  (eglot-ensure). Deterministic tests use the fake server; one ignored smoke test runs real LiveTyping read-only.
- L6 (T6): snippets are yasnippet files. The editor reads them from its config dir (~/.config/omashu-emacs/snippets)
  first, then the user's ~/.emacs.d/snippets read-only as a fallback, so existing snippets work without copying. TAB
  never expands (the user's config unbinds it): <backtab> expands, C-<tab> inserts, S-<f7> recompiles. Embedded
  elisp `...` in snippets: support exactly what the user's snippets use (inventoried first).
- L7 (T5): RSpec oracle recorded. Quirk: with compilation-always-kill t the batch recording still showed the
  "A compilation process is running; kill it?" prompt (likely the setting not applying in the recorder). The user's
  features.org says "kills old compilation before rerunning", which is why the setting exists, so the editor kills
  the old run without a prompt.
- L8 (T6): the user has 286 snippets (fields 231, mirrors 62, transforms 44, embedded elisp 76 using 17 distinct
  expressions). All 17 fit a closed subset: buffer-file-name, buffer-name, file-name-nondirectory,
  file-name-sans-extension, downcase, capitalize, replace-regexp-in-string (Emacs regexp subset), length, >, if, let,
  or, yas-text/text, yas-choose-value (completing read), and the user's jeg2/camelize. The editor implements exactly
  that subset; anything else inserts nothing and reports the expression. No general elisp interpreter.
- L9 (T6): jeg2/camelize is not defined anywhere in the user's config (only the ruby-ts-mode "class test" snippet
  calls it), so it is a void function in their Emacs too. The editor reports it like any unsupported expression; no
  invented definition. Mention it to the user at the end.
- L10 (T7): SiB oracle recorded (gem 4.0.1). The user's Emacs has no SiB config, so the user's rule (M13 L7/L8)
  is the spec. Recorded: `--xmpfilter-style --alignment-strategy chunk` fills values but does NOT realign existing
  marks; the plain pass aligns with two spaces. So C-c C-c pipes the buffer through the gem (xmpfilter style, chunk,
  in the buffer's direnv env) for the VALUES, keeps its `# >>` (output) and `# ~>` (exception) lines verbatim, then
  the editor realigns every chunk of consecutive code lines carrying `# =>`: one column, exactly one space past the
  longest code text in the chunk. H-; adds `# =>` to the current line if absent and realigns its chunk without running
  the gem. A syntax error (exit 2) leaves the buffer unchanged and shows the gem's message.
- L11 (T7): the process engine had no stdin, stderr or exit status, which SiB needs. Extended ADDITIVELY:
  spawn() is unchanged; a new spawn_with_input adds them, so existing callers (rspec, lsp, direnv, compile) cannot
  change. Shared code => Risk item 3: an independent verify checks the preserve claim before the commit.
- L12 (T7, independent verify): plain spawn() is preserved (rspec is its only caller; lsp and direnv own their own
  processes). Two fixes before the commit: completion must not wait for an unrelated event (wake on stderr EOF plus
  short polling while input processes are live), and a buffer edited during the run keeps its text: the result is
  discarded with "Buffer changed while seeing_is_believing ran; result discarded".
