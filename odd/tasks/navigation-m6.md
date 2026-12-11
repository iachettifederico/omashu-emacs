# Clipboard and project navigation — milestone 6

System clipboard + M-y, and the user's project/search commands (~/.emacs.d/Readme.org § Completion
UI / Consult, § Global keybindings / Finding files, § Search and replace / Consult ripgrep).
Builds on main (M1-M5). Branch: feat/navigation-m6. Porting method: port-from-emacs.
Display stays ivy-style (minibuffer-m2): consult commands provide candidates, prompts and actions;
our completion engine shows them.

## Specs

- S1: System clipboard, Emacs defaults (the config does not change them): killing or copying text
  (C-w, M-w, C-k, H--) also sets the system clipboard; C-y inserts text copied in another program
  (when the clipboard changed since our last kill, it becomes the newest kill, like
  interprogram-paste-function). Wayland (the user's session).
- S2: "M-y consult-yank-pop". Consult's doc: "If there is a recent yank act like `yank-pop`." (C-y M-y
  replaces the yanked text with the previous kill, no prompt; repeated M-y keeps cycling).
  "Otherwise select string from the kill ring and insert it" (completion prompt with preview).
  Prompt, candidate order and cycling from recordings.
- S3: "(global-set-key (kbd "H-f") 'project-find-file)": find a file in the current project (the Git
  repository containing the current buffer's file, Emacs project.el's VC backend: tracked and
  untracked-but-not-ignored files), with completion; prompt and candidate format from recordings.
- S4: "(global-set-key (kbd "H-g") #'fiachetti/consult-ripgrep-project)" and
  "(global-set-key (kbd "H-G") #'fiachetti/consult-ripgrep-dir)": ripgrep the project root / the
  current buffer's directory, live while typing; candidates show file, line and text; choosing one
  opens the file at that line. Prompt, input syntax and candidate format from recordings.
  ripgrep runs as an asynchronous process: typing never waits for it (first external process in
  the editor: engine requirement "Async processes and external tools").
- S5: "("C-s" . consult-line)": search lines of the current buffer with completion; moving the
  selection previews the line in the buffer; RET jumps there; C-g returns to where point was.
  Prompt, candidate format and initial selection from recordings.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | — | inline: branch, feature document, mirror | |
| T2 | S2-S5 | record consult and project.el behavior (consult from ~/.emacs.d/elpa, ivy display) | |
| T3 | S1, S2 | system clipboard + M-y | |
| T4 | S3 | project root + H-f | |
| T5 | S4 | async process engine + ripgrep H-g / H-G | |
| T6 | S5 | consult-line C-s with preview | |
| T7 | S1-S5 | verify: tests, recordings replayed, independent verify (risk 4, 5), user hands-on check | |

## Log

- L1 (user, 2026-12-11): "yes" — to: "Do you want clipboard plus project navigation as the next
  milestone?" (clipboard + M-y; H-f, H-g/H-G, C-s). Other consult bindings in the config (C-c f
  consult-find, C-c r consult-ripgrep, C-c m consult-imenu, consult-buffer on C-x b) are not in scope.
- L2: T2 first attempt partial. Causes: consult's preview hooks fail under ivy-mode ("Symbol's function
  definition is void: nil", 6 timeouts) -> record with vertico, the user's real setup (our display is
  ivy-style; recordings supply consult's prompts, candidates and behavior); the fixture .gitignore
  contained a literal "\n" (ignored file not ignored); C-y M-y without a prompt is correct consult
  behavior (S2 rewritten from consult-yank-pop's docstring).
- L3: T2 done (fixtures/consult, 7 cases, vertico; deterministic; ivy/undo/windows recordings
  byte-identical after the recorder's opt-in :capture-vertico). Recorded strings:
  - M-y after C-y: no prompt, cycles "third kill" -> "second kill" -> "first kill". M-y without a
    yank: prompt "Yank from kill-ring: ", candidates newest first ("third kill", "second kill", "first kill").
  - project-find-file: prompt "Find file in <~-abbreviated root>/: ", candidates relative paths, untracked
    included, ignored excluded, order: "untracked.txt" ".gitignore" "README.md" "nested/deep/gamma.txt"
    "src/alpha.txt" "src/beta.txt".
  - consult-ripgrep: prompts "Ripgrep (Project <name>): " (project root) and "Ripgrep (…/<root>/src): "
    (directory); initial input "#"; min input 3, refresh delay 0.2 s; candidates "path:line:text"
    relative to the searched directory; RET opens the file at the line.
  - consult-line: prompt "Go to line: ", candidates are plain line text starting at point's line and
    wrapping around (initial index 0); moving the selection previews (point moves); RET stays; C-g
    restores the original point.
