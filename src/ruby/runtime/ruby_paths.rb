# Ruby path <-> constant commands, loaded after editing.rb and before init.rb.
# They mirror the user's Emacs helpers, using the active region or the symbol at point.
module Editor
  module RubyPaths
    def self.symbol_character?(character)
      code = character.ord
      (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122) || code == 95
    end

    def self.bounds
      if Buffer.region_active? && Buffer.mark
        [Buffer.point, Buffer.mark].minmax
      else
        point = Buffer.point
        start = point
        ending = point
        start -= 1 while start > Buffer.point_min && symbol_character?(Buffer.substring(start - 1, start))
        ending += 1 while ending < Buffer.point_max && symbol_character?(Buffer.substring(ending, ending + 1))
        start == ending ? nil : [start, ending]
      end
    end

    def self.replace(transform)
      bounds = self.bounds
      return unless bounds
      start, ending = bounds
      text = Buffer.substring(start, ending)
      Buffer.delete_region(start, ending)
      Buffer.goto(start)
      Buffer.insert(transform.call(text))
      Buffer.deactivate_mark
    end

    def self.camelize_word(value)
      result = ""
      word_start = true
      index = 0
      while index < value.length
        character = value.slice(index, 1)
        code = character.ord
        word_character = (code >= 65 && code <= 90) || (code >= 97 && code <= 122) || (code >= 48 && code <= 57)
        result << (word_start ? character.upcase : character.downcase)
        word_start = !word_character
        index += 1
      end
      result
    end

    def self.snake_to_camel(value)
      value.split("_").map { |segment| camelize_word(segment) }.join
    end

    def self.camel_to_snake(value)
      result = ""
      previous_lower_or_digit = false
      index = 0
      while index < value.length
        character = value.slice(index, 1)
        code = character.ord
        upper = code >= 65 && code <= 90
        result << "_" if previous_lower_or_digit && upper
        result << character.downcase
        previous_lower_or_digit = (code >= 48 && code <= 57) || (code >= 97 && code <= 122)
        index += 1
      end
      result
    end

    def self.path_to_constant
      replace(proc { |text| text.split("/").map { |segment| snake_to_camel(segment) }.join("::") })
    end

    def self.constant_to_path
      replace(proc { |text| text.split("::").map { |segment| camel_to_snake(segment) }.join("/") })
    end
  end

  COMMANDS["fiachetti/ruby-path-to-constant"] = proc { RubyPaths.path_to_constant }
  COMMANDS["fiachetti/ruby-constant-to-path"] = proc { RubyPaths.constant_to_path }

  bind_in_mode("ruby-mode", "H-o n", "fiachetti/ruby-path-to-constant")
  bind_in_mode("ruby-mode", "H-o p", "fiachetti/ruby-constant-to-path")

  COMMANDS.each_key { |name| __host("command", name) }
end
