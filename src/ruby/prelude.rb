module Editor
  COMMANDS = {}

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

  def self.insert(str)
    __host("insert", str)
  end

  def self.message(str)
    __host("message", str)
  end

  class Quit < StandardError
  end

  def self.read_string(prompt)
    answer = __request("string", prompt)
    raise Quit if answer.nil?
    answer
  end

  def self.completing_read(prompt, candidates)
    answer = __request("completion", prompt, *candidates)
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
  def self.__run(name)
    command = COMMANDS[name]
    raise NameError, "Unknown command: #{name}" unless command
    raise RuntimeError, "Command attempted to use minibuffer while in minibuffer" if @waiting_fiber
    @waiting_fiber = Fiber.new { command.call }
    @waiting_fiber.resume
    @waiting_fiber = nil unless @waiting_fiber.alive?
  end

  def self.__resume(answer)
    fiber = @waiting_fiber
    raise RuntimeError, "no minibuffer fiber is waiting" unless fiber
    fiber.resume(answer)
    @waiting_fiber = nil unless fiber.alive?
  end
end
