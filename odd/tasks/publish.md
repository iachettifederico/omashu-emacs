# Publish omashu-emacs

Make the repository public and installable from Nix with a Cachix binary cache, the way omashu-camera was
published (flake package/app/overlay/module, README install recipe plus agent checklist, MIT, CI pushing to Cachix).

## Specs

- S1 (user): "I want you to do what we did with omashu-camera: publish the repo, update the readme, I added cachix and
  now I can install it from there".
- S2 Cache: "omashu-emacs (make it public)": CI pushes to omashu-emacs.cachix.org; the user makes the cache public and sets
  the CACHIX_AUTH_TOKEN repo secret (never handled by the agent).
- S3 Branches: "Delete merged, keep wip": delete the 6 merged feat/* branches on origin, keep wip/word-wrap.
- S4 Bundled skill: "move those tasks to the global gentle-shell context, then remove and scrub from history. I want
  the tasks available, not just for this project".
- S5 License: MIT.

## Tasks

- T1 S4 Move .agents/skills/reverse-engineer-anything into omashu_os config/agent-skills (gentle-shell-config link).
- T2 S4 Remove it from the repo (AGENTS.md row too) and scrub it from all history; force-push main and wip/word-wrap.
- T3 S3 Delete the 6 merged remote branches.
- T4 S1 flake.nix: package (mruby, runtime libs wrapped, .desktop entry), app, overlay, NixOS/home module, checks;
  nixConfig with the omashu-emacs cache.
- T5 S2 CI: clippy + nix flake check/build + cachix push (gated on the secret).
- T6 S1/S5 README (install recipe, agent checklist, CI badge) + LICENSE (MIT).
- T7 S1 Make the repo public; verify install from the GitHub URL; cache hit once the user's secret is set.

## Log

- L1 (user, 2026-12-18): "I want you to do what we did with omashu-camera: publish the repo, update the readme, I added
  cachix and now I can install it from there"
- L2 (user answers): cache "omashu-emacs (make it public)"; branches "Delete merged, keep wip"; skill "move those tasks to
  the global gentle-shell context, then remove and scrub from history. I want the tasks available, not just for this
  project"; license "MIT".
- L3 (parent): pre-publish privacy scan of all history: no home paths or secrets; "password"/"api_key" hits are the
  sudo-edit feature and skill docs. The owner's full name appears once in an old fixture, but every commit's author
  metadata already carries name and email (same as omashu-camera), so no extra history rewrite for it.
- L4 (T2/T3): skill scrubbed from all local history (both .agents/skills/reverse-engineer-anything and the tracked
  .claude/skills symlink; 0 commits touch either path); backup bundle /tmp/omashu-emacs-pre-scrub.bundle. The 6 merged
  remote branches were deleted (user approved). The force-push of main and wip/word-wrap is blocked by the Gentle AI
  guard even with approval and pinned leases, so the user runs it (exact command in the final report).
- L5 (T4-T6): delegated to one worker (flake, CI, README, LICENSE) using the omashu-camera files as the template; the
  cache public key is a placeholder until the user creates the public cache.
- L6 (user, 2026-12-18): "before doing that, I'd like to choose a better name, let's call it omashu-emacs (at least for
  now). Change every name in the repo and then we should run the skill for renaming gentle-shell projects (but I don't
  know if I can do it from inside the project)"
- L7 (user answers): mapping "Yes, exactly that" (omashu-emacs->omashu-emacs incl. binaries/flake/cache, omashu_emacs->
  omashu_emacs, OMASHU_EMACS->OMASHU_EMACS, "Omashu Emacs"->"Omashu Emacs", folder ~/code/omashu-emacs); data dir "Move to
  ~/.omashu-emacs"; cache "I haven't created the cachix cache yet" (so it will be omashu-emacs); history docs "Rename
  everything". GitHub repo rename not yet confirmed: ask with the force-push; session 2 passes the Engram project
  explicitly. Process: rename-project skill (session 1 here: commit, copy, Engram migration, handoff; session 2 in the
  new dir).
- L8 (user, 2026-12-18): "ok, fix all of that, then cmp" (README still on the old URL, unpushed flake, private repo,
  empty cache, old names). Session 2 rename done mechanically (MY_EMACS, my_emacs, my-emacs, My Emacs; client binary
  file renamed); the orderless oracle keeps its recorded `~/code/my-emacs` path and `~/c/m-e` input (recorded data,
  not a project name). Suite exit 0, clippy unchanged (165). Push blocked: local main is the scrubbed history (446
  ahead / 443 behind origin), so it needs the user's force-push before the repo goes public.
- L9 (user, 2026-12-18): "ok, finish preparing this repo for nix installation as we did with the other omashu-*
  repos". Compared with omashu-camera and omashu-voice: CI clippy runs `-D warnings` but 165 dead_code warnings in the
  shared tests/support helpers (each test binary uses a subset; lib/bins had 0) would fail it, so each support file
  allows dead_code; `cargo clippy --all-targets --locked -- -D warnings` now exits 0. Added `meta.mainProgram`
  (as omashu-voice) and the README "Non-NixOS or manual installation" and "Troubleshooting" sections (as both).
  Remaining T7 steps are the user's: force-push main and wip/word-wrap, make the repo public, first green CI run.
- L10 (parent, 2026-12-19): the user force-pushed main; CI then failed at 0 s with no jobs: `run: ... grep -F
  'usage: omashu-emacs'` is invalid YAML (`: ` in a plain scalar; actionlint syntax-check). Also both binaries exit
  1 after printing usage, which pipefail would fail. The smoke step is now a block scalar that checks the usage text;
  actionlint exits 0 and the step passes under `bash -eo pipefail` against local builds.
- L11 (parent, 2026-12-19): CI clippy failed (exit 101): the flake devShell had cargo and rustc but no clippy, so
  `nix develop --command cargo clippy` had no clippy of its own. Added `clippy` to the devShell; the exact CI command
  now exits 0 locally (clippy 0.1.99 from the pinned nixpkgs). The devShell change does not alter the package
  derivation, so the Cachix build stays valid.
