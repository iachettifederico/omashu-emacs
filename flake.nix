{
  description = "omashu-emacs: a personal editor rebuilt from an Emacs configuration";

  # Offered to `nix run`/`nix build` users of this flake (Nix asks before trusting it).
  # NixOS installs configure the cache in nix.settings instead (see the README).
  nixConfig = {
    extra-substituters = [ "https://omashu-emacs.cachix.org" ];
    extra-trusted-public-keys = [ "omashu-emacs.cachix.org-1:bZfWYS12NMKeGeOY0kVpzydOy3skF2ocj8oPiRKJjfc=" ];
  };

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # Libraries winit and wgpu load at runtime with dlopen.
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        xorg.libX11
        xorg.libXcursor
        xorg.libXi
        xorg.libXrandr
      ];
      fontConfig = pkgs.makeFontsConf {
        fontDirectories = [ pkgs.inconsolata pkgs.nerd-fonts.fira-code ];
      };
      desktopItem = pkgs.makeDesktopItem {
        name = "omashu-emacs";
        desktopName = "Omashu Emacs";
        comment = "Omashu Emacs editor";
        exec = "omashu-emacs %F";
        terminal = false;
        categories = [ "Development" "TextEditor" ];
        mimeTypes = [
          "text/plain"
          "text/x-c"
          "text/x-c++"
          "text/x-rust"
          "text/x-python"
          "text/x-ruby"
          "text/x-javascript"
          "text/x-java"
          "text/x-shellscript"
          "application/json"
          "application/x-yaml"
        ];
        icon = "omashu-emacs";
        startupWMClass = "omashu-emacs";
      };
      package = pkgs.rustPlatform.buildRustPackage {
        pname = "omashu-emacs";
        version = "0.1.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;

        nativeBuildInputs = with pkgs; [ makeWrapper pkg-config ];
        buildInputs = [ pkgs.mruby ] ++ runtimeLibs;
        MRUBY_PREFIX = "${pkgs.mruby}";

        # Window tests are marked #[ignore], so the default suite is sandbox-safe.
        nativeCheckInputs = with pkgs; [ git ruby bash coreutils ripgrep ];
        checkPhase = ''
          runHook preCheck
          export PATH="${pkgs.git}/bin:${pkgs.ruby}/bin:${pkgs.bash}/bin:${pkgs.coreutils}/bin:${pkgs.ripgrep}/bin:$PATH"
          export FONTCONFIG_FILE="${fontConfig}"
          cargo test --lib
          for test in tests/*.rs; do
            case "$(basename "$test" .rs)" in
              # These replay suites clear the child environment, including PATH, before
              # executing Git.  In a pure sandbox Git is not in a system fallback path.
              buffer_ends|git_process|magit_branch|magit_cancel|magit_colors|magit_commit|magit_diff|magit_ignore|magit_log|magit_rebase|magit_remote|magit_revert|magit_status|magit_transient|magit_workflows) ;;
              # These Dired oracles fix the host ls ordering, which differs in nixpkgs.
              dired_replay|dired_safety) ;;
              # HOME completion needs a sandbox home; its root-listing oracle varies by
              # the sandbox's mounted directories, so retain the other three cases only.
              file_prompt_m14) HOME="$TMPDIR" cargo test --test file_prompt_m14 -- --skip replays_file_prompt_home_and_double_slash_shadowing ;;
              # The Nix sandbox may not set setuid bits, unlike the recorded chmod case.
              m12_safety_editor) cargo test --test m12_safety_editor -- --skip chmod_accepts_emacs_symbolic_forms_and_rejects_malformed_input_without_changing_mode ;;
              # This Dired mouse recording also fixes host ls ordering.
              mouse_targets) cargo test --test mouse_targets -- --skip replays_recorded_dired_and_window_mouse_targets ;;
              # This wall-clock performance ceiling is not stable under sandbox load.
              multiple_cursors) cargo test --test multiple_cursors -- --skip mark_all_and_twenty_insertions_stay_under_two_seconds_for_one_mebibyte ;;
              # The recorded xmpfilter output requires the external seeing_is_believing gem.
              sib_m15) cargo test --test sib_m15 -- --skip replay_every_recorded_xmpfilter_case_and_keep_output_lines_verbatim ;;
              *) cargo test --test "$(basename "$test" .rs)" ;;
            esac
          done
          runHook postCheck
        '';

        postInstall = ''
          install -Dm644 ${desktopItem}/share/applications/omashu-emacs.desktop \
            $out/share/applications/omashu-emacs.desktop
        '';

        postFixup = ''
          for program in $out/bin/omashu-emacs $out/bin/omashu-emacs-client; do
            wrapProgram "$program" \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath runtimeLibs}
          done
        '';

        meta.mainProgram = "omashu-emacs";
      };
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ cargo rustc clippy mruby pkg-config ] ++ runtimeLibs;
        MRUBY_PREFIX = "${pkgs.mruby}";
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };

      packages.${system} = {
        default = package;
        omashu-emacs = package;
      };

      apps.${system}.default = {
        type = "app";
        program = "${package}/bin/omashu-emacs";
      };

      nixosModules = rec {
        default = import ./nix/module.nix { inherit package; };
        omashu-emacs = default;
      };

      overlays.default = final: _prev: {
        omashu-emacs = self.packages.${final.system}.omashu-emacs;
      };

      checks.${system}.module-eval =
        let
          evaluated = nixpkgs.lib.nixosSystem {
            inherit system;
            modules = [
              self.nixosModules.default
              {
                system.stateVersion = "25.11";
                programs.omashu-emacs.enable = true;
              }
            ];
          };
        in
        assert builtins.elem package evaluated.config.environment.systemPackages;
        pkgs.runCommand "omashu-emacs-module-eval" { } "touch $out";

      formatter.${system} = pkgs.nixfmt;
    };
}
