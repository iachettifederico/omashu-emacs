# Built-in personal editing commands.  This is loaded after the prelude and before
# init.rb, so init.rb may replace a command or its binding.
module Editor
  module LineCommands
    def self.line_finish(pos)
      ending = Buffer.line_end(pos)
      ending < Buffer.point_max && Buffer.substring(ending, ending + 1) == "\n" ? ending + 1 : ending
    end

    def self.selection
      point = Buffer.point
      mark = Buffer.mark
      return [Buffer.line_beginning(point), line_finish(point), point - Buffer.line_beginning(point), false] unless Buffer.region_active? && mark

      start = Buffer.line_beginning([point, mark].min)
      raw_end = [point, mark].max
      finish = raw_end > start && raw_end == Buffer.line_beginning(raw_end) ? raw_end : line_finish(raw_end)
      [start, finish, nil, true]
    end

    def self.move(up)
      start, finish, column, region = selection
      return if up && start == Buffer.point_min
      return if !up && finish == Buffer.point_max

      selected = Buffer.substring(start, finish)
      visible_length = selected.end_with?("\n") ? finish - start - 1 : finish - start
      if up
        previous_start = Buffer.line_beginning(start - 1)
        previous = Buffer.substring(previous_start, start)
        Buffer.delete_region(previous_start, finish)
        Buffer.goto(previous_start)
        Buffer.insert(selected + previous)
        if region
          Buffer.set_mark(previous_start)
          Buffer.goto(previous_start + visible_length)
        else
          Buffer.goto(previous_start + column)
        end
      else
        following = Buffer.substring(finish, line_finish(finish))
        separator = selected.end_with?("\n") && !following.end_with?("\n") ? "\n" : ""
        selected = Buffer.substring(start, finish - 1) unless separator.empty?
        Buffer.delete_region(start, line_finish(finish))
        Buffer.goto(start)
        Buffer.insert(following + separator + selected)
        destination = start + following.length + separator.length
        if region
          Buffer.set_mark(destination)
          Buffer.goto(destination + visible_length)
        else
          Buffer.goto(destination + column)
        end
      end
    end

    def self.duplicate
      point = Buffer.point
      start = Buffer.line_beginning(point)
      ending = Buffer.line_end(point)
      column = point - start
      text = Buffer.substring(start, ending)
      Buffer.goto(ending)
      Buffer.insert("\n" + text)
      Buffer.goto(ending + 1 + column)
    end

    def self.open_below
      ending = Buffer.line_end(Buffer.point)
      Buffer.goto(ending)
      Buffer.insert("\n")
    end

    def self.open_above
      start = Buffer.line_beginning(Buffer.point)
      Buffer.goto(start)
      Buffer.insert("\n")
      Buffer.goto(start)
    end

    def self.join_next
      ending = Buffer.line_end(Buffer.point)
      if ending == Buffer.point_max
        Buffer.goto(ending)
        return
      end
      next_end = Buffer.line_end(ending + 1)
      following = Buffer.substring(ending + 1, next_end)
      whitespace = 0
      while whitespace < following.length
        character = following.slice(whitespace, 1)
        break unless character == " " || character == "\t"
        whitespace += 1
      end
      rest = following.slice(whitespace, following.length - whitespace)
      Buffer.delete_region(ending, ending + 1 + whitespace)
      Buffer.goto(ending)
      Buffer.insert(" ") unless rest.nil? || rest.empty?
      Buffer.goto(ending)
    end

    def self.sort
      return unless Buffer.region_active? && Buffer.mark
      start, ending = [Buffer.point, Buffer.mark].minmax
      sorted = Buffer.substring(start, ending).split("\n").sort.join("\n")
      Buffer.delete_region(start, ending)
      Buffer.goto(start)
      Buffer.insert(sorted)
      Buffer.deactivate_mark
    end
  end

  # Built-ins are callable by name and bound below, but are deliberately not
  # registered as user-init commands in M-x's dynamic completion list.
  COMMANDS["fiachetti/move-line-or-region-up"] = proc { LineCommands.move(true) }
  COMMANDS["fiachetti/move-line-or-region-down"] = proc { LineCommands.move(false) }
  COMMANDS["fiachetti/duplicate-line"] = proc { LineCommands.duplicate }
  COMMANDS["fiachetti/open-line-below"] = proc { LineCommands.open_below }
  COMMANDS["fiachetti/open-line-above"] = proc { LineCommands.open_above }
  COMMANDS["fiachetti/join-next-line"] = proc { LineCommands.join_next }
  COMMANDS["sort-lines"] = proc { LineCommands.sort }

  bind("H-S-<up>", "fiachetti/move-line-or-region-up")
  bind("H-S-<down>", "fiachetti/move-line-or-region-down")
  bind("H-d", "fiachetti/duplicate-line")
  bind("H-j", "fiachetti/join-next-line")
  bind("H-l", "sort-lines")
  bind("C-<return>", "fiachetti/open-line-below")
  bind("C-S-<return>", "fiachetti/open-line-above")

  COMMANDS["fiachetti/delete-file-and-buffer"] = proc do
    path = File.path
    if !path.empty? && File.exists? && y_or_n_p("Really delete '#{path}'?")
      File.delete_current(path)
      message "Deleted #{path}"
    end
  end

  COMMANDS["fiachetti/rename-current-file"] = proc do
    old_name = File.path
    new_name = read_file_name("Rename to: ")
    destination = File.destination_path(new_name, old_name)
    overwrite = false
    if File.destination_exists?(new_name, old_name)
      overwrite = y_or_n_p("File #{destination} already exists; rename to it anyway? ")
      File.refuse_rename(destination) unless overwrite
    end
    renamed = File.rename_current(new_name, overwrite, old_name)
    message "Renamed to #{renamed}"
  end

  COMMANDS["fiachetti/copy-file-path"] = proc do
    path = File.path
    path = File.default_directory + "/" if path.empty?
    kill_new path
    message "Copied: #{path}"
  end

  COMMANDS["fiachetti/copy-file-name"] = proc do
    path = File.path
    name = path.empty? ? "" : path.split("/").last
    kill_new name
    message "Copied: #{name}"
  end

  COMMANDS["fiachetti/change-file-mode"] = proc do
    path = File.path
    next if path.empty?
    # The native primitive returns Emacs's symbolic-mode parser error unchanged.
    mode = read_string("chmod (was #{File.mode}): ")
    File.chmod(mode, path)
    message "Changed mode to #{mode} for #{path}"
  end

  bind("H-D d", "fiachetti/delete-file-and-buffer")
  bind("H-D r", "fiachetti/rename-current-file")
  bind("H-D p", "fiachetti/copy-file-path")
  bind("H-D n", "fiachetti/copy-file-name")
  bind("H-D m", "fiachetti/change-file-mode")

  # Runtime commands are installed before user init, so register them with the
  # host as M-x candidates after every definition above is present.
  COMMANDS.each_key { |name| __host("command", name) }
end
