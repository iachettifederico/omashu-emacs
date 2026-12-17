# Persistent bookmarks (M13 S11).
# <data>/bookmarks is one tab-separated record per bookmark:
# escaped-name<TAB>escaped-path<TAB>zero-based-character-position.  Escaping is
# percent-based so this format stays parseable by the minimal mruby runtime.
module Editor
  module Bookmarks
    DATA_FILE = "bookmarks"

    def self.escape(value)
      value.to_s.gsub("%", "%25").gsub("\t", "%09").gsub("\n", "%0A").gsub("\r", "%0D")
    end

    def self.unescape(value)
      value.gsub("%0D", "\r").gsub("%0A", "\n").gsub("%09", "\t").gsub("%25", "%")
    end

    def self.all
      contents = Editor.data_read(DATA_FILE)
      return [] if contents.nil?
      records = []
      contents.split("\n").each do |line|
        name, path, position = line.split("\t", 3)
        records << [unescape(name), unescape(path), position.to_i] unless name.nil? || path.nil? || position.nil? || position.to_i.to_s != position
      end
      records
    end

    def self.write(bookmarks)
      Editor.data_write(DATA_FILE, bookmarks.map { |name, path, position| "#{escape(name)}\t#{escape(path)}\t#{position}" }.join("\n") + "\n")
    end

    def self.default_name
      path = Editor::File.path
      path.empty? ? "" : path.split("/").last
    end
  end

  command "bookmark-set" do
    default = Bookmarks.default_name
    name = Editor.read_string("Set bookmark named (default #{default}): ")
    name = default if name.empty?
    path = Editor::File.path
    raise UserError, "Current buffer is not visiting a file" if path.empty?
    bookmarks = Bookmarks.all.reject { |existing, _path, _position| existing == name }
    bookmarks << [name, path, Buffer.point]
    Bookmarks.write(bookmarks)
  end

  command "consult-bookmark" do
    bookmarks = Bookmarks.all
    name = Editor.completing_read("Bookmark: ", bookmarks.map { |bookmark| bookmark[0] })
    bookmark = bookmarks.find { |existing, _path, _position| existing == name }
    raise UserError, "No bookmark named #{name}" if bookmark.nil?
    _name, path, position = bookmark
    Editor.visit_file_at(path, position)
  end

  bind("H-)", "bookmark-set")
  bind("H-0", "consult-bookmark")
end
