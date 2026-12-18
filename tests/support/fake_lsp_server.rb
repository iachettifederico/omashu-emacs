#!/usr/bin/env ruby
# Deterministic LSP stand-in for M15 integration tests. Logs client traffic and
# selected process environment; flags exercise protocol branches without Ruby gems.
require "json"
log = ENV.fetch("FAKE_LSP_LOG")
sync = Integer(ENV.fetch("FAKE_LSP_SYNC", "2"))
requests = ENV["FAKE_LSP_REQUESTS"] == "1"
crash = ENV["FAKE_LSP_CRASH"] == "1"
File.open(log, "a") { |file| file.puts(JSON.generate("event" => "env", "FAKE_DIRENV_VALUE" => ENV["FAKE_DIRENV_VALUE"])) }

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
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => { "capabilities" => { "textDocumentSync" => sync, "positionEncoding" => "utf-16" } })
    send_message("jsonrpc" => "2.0", "id" => 71, "method" => "window/workDoneProgress/create", "params" => {})
    send_message("jsonrpc" => "2.0", "id" => 72, "method" => "workspace/configuration", "params" => {})
    send_message("jsonrpc" => "2.0", "method" => "$/progress", "params" => {})
  when "initialized"
  when "textDocument/didOpen"
    exit 9 if crash
  when "shutdown"
    send_message("jsonrpc" => "2.0", "id" => message["id"], "result" => nil)
  when "exit"
    exit 0
  end
end
