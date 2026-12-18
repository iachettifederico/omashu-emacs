# Publish my-emacs

Make the repository public and installable from Nix with a Cachix binary cache, the way omashu-camera was
published (flake package/app/overlay/module, README install recipe plus agent checklist, MIT, CI pushing to Cachix).

## Specs

- S1 (user): "I want you to do what we did with omashu-camera: publish the repo, update the readme, I added cachix and
  now I can install it from there".
- S2 Cache: "my-emacs (make it public)": CI pushes to my-emacs.cachix.org; the user makes the cache public and sets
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
  nixConfig with the my-emacs cache.
- T5 S2 CI: clippy + nix flake check/build + cachix push (gated on the secret).
- T6 S1/S5 README (install recipe, agent checklist, CI badge) + LICENSE (MIT).
- T7 S1 Make the repo public; verify install from the GitHub URL; cache hit once the user's secret is set.

## Log

- L1 (user, 2026-12-18): "I want you to do what we did with omashu-camera: publish the repo, update the readme, I added
  cachix and now I can install it from there"
- L2 (user answers): cache "my-emacs (make it public)"; branches "Delete merged, keep wip"; skill "move those tasks to
  the global gentle-shell context, then remove and scrub from history. I want the tasks available, not just for this
  project"; license "MIT".
- L3 (parent): pre-publish privacy scan of all history: no home paths or secrets; "password"/"api_key" hits are the
  sudo-edit feature and skill docs. The owner's full name appears once in an old fixture, but every commit's author
  metadata already carries name and email (same as omashu-camera), so no extra history rewrite for it.
