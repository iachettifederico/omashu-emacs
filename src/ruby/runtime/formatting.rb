# Buffer formatting commands, matching fiachetti/format-buffer's fallback chain.
module Editor
  module Formatting
    class << self
      attr_accessor :org_formatter
    end

    # The first two positions in the format chain are buffer-local.  LSP fills
    # `lsp_formatter` in M15 T3 without affecting unrelated buffers.
    def self.buffer_local_formatter=(formatter); Editor.setq_local(:buffer_local_formatter, formatter); end
    def self.buffer_local_formatter; Editor.local(:buffer_local_formatter); end
    def self.lsp_formatter=(formatter); Editor.setq_local(:lsp_formatter, formatter); end
    def self.lsp_formatter; Editor.local(:lsp_formatter); end

    def self.untabify(text)
      column = 0
      output = ""
      text.each_char do |character|
        if character == "\n"
          output << character
          column = 0
        elsif character == "\t"
          spaces = 2 - (column % 2)
          output << (" " * spaces)
          column += spaces
        else
          output << character
          column += 1
        end
      end
      output
    end

    def self.strip_trailing_whitespace(line)
      while line.end_with?(" ") || line.end_with?("\t")
        line = line[0, line.each_char.count - 1]
      end
      line
    end

    def self.cleanup(text)
      untabify(text.split("\n", -1).map { |line| strip_trailing_whitespace(line) }.join("\n"))
    end
  end

  command "reindent-buffer" do
    point = Buffer.point
    text = Buffer.substring(Buffer.point_min, Buffer.point_max)
    before_point = Formatting.cleanup(text[0, point])
    cleaned = Formatting.cleanup(text)
    Buffer.delete_region(Buffer.point_min, Buffer.point_max)
    Buffer.goto(Buffer.point_min)
    Buffer.insert(cleaned)
    Buffer.goto(before_point.each_char.count)
    Editor.run_command("indent-region")
    Editor.message("Reindented buffer.")
  end

  command "format-buffer" do
    if Formatting.buffer_local_formatter
      Formatting.buffer_local_formatter.call
    elsif Formatting.lsp_formatter
      Formatting.lsp_formatter.call
    elsif Formatting.org_formatter
      Formatting.org_formatter.call
    else
      Editor.run_command("reindent-buffer")
    end
  end

  bind("H-=", "format-buffer")
  bind("H-+", "reindent-buffer")
end
