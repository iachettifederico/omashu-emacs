use std::{env, io::{BufRead, BufReader, Read, Write}, os::unix::net::UnixStream, path::PathBuf, process::ExitCode, time::Duration};

use serde::{Deserialize, Serialize};

const MAX_REPLY_BYTES: u64 = 1024 * 1024;
const SERVER_REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const TIMEOUT_ENV: &str = "OMASHU_EMACS_CLIENT_TIMEOUT_MS";

#[derive(Serialize)]
#[serde(tag = "command", rename_all = "lowercase")]
enum Request { Open { file: PathBuf, line: Option<usize>, column: Option<usize>, wait: bool }, Eval { code: String } }

#[derive(Deserialize)]
struct Reply { ok: bool, result: Option<String>, error: Option<String> }

fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => { eprint!("{error}"); ExitCode::FAILURE }
    }
}

fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut wait = true;
    let mut position = None;
    let mut eval = None;
    let mut files = Vec::new();
    let mut args = args.peekable();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "-n" => wait = false,
            "-e" => {
                if eval.is_some() { return Err("-e may only be given once".into()); }
                eval = Some(args.next().ok_or("-e requires an expression")?);
            }
            "--" => files.extend(args.by_ref().map(PathBuf::from)),
            value if value.starts_with('+') => {
                if position.is_some() { return Err("only one +LINE[:COL] position may be given".into()); }
                position = Some(parse_position(value)?);
            }
            value if value.starts_with('-') => return Err(format!("unknown option: {value}\nusage: omashu-emacs-client [-n] [+LINE[:COL]] FILE... | omashu-emacs-client -e EXPR")),
            value => files.push(PathBuf::from(value)),
        }
    }
    if let Some(code) = eval {
        if !files.is_empty() || position.is_some() { return Err("-e cannot be combined with file arguments or positions".into()); }
        return print_result(send(&Request::Eval { code }, false)?);
    }
    if files.is_empty() { return Err("missing file path\nusage: omashu-emacs-client [-n] [+LINE[:COL]] FILE... | omashu-emacs-client -e EXPR".into()); }
    let cwd = env::current_dir().map_err(|error| format!("could not determine current directory: {error}"))?;
    for file in files {
        let file = if file.is_relative() { cwd.join(file) } else { file };
        if wait { println!("Waiting for Emacs..."); }
        print_result(send(&Request::Open { file, line: position.map(|value| value.0), column: position.map(|value| value.1), wait }, wait)?)?;
    }
    Ok(())
}

fn parse_position(value: &str) -> Result<(usize, usize), String> {
    let value = value.strip_prefix('+').unwrap_or(value);
    let (line, column) = value.split_once(':').unwrap_or((value, "1"));
    let line = line.parse::<usize>().ok().filter(|value| *value > 0).ok_or_else(|| format!("invalid position: +{value}"))?;
    let column = column.parse::<usize>().ok().filter(|value| *value > 0).ok_or_else(|| format!("invalid position: +{value}"))?;
    Ok((line, column))
}

fn reply_timeout() -> Duration {
    env::var(TIMEOUT_ENV).ok().and_then(|value| value.parse::<u64>().ok()).filter(|milliseconds| *milliseconds > 0)
        .map(Duration::from_millis).unwrap_or(SERVER_REPLY_TIMEOUT)
}

fn send(request: &Request, wait_for_server_edit: bool) -> Result<Reply, String> {
    let path = omashu_emacs::server::runtime_directory().join("server");
    let mut stream = UnixStream::connect(&path).map_err(|_| concat!(
        "omashu-emacs-client: can't find socket; have you started the server?\n",
        "omashu-emacs-client: To start the server in Emacs, type \"M-x server-start\".\n",
        "omashu-emacs-client: error executing alternate editor \"vim\"\n",
    ).to_owned())?;
    // A waiting client has no reply deadline: server-edit is controlled by the
    // user.  Eval and -n requests retain the bounded server-reply timeout.
    if !wait_for_server_edit { stream.set_read_timeout(Some(reply_timeout())).map_err(|error| format!("could not configure server reply timeout: {error}"))?; }
    serde_json::to_writer(&mut stream, request).map_err(|error| format!("could not encode request: {error}"))?;
    stream.write_all(b"\n").map_err(|error| format!("could not send request: {error}"))?;
    let mut line = String::new();
    let bytes = BufReader::new(stream).take(MAX_REPLY_BYTES + 1).read_line(&mut line).map_err(|error| format!("could not read server reply: {error}"))?;
    if bytes > MAX_REPLY_BYTES as usize { return Err(format!("server reply is too large (maximum {MAX_REPLY_BYTES} bytes)")); }
    serde_json::from_str(&line).map_err(|error| format!("invalid server reply: {error}"))
}

fn print_result(reply: Reply) -> Result<(), String> {
    if !reply.ok {
        // emacsclient terminates the failed evaluation's result line before
        // reporting its protocol error on stderr.
        println!();
        return Err(format!("*ERROR*: {}", reply.error.unwrap_or_else(|| "server request failed".into())));
    }
    if let Some(result) = reply.result.filter(|result| !result.is_empty()) { println!("{result}"); }
    Ok(())
}
