# my-emacs

A personal editor rebuilt from the user's Emacs configuration: Rust core, mruby
(Ruby) for configuration, desktop window first. `features.org` is the feature
inventory and status tracker; `~/.emacs.d/Readme.org` is the source config (read-only).

See `HANDOFF.md` for the current state and new-machine setup.

## Project skills

| Skill | Use for | Path |
|---|---|---|
| `port-from-emacs` | Porting any `features.org` entry, with real Emacs as test oracle | `.agents/skills/port-from-emacs/SKILL.md` |
| `reverse-engineer-anything` | Shipped binaries only; not for open-source Emacs code | `.agents/skills/reverse-engineer-anything/SKILL.md` |

## Completion rule

The user (2026-12-15): "any emacs feature that uses Ivy it should use ivy in the new emacs". This editor's
minibuffer is Ivy-style (M2 decision; their current Emacs uses Vertico + orderless, ~/.emacs.d/Readme.org:705-737).
Any feature whose Emacs counterpart prompts with completion (`completing-read`, `read-file-name`, and similar)
must use this editor's Ivy minibuffer, with the candidates,
order and default the Emacs command supplies. Record such prompts with Ivy loaded; `:no-ivy` only when that is
impossible, and say so in the feature document's Log.
