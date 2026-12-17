# iso-transl compose bindings from the user's Emacs configuration.  The physical
# dead-key events use the same continuations as C-x 8's punctuation prefixes.
module Editor
  module DeadCharacters
    def self.insert(character)
      proc { Editor.insert(character) }
    end
  end

  {
    "e-acute" => "é",
    "a-grave" => "à",
    "u-umlaut" => "ü",
    "n-tilde" => "ñ",
  }.each do |name, character|
    command = "dead-character-#{name}"
    COMMANDS[command] = DeadCharacters.insert(character)
  end

  bind("C-x 8 ' e", "dead-character-e-acute")
  bind("C-x 8 ` a", "dead-character-a-grave")
  bind("C-x 8 \" u", "dead-character-u-umlaut")
  bind("C-x 8 ~ n", "dead-character-n-tilde")
  bind("<dead-acute> e", "dead-character-e-acute")
  bind("<dead-grave> a", "dead-character-a-grave")
  bind("<dead-diaeresis> u", "dead-character-u-umlaut")
  bind("<dead-tilde> n", "dead-character-n-tilde")

  COMMANDS.each_key { |name| __host("command", name) }
end
