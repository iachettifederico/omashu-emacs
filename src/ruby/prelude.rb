module Editor
  COMMANDS = {}

  def self.command(name, &block)
    raise ArgumentError, "Editor.command requires a block" unless block
    COMMANDS[name.to_s] = block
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

  def self.__run(name)
    command = COMMANDS[name]
    raise NameError, "Unknown command: #{name}" unless command
    command.call
  end
end
