# Omashu Emacs

[![CI](https://github.com/iachettifederico/omashu-emacs/actions/workflows/ci.yml/badge.svg)](https://github.com/iachettifederico/omashu-emacs/actions/workflows/ci.yml)

Omashu Emacs is a personal editor rebuilt from its user's Emacs configuration: a Rust
core, mruby (Ruby) configuration, and a desktop window first.

## Features

The feature inventory in [`features.org`](features.org) records the completed
editor work: buffers and editing, splits and layout history, Ivy-style
minibuffer completion, files and persistent state, tree-sitter highlighting,
Dired, Magit, completion and navigation, IDE support, Org, and a server with
`omashu-emacs-client`. The desktop UI includes mouse support, word wrap, themes,
fonts, and configurable Ruby commands.

## Install on NixOS

The flake provides the application and a minimal NixOS module that installs it.
The following recipe is self-contained for a NixOS flake configuration.

0. **Binary cache (recommended).** CI pushes builds of `main` to Cachix, so the
   app downloads instead of compiling locally. Add the cache to the NixOS
   configuration, then rebuild once so the setting is active before the app is
   installed:

   ```nix
   nix.settings = {
     substituters = [ "https://omashu-emacs.cachix.org" ];
     trusted-public-keys = [
       "omashu-emacs.cachix.org-1:bZfWYS12NMKeGeOY0kVpzydOy3skF2ocj8oPiRKJjfc="
     ];
   };
   ```

   NixOS merges these lists with the defaults (cache.nixos.org stays enabled).
   Use `extra-substituters` / `extra-trusted-public-keys` instead if the
   configuration already sets `substituters` with `lib.mkForce`.

1. Add this input to the `inputs` set in your system flake:

   ```nix
   omashu-emacs.url = "github:iachettifederico/omashu-emacs";
   ```

   Do **not** add `inputs.nixpkgs.follows = "nixpkgs"` to this input. The cache
   only has builds made with this repository's pinned nixpkgs; following the
   system nixpkgs changes the build hash, so the app would be compiled locally.
   (Following works, it is just slower.)

2. Import the module and enable it in the NixOS configuration. For example, if
   the configuration is defined inline in `flake.nix`:

   ```nix
   nixosConfigurations.hostname = nixpkgs.lib.nixosSystem {
     system = "x86_64-linux";
     specialArgs = { inherit inputs; };
     modules = [
       inputs.omashu-emacs.nixosModules.default
       ({ ... }: {
         programs.omashu-emacs = {
           enable = true;
           # package = pkgs.omashu-emacs; # optional package override
         };
       })
     ];
   };
   ```

   `programs.omashu-emacs.enable` installs the package. It makes no other system
   changes.

3. Rebuild and switch to the configuration (replace `hostname` and the flake
   path):

   ```sh
   sudo nixos-rebuild switch --flake /path/to/config#hostname
   ```

4. Launch **Omashu Emacs** from the desktop launcher or run `omashu-emacs` from a
   terminal. `omashu-emacs --help` prints its usage before the graphical frontend
   initializes.

### Checklist for agents installing this

0. Cachix substituter and public key from step 0 configured and active (rebuilt once).
1. Flake input `omashu-emacs` added **without** `inputs.nixpkgs.follows`.
2. `inputs.omashu-emacs.nixosModules.default` imported and
   `programs.omashu-emacs.enable = true;` set.
3. `nixos-rebuild switch --flake ...` succeeded.
4. The **Omashu Emacs** desktop launcher opens the editor, and `omashu-emacs --help`
   prints its usage.

### Try it without installing

On a Nix-enabled Linux system, build and run the packaged application directly:

```sh
nix run github:iachettifederico/omashu-emacs
```

The package wraps the editor and `omashu-emacs-client` with the Wayland, X11, Vulkan,
and OpenGL runtime libraries that winit and wgpu load dynamically.

### Non-NixOS or manual installation

Build the release binaries with mruby available, then run the editor:

```sh
MRUBY_PREFIX=/path/to/mruby cargo build --release
./target/release/omashu-emacs
```

The build needs Rust, a C compiler, and an mruby installation (`MRUBY_PREFIX` must
contain `lib/libmruby.flags.mak`). At runtime winit/wgpu need Wayland, libxkbcommon,
Vulkan loader, libGL, X11, Xcursor, Xi, and Xrandr libraries. Some commands call
external tools: `wl-copy`/`wl-paste` (clipboard), `rg` (ripgrep search), `git`
(Magit), and `ls`/`df` (Dired).

### Troubleshooting

- **The app compiles locally instead of downloading:** the Cachix substituter or key
  is missing from `nix.settings`, the rebuild that enables it has not run yet, or the
  input uses `inputs.nixpkgs.follows` (the cache only holds builds made with this
  repository's pinned nixpkgs).
- **The window does not open (no Vulkan or GL adapter):** check that the graphics
  drivers are enabled (`hardware.graphics.enable = true;`) and that `vulkaninfo` or
  `glxinfo` works in the same session.
- **Copy and paste do nothing:** install `wl-clipboard`; the editor falls back to
  `wl-copy`/`wl-paste` when the native clipboard backend is unavailable.

## Configuration

The editor loads its user configuration from
`$XDG_CONFIG_HOME/omashu-emacs/init.rb` (or the corresponding XDG default when that
variable is unset). Its editor data, including backups and saved state, lives
in `~/.omashu-emacs`. Pass `--init PATH` to load a different configuration file.

## Development

Enter the development shell, which provides mruby and the native GUI runtime
libraries needed by `build.rs`:

```sh
devenv shell
cargo test
cargo clippy --all-targets
```

The ordinary test suite leaves real-window tests ignored. On a desktop Wayland
session, run them explicitly and serially:

```sh
devenv shell -- cargo test -- --ignored --test-threads=1
```

## License

MIT, see [LICENSE](LICENSE).
