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
- S2: "M-y consult-yank-pop": choose from the kill ring with completion and insert it; directly after
  a yank it replaces the yanked text. Prompt, candidate order and replacement from recordings.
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
