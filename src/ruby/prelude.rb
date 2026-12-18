# Editor::Buffer is a proxy for the current native buffer.  Its host calls use
# character offsets and touch only the requested rope range; commands run once,
# while storage and all hot-path navigation remain native.
module Editor
  COMMANDS = {}

  module Buffer
    def self.point; Editor.__host("buffer_point").to_i; end
    def self.goto(pos); Editor.__host("buffer_goto", pos.to_i.to_s); end
    def self.mark
      value = Editor.__host("buffer_mark")
      value.nil? || value.empty? ? nil : value.to_i
    end
    def self.region_active?; Editor.__host("buffer_region_active") == "true"; end
    def self.set_mark(pos); Editor.__host("buffer_set_mark", pos.to_i.to_s); end
    def self.deactivate_mark; Editor.__host("buffer_deactivate_mark"); end
    def self.line_beginning(pos); Editor.__host("buffer_line_beginning", pos.to_i.to_s).to_i; end
    def self.line_end(pos); Editor.__host("buffer_line_end", pos.to_i.to_s).to_i; end
    def self.current_column; Editor.__host("buffer_current_column").to_i; end
    def self.move_to_column(col); Editor.__host("buffer_move_to_column", col.to_i.to_s); end
    def self.forward_line(n); Editor.__host("buffer_forward_line", n.to_i.to_s); end
    def self.buffer_size; Editor.__host("buffer_size").to_i; end
    def self.point_min; 0; end
    def self.point_max; buffer_size; end
    def self.substring(start, ending); Editor.__host("buffer_substring", start.to_i.to_s, ending.to_i.to_s); end
    def self.insert(text); Editor.__host("buffer_insert", text.to_s); end
    def self.delete_region(start, ending); Editor.__host("buffer_delete_region", start.to_i.to_s, ending.to_i.to_s); end
  end

  # Buffer-local scalar values are stored on the native Buffer as Ruby `inspect`
  # source, so strings, symbols, scalars, and recursively scalar arrays survive
  # buffer selection. Procs cannot cross the host boundary; their Buffer entry is
  # a sentinel while the callable stays in this VM under the Buffer's unique id.
  LOCAL_PROC = "__omashu_emacs_local_proc__"

  def self.__local_scalar?(value)
    value.nil? || value == true || value == false || value.is_a?(Numeric) || value.is_a?(String) || value.is_a?(Symbol) || (value.is_a?(Array) && value.all? { |item| __local_scalar?(item) })
  end

  def self.set_default(name, value)
    raise ArgumentError, "buffer-local default must be a scalar, string, symbol, or array" unless __local_scalar?(value) || value.is_a?(Proc)
    @local_defaults ||= {}
    @local_defaults[name.to_s] = value
    __host("rspec_screencasts_root", value.to_s) if name.to_s == "rspec_screencasts_root"
    __host("snippets_config_dir", value.to_s) if name.to_s == "snippets_config_dir"
    __host("snippets_fallback_dir", value.to_s) if name.to_s == "snippets_fallback_dir"
  end

  def self.setq_local(name, value)
    name = name.to_s
    if value.is_a?(Proc)
      @local_procs ||= {}
      (@local_procs[__host("buffer_id")] ||= {})[name] = value
      __host("buffer_local_set", name, LOCAL_PROC)
    else
      raise ArgumentError, "buffer-local value must be a scalar, string, symbol, array, or proc" unless __local_scalar?(value)
      @local_procs[__host("buffer_id")].delete(name) if @local_procs && @local_procs[__host("buffer_id")]
      __host("buffer_local_set", name, value.inspect)
    end
    value
  end

  def self.local(name)
    name = name.to_s
    value = __host("buffer_local_get", name)
    return (@local_procs && @local_procs.dig(__host("buffer_id"), name)) if value == LOCAL_PROC
    return eval(value) unless value.nil?
    @local_defaults && @local_defaults[name]
  end

  # Rust calls this when a Buffer is killed, releasing otherwise opaque VM procs.
  def self.__forget_buffer(id)
    @local_procs.delete(id.to_s) if @local_procs
  end

  def self.add_hook(event, &block)
    raise ArgumentError, "Editor.add_hook requires a block" unless block
    @hooks ||= {}
    (@hooks[event.to_sym] ||= []) << block
    block
  end

  def self.__run_hooks(event)
    (@hooks && @hooks[event.to_sym] || []).each(&:call)
  end

  def self.define_global_minor_mode(name, lighter: "", &block)
    raise ArgumentError, "Editor.define_global_minor_mode requires a block" unless block
    name = name.to_s.tr("_", "-")
    @global_minor_modes ||= {}
    @global_minor_modes[name] = { lighter: lighter, toggle: block }
    __host("command", name)
    block
  end

  def self.global_minor_mode?(name)
    __host("global_minor_mode", name.to_s.tr("_", "-")) == "true"
  end

  def self.__set_global_minor_mode(name, value)
    __host("global_minor_mode", name.to_s.tr("_", "-"), value ? "true" : "false")
  end

  def self.__toggle_global_minor_mode(name)
    name = name.to_s
    mode = @global_minor_modes && @global_minor_modes[name]
    raise NameError, "Unknown command: #{name}" unless mode
    enabled = !global_minor_mode?(name)
    __set_global_minor_mode(name, enabled)
    mode[:toggle].call(enabled)
    stem = name.end_with?("-mode") ? name[0, name.length - 5] : name
    pretty = stem.split("-").map(&:capitalize).join("-")
    message "#{pretty} mode #{enabled ? "enabled" : "disabled"} globally"
  end

  def self.advise(name, kind, &block)
    raise ArgumentError, "Editor.advise requires a block" unless block
    raise ArgumentError, "advice kind must be :before, :after, or :around" unless [:before, :after, :around].include?(kind.to_sym)
    @advice ||= {}
    @advice_next_handle ||= 0
    @advice_next_handle += 1
    name = name.to_s
    (@advice[name] ||= []) << [@advice_next_handle, kind.to_sym, block]
    __host("advice", name)
    @advice_next_handle
  end

  def self.remove_advice(name, handle)
    name = name.to_s
    @advice[name].reject! { |entry| entry[0] == handle } if @advice[name]
    if @advice[name] && @advice[name].empty?
      @advice.delete(name)
      __host("unadvice", name)
    end
  end

  def self.__call_advised(name)
    advice = @advice && @advice[name] || []
    original = if (command = COMMANDS[name])
      proc { |*args| command.call }
    else
      proc { |*args| __host("run_command", name); Fiber.yield }
    end
    advice.select { |entry| entry[1] == :before }.each { |entry| entry[2].call }
    advice.select { |entry| entry[1] == :around }.reverse_each do |entry|
      previous = original
      original = proc { |*args| entry[2].call(previous, *args) }
    end
    original.call
    advice.select { |entry| entry[1] == :after }.each { |entry| entry[2].call }
  end

  def self.command(name, &block)
    raise ArgumentError, "Editor.command requires a block" unless block
    name = name.to_s
    COMMANDS[name] = block
    __host("command", name)
  end

  # ivy-count-format for completion prompts, e.g. "(%d/%d) "; ivy's default is "%-4d ".
  def self.counter_format=(format)
    __host("counter_format", format.to_s)
  end

  def self.bind(key, name)
    __host("bind", key, name.to_s)
  end

  # Editing essentials M9 S2: H-e/H-E are the expand/contract user keys.
  # They are installed with the built-in startup bindings so loading this
  # prelude remains side-effect-free for embedding hosts.

  # Binds keys only while a buffer with +mode+ is current; its binding shadows
  # the global keymap without affecting buffers in other modes.
  def self.bind_in_mode(mode, key, name)
    __host("bind_in_mode", mode.to_s, key, name.to_s)
  end

  def self.insert(str)
    __host("insert", str)
  end

  # The universal-argument value for the command currently being dispatched.
  def self.prefix_argument
    value = __host("prefix_argument")
    value.nil? || value.empty? ? nil : value.to_i
  end

  def self.message(str)
    __host("message", str)
  end

  class Quit < StandardError
  end

  # Command-facing errors are shown without Ruby's implementation-class prefix,
  # matching Emacs command-loop errors while leaving ordinary Ruby exceptions intact.
  class UserError < StandardError
  end

  def self.run_command(name)
    name = name.to_s
    raise UserError, "No such command: #{name}" unless __host("run_command", name) == "true"
    Fiber.yield
  end

  def self.read_key_sequence(prompt)
    __host("key_sequence", prompt.to_s)
    answer = Fiber.yield
    raise Quit if answer.nil?
    answer
  end

  def self.read_string(prompt)
    answer = __request("string", prompt)
    raise Quit if answer.nil?
    answer
  end

  # Password reads use the normal suspended-read contract, but their view is
  # masked and the native side never copies their text to editor history/state.
  def self.read_password(prompt)
    answer = __request("password", prompt)
    raise Quit if answer.nil?
    answer
  end

  def self.sudo_command=(command)
    command = command.map { |item| item.to_s }
    raise ArgumentError, "sudo command must not be empty" if command.empty?
    __host("sudo_command", *command)
  end

  def self.sudo_open(path, password)
    __host("sudo_open", path.to_s, password.to_s)
  end

  # Persistent editor data is deliberately opt-in: embedding hosts leave the
  # data directory unset, in which case reads return nil and writes return false.
  # Names are fixed leaves, never paths, so Ruby runtimes cannot escape it.
  def self.data_name!(name)
    name = name.to_s
    if name.empty? || name.include?("/") || name.include?("..")
      raise UserError, "data file name must be a fixed leaf name: #{name.inspect}"
    end
    name
  end

  def self.data_read(name)
    __host("data_read", data_name!(name))
  end

  def self.data_write(name, contents)
    __host("data_write", data_name!(name), contents.to_s) == "true"
  end

  def self.visit_file_at(path, position)
    __host("visit_file_at", path.to_s, position.to_i.to_s)
  end

  def self.completing_read(prompt, candidates)
    answer = __request("completion", prompt, *candidates)
    raise Quit if answer.nil?
    answer
  end

  def self.read_file_name(prompt)
    __host("read_file_name", prompt)
    answer = Fiber.yield
    raise Quit if answer.nil?
    answer
  end

  def self.y_or_n_p(question)
    answer = __request("yes-or-no", question)
    raise Quit if answer.nil?
    answer == "y"
  end

  def self.__request(kind, prompt, *candidates)
    __host("read", kind, prompt, *candidates)
    Fiber.yield
  end
  module File
    def self.path; Editor.__host("buffer_file_path"); end
    def self.default_directory; Editor.__host("buffer_default_directory"); end
    def self.exists?; Editor.__host("file_exists") == "true"; end
    def self.mode; Editor.__host("file_mode"); end
    def self.delete_current(path = nil); path ? Editor.__host("file_delete_current", path) : Editor.__host("file_delete_current"); end
    def self.destination_path(path, old = nil); old ? Editor.__host("file_destination_path", old, path) : Editor.__host("file_destination_path", path); end
    def self.destination_exists?(path, old = nil); (old ? Editor.__host("file_destination_exists", old, path) : Editor.__host("file_destination_exists", path)) == "true"; end
    def self.refuse_rename(path); raise UserError, "File already exists: #{path}"; end
    def self.rename_current(path, overwrite = false, old = nil); old ? Editor.__host("file_rename_current", old, path, overwrite ? "true" : "false") : Editor.__host("file_rename_current", path, overwrite ? "true" : "false"); end
    def self.chmod(spec, path = nil); path ? Editor.__host("file_chmod_current", path, spec) : Editor.__host("file_chmod_current", spec); end
  end

  def self.kill_new(text); __host("kill_new", text.to_s); end

  def self.__run(name)
    raise RuntimeError, "Command attempted to use minibuffer while in minibuffer" if @waiting_fibers && !@waiting_fibers.empty?
    __start_command(name)
  end

  # Rust uses this only to dispatch Editor.run_command after its caller has suspended.
  def self.__run_bridge(name)
    __start_command(name)
  end

  def self.__start_command(name)
    command = COMMANDS[name]
    raise NameError, "Unknown command: #{name}" unless command || (@advice && @advice[name]) || (@global_minor_modes && @global_minor_modes[name])
    @waiting_fibers ||= []
    fiber = Fiber.new do
      if @global_minor_modes && @global_minor_modes[name]
        __toggle_global_minor_mode(name)
      elsif @advice && @advice[name] && !@advice[name].empty?
        __call_advised(name)
      else
        command.call
      end
    end
    @waiting_fibers << fiber
    fiber.resume
    @waiting_fibers.pop unless fiber.alive?
  end

  def self.__resume(answer)
    fiber = @waiting_fibers && @waiting_fibers.last
    raise RuntimeError, "no minibuffer fiber is waiting" unless fiber
    begin
      fiber.resume(answer)
    ensure
      @waiting_fibers.pop unless fiber.alive?
    end
  end
end
