{ package }:
{ config, lib, ... }:

let
  cfg = config.programs.my-emacs;
in
{
  options.programs.my-emacs = {
    enable = lib.mkEnableOption "My Emacs editor";

    package = lib.mkOption {
      type = lib.types.package;
      default = package;
      description = "The my-emacs package to install.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
  };
}
