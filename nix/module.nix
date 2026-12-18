{ package }:
{ config, lib, ... }:

let
  cfg = config.programs.omashu-emacs;
in
{
  options.programs.omashu-emacs = {
    enable = lib.mkEnableOption "Omashu Emacs editor";

    package = lib.mkOption {
      type = lib.types.package;
      default = package;
      description = "The omashu-emacs package to install.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
  };
}
