# Reopen the current visiting file through a configurable sudo-compatible helper.
# No key is installed: Emacs exposes this as the M-x `sudo-edit` command.
module Editor
  command "sudo-edit" do
    path = File.path
    raise UserError, "Current buffer is not visiting a file" if path.empty?
    password = read_password("Password: ")
    sudo_open(path, password)
  end
end
