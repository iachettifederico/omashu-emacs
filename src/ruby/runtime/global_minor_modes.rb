# Global minor modes backed by existing editor-wide engine behavior.
module Editor
  [
    :electric_pair_mode,
    :show_paren_mode,
    :global_auto_revert_mode,
    :which_key_mode,
    :indent_bars_mode,
    :save_place_mode,
    :recentf_mode,
  ].each do |mode|
    define_global_minor_mode(mode) { |on| __host("global_minor_mode", mode.to_s.tr("_", "-"), on ? "true" : "false") }
    __set_global_minor_mode(mode, true)
  end
end
