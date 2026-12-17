//! Consult-compatible ripgrep input parsing and command construction.

use std::{cmp::Ordering, path::Path};

/// The recorded `consult-ripgrep-args`, excluding the executable and dynamic pattern/path.
pub const BASE_ARGUMENTS: &[&str] = &[
    "--null", "--line-buffered", "--color=never", "--max-columns=1000", "--path-separator", "/",
    "--smart-case", "--no-heading", "--with-filename", "--line-number", "--search-zip",
];

/// Splits Consult's separator-style input into async pattern, extra rg options, and local filter.
/// The first character is the separator; an empty input is not a Consult ripgrep query.
pub fn split_input(input: &str) -> Option<(String, Vec<String>, String)> {
    let separator = input.chars().next()?;
    let rest = &input[separator.len_utf8()..];
    let (async_input, filter) = match rest.find(separator) {
        Some(index) => (&rest[..index], &rest[index + separator.len_utf8()..]),
        None => (rest, ""),
    };
    let (pattern, options) = match async_input.split_once(" -- ") {
        Some((pattern, options)) => (pattern.trim_end(), options.split_whitespace().map(str::to_owned).collect()),
        None => (async_input, Vec::new()),
    };
    Some((pattern.to_owned(), options, filter.to_owned()))
}

/// Builds the dynamic arguments following [`BASE_ARGUMENTS`].
///
/// Supported Emacs-regexp translation is literal text plus `.`, `.*`, `\\(`, `\\)`, and
/// `\\|`; multiple whitespace-delimited terms become Consult's PCRE lookaheads.
pub fn build_arguments(pattern: &str, extra_options: &[String]) -> Result<Vec<String>, String> {
    let terms: Vec<_> = pattern.split_whitespace().collect();
    if terms.is_empty() { return Err("empty ripgrep pattern".into()); }
    let translated = terms.into_iter().map(translate_emacs_regexp).collect::<Result<Vec<_>, _>>()?;
    let mut arguments = extra_options.to_vec();
    let expression = if translated.len() == 1 { translated[0].clone() } else {
        arguments.push("-P".into());
        format!("^{}", translated.into_iter().map(|term| format!("(?=.*{term})")).collect::<String>())
    };
    arguments.extend(["-e".into(), expression]);
    Ok(arguments)
}

/// Starts a recorded Consult ripgrep command. Spawning is left to the process manager.
pub fn command(pattern: &str, extra_options: &[String], directory: &Path) -> Result<std::process::Command, String> {
    let mut command = std::process::Command::new("rg");
    command.args(BASE_ARGUMENTS);
    command.args(build_arguments(pattern, extra_options)?);
    command.arg(directory);
    Ok(command)
}

/// Converts the subset of Emacs regexp syntax S4 promises to support.
pub fn translate_emacs_regexp(pattern: &str) -> Result<String, String> {
    let mut translated = String::new();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            match characters.next() {
                Some(group @ ('(' | ')' | '|')) => translated.push(group),
                Some(other) => { translated.push('\\'); translated.push(other); }
                None => return Err("trailing backslash in ripgrep pattern".into()),
            }
        } else { translated.push(character); }
    }
    Ok(translated)
}

/// Parses `path\0line:text` from `rg --null --line-number` output.
pub fn candidate(line: &str) -> Option<String> {
    let (path, line_and_text) = line.split_once('\0')?;
    let (number, text) = line_and_text.split_once(':')?;
    number.parse::<usize>().ok()?;
    Some(format!("{path}:{number}:{text}"))
}

/// Parses a display candidate into a relative path and one-based line number.
pub fn selection(candidate: &str) -> Option<(&str, usize)> {
    let (path, rest) = candidate.split_once(':')?;
    let (line, _) = rest.split_once(':')?;
    Some((path, line.parse().ok()?))
}

fn candidate_parts(candidate: &str) -> Option<(&str, usize, &str)> {
    let (path, rest) = candidate.split_once(':')?;
    let (line, text) = rest.split_once(':')?;
    Some((path, line.parse().ok()?, text))
}

/// Orders ripgrep candidates by path, numeric line number, then matched text.
pub fn compare_candidates(left: &str, right: &str) -> Ordering {
    match (candidate_parts(left), candidate_parts(right)) {
        (Some(left), Some(right)) => left.0.cmp(right.0).then_with(|| left.1.cmp(&right.1)).then_with(|| left.2.cmp(right.2)),
        _ => left.cmp(right),
    }
}
