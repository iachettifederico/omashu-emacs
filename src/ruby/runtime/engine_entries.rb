# Live engine entry points.  They are loaded before init.rb, so a user config can
# replace their commands or bindings exactly as it replaces any other runtime command.
module Editor
  def self.config_path
    directory = __env("XDG_CONFIG_HOME")
    home = __env("HOME")
    directory = home + "/.config" if (directory.nil? || directory.empty?) && !home.nil?
    raise UserError, "could not reload config: HOME is not set" if directory.nil? || directory.empty?
    directory + "/omashu-emacs/init.rb"
  end

  command(:eval_expression) do
    source = read_string("Eval: ")
    message eval(source).inspect
  end

  command(:reload_config) do
    path = config_path
    source = ::File.read(path)
    eval(source)
    message "Reloaded #{path}"
  rescue UserError
    raise
  rescue StandardError => error
    raise UserError, "could not reload #{path || 'config'}: #{error.message}"
  end

  bind("M-:", :eval_expression)
end
