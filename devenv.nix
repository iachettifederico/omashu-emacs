{ pkgs, lib, ... }:

let
  # Libraries winit/wgpu load at runtime with dlopen.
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
in
{
  languages.rust.enable = true;

  packages = with pkgs; [
    mruby
    pkg-config
  ] ++ runtimeLibs;

  env.MRUBY_PREFIX = "${pkgs.mruby}";
  env.LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
}
