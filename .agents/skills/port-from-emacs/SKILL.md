---
name: port-from-emacs
description: "Trigger: port feature, reimplement Emacs feature, engine part, next feature from features.org. Port Emacs behavior to the Rust/mruby editor using real Emacs as test oracle."
license: Apache-2.0
metadata:
  author: "fiachetti"
  version: "1.0"
---

## Activation Contract

Load when porting any `features.org` entry (engine requirement or feature) into the
Rust core or mruby config layer. Do not load REA or craft-anything for this: Emacs
and every package used are open source.

## Hard Rules

- `~/.emacs.d` is read-only. Never edit, tangle, or byte-compile the user's config.
- Expected behavior comes from recordings of real Emacs (`assets/capture.el`), never
  from hand-written expectations. Record before implementing.
- Every case in the spec is recorded; the test suite replays all recordings.
- A deliberate divergence from Emacs (`features.org` notes, user decisions) is marked
  `:diverge "<reason>"` on the case, quoted in the spec, and confirmed by the user.
- A quirk found while recording (surprising Emacs output) is reported to the user,
  who decides: keep it, or mark it `:diverge`. Never fix it silently.
- Command-level features go in Ruby (mruby); hot paths stay in Rust (see
  `features.org` › Extension/config language).
- Update the entry's keyword in `features.org` (`IN-PROGRESS`, then `DONE`).

## Decision Gates

| Behavior lives in | Read |
|---|---|
| User config | `~/.emacs.d/Readme.org` section named in `features.org` |
| Package | `~/.emacs.d/elpa/<package>-<version>/*.el` |
| Emacs Lisp core | `emacs --batch --eval '(princ (find-library-name "LIB"))'` |
| Emacs C core | Not installed locally: ask the user before fetching Emacs source |

## Execution Steps

1. Read the `features.org` entry and its notes; mark it `IN-PROGRESS`.
2. Read the source per the gates. List the rule's examples, boundaries and errors.
3. Write `fixtures/<feature>.cases.el` (format in `references/workflow.md`).
4. Record: `emacs --batch -Q -l .agents/skills/port-from-emacs/assets/capture.el fixtures/<feature>.cases.el fixtures/<feature>.json`.
5. Review the recordings; report quirks and errors to the user (Hard Rules).
6. Write the spec in the feature document, quoting each case's before/after.
7. Implement test-first: replay the recordings against the new editor; RED, GREEN.
8. Mark the entry `DONE` only when every recording passes.

## Output Contract

Return: the feature, files changed, cases recorded / passing, quirks found and the
user's decision on each, divergences, and the `features.org` status change.

## References

- `references/workflow.md` — case file format, marker notation, recording schema, edge-case checklist.
- `assets/capture.el` — the Emacs recorder (oracle).
