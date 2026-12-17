# Interactive global key binding, matching Emacs's global-set-key command.
module Editor
  command "global-set-key" do
    key = read_key_sequence("Set key globally: ")
    command_name = completing_read("Set key #{key} to command: ", COMMANDS.keys.sort)
    bind(key, command_name)
  end

  bind("H-k", "global-set-key")
end
