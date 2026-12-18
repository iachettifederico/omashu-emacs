# Ruby-mode lifecycle hook for the LiveTyping standalone LSP.
# The native side consumes the request after hooks return, so spawning remains
# outside mruby and is always asynchronous.
module Editor
  def self.live_typing_command
    override = local(:lsp_server_command)
    return override if override
    # Desktop harnesses opt into the deterministic fixture server; ordinary
    # sessions never set this and retain the user's LiveTyping command.
    fixture = __env("OMASHU_EMACS_LSP_FAKE")
    return ["ruby", fixture] unless fixture.nil? || fixture.empty?
    home = __env("LIVETYPING_HOME")
    home = __env("HOME").to_s + "/ai/livetyping" if home.nil? || home.empty?
    ["ruby", home + "/exe/live-typing"]
  end

  def self.start_live_typing
    Editor.__host("lsp_start", *Editor.live_typing_command)
  end

  add_hook(:ruby_mode) do
    Editor.start_live_typing
  end
  # Tree-sitter Ruby buffers share precisely the same server and language id.
  add_hook(:ruby_ts_mode) do
    Editor.start_live_typing
  end
end
