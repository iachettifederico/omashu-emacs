#!/usr/bin/env ruby
# Deterministic LSP stand-in for M15 integration tests. Logs client traffic and
# selected process environment; flags exercise protocol branches without Ruby gems.
require "json"
log = ENV.fetch("FAKE_LSP_LOG")
sync = Integer(ENV.fetch("FAKE_LSP_SYNC", "2"))
requests = ENV["FAKE_LSP_REQUESTS"] == "1"
completion = ENV["FAKE_LSP_COMPLETION"] == "1"
formatting = ENV["FAKE_LSP_FORMATTING"] == "1"
hover = ENV["FAKE_LSP_HOVER"] == "1"
crash = ENV["FAKE_LSP_CRASH"] == "1"
File.open(log, "a") { |file| file.puts(JSON.generate("event" => "env", "FAKE_DIRENV_VALUE" => ENV["FAKE_DIRENV_VALUE"], "FOO" => ENV["FOO"])) }

def send_message(value)
  body = JSON.generate(value)
  STDOUT.write("Content-Length: #{body.bytesize}\r\n\r\n#{body}")
  STDOUT.flush
end

loop do
  headers = {}
  while (line = STDIN.gets)
    line = line.strip
    break if line.empty?
    key, value = line.split(":", 2)
    headers[key.downcase] = value.strip if value
  end
  break if headers.empty?
  length = Integer(headers.fetch("content-length"))
  body = STDIN.read(length)
  break unless body && body.bytesize == length
  message = JSON.parse(body)
  File.open(log, "a") { |file| file.puts(JSON.generate(message)) }
  case message["method"]
  when "initialize"
    capabilities = { "textDocumentSync" => sync, "positionEncoding" => "utf-16" }
    capabilities["completionProvider"] = { "triggerCharacters" => ["."] } if completion
    capabilities["documentFormattingProvider"] = true if formatting
    capabilities["hoverProvider"] = true if hover
    sleep Float(ENV.fetch("FAKE_LSP_INITIALIZE_DELAY", "0"))
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => { "capabilities" => capabilities })
    send_message("jsonrpc" => "2.0", "id" => 71, "method" => "window/workDoneProgress/create", "params" => {})
    send_message("jsonrpc" => "2.0", "id" => 72, "method" => "workspace/configuration", "params" => {})
    send_message("jsonrpc" => "2.0", "method" => "$/progress", "params" => {})
  when "initialized"
  when "textDocument/didOpen"
    exit 9 if crash
  when "textDocument/completion"
    sleep 0.1 if ENV["FAKE_LSP_SLOW_COMPLETION"] == "1"
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => { "isIncomplete" => true, "items" => [
      { "label" => "zebra", "filterText" => "ze", "sortText" => "2", "insertText" => "zebra" },
      { "label" => "emoji", "filterText" => "em", "sortText" => "1", "textEdit" => { "range" => { "start" => { "line" => 0, "character" => 5 }, "end" => { "line" => 0, "character" => 6 } }, "newText" => "éclair" } }
    ] })
  when "textDocument/hover"
    sleep 0.1 if ENV["FAKE_LSP_SLOW_HOVER"] == "1"
    contents = ENV.fetch("FAKE_LSP_HOVER_TEXT", "String#upcase → String")
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => { "contents" => { "kind" => "markdown", "value" => contents } })
  when "textDocument/formatting"
    if ENV["FAKE_LSP_FORMAT_ERROR"] == "1"
      send_message("jsonrpc" => "2.0", "id" => message["id"], "error" => { "code" => -32603, "message" => "format failed" })
    else
      send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => [{ "range" => { "start" => { "line" => 0, "character" => 0 }, "end" => { "line" => 0, "character" => 0 } }, "newText" => "# formatted\n" }])
    end
  when "shutdown"
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => nil)
  when "exit"
    exit 0
  end
end
