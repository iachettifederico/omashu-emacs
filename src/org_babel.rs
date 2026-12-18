//! Org Babel block recognition and result formatting (M16 S4).

use ropey::Rope;

#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub language: String,
    pub body: String,
    pub results: String,
    pub file: Option<String>,
    pub end: usize,
    pub old_results_end: usize,
}

pub(crate) fn block_at(text: &Rope, point: usize) -> Option<Block> {
    let point_line = text.char_to_line(point.min(text.len_chars()));
    let mut begin = None;
    for line in (0..=point_line).rev() {
        let source = line_text(text, line);
        if source.to_ascii_lowercase().starts_with("#+end_src") { return None; }
        if source.to_ascii_lowercase().starts_with("#+begin_src") { begin = Some(line); break; }
    }
    let begin = begin?;
    let header = line_text(text, begin);
    let mut words = header["#+begin_src".len()..].split_whitespace();
    let language = words.next()?.to_ascii_lowercase();
    let header_words = header.split_whitespace().collect::<Vec<_>>();
    let results = header_words.windows(2).find_map(|words| (words[0] == ":results").then_some(words[1])).unwrap_or("value").to_owned();
    let file = header_words.windows(2).find_map(|words| (words[0] == ":file").then(|| words[1].to_owned()));
    let mut end_line = None;
    for line in begin + 1..text.len_lines() {
        if line_text(text, line).to_ascii_lowercase().starts_with("#+end_src") { end_line = Some(line); break; }
    }
    let end_line = end_line?;
    if point_line < begin || point_line > end_line { return None; }
    let body = (begin + 1..end_line).map(|line| line_text(text, line)).collect::<Vec<_>>().join("\n");
    let end = if end_line + 1 < text.len_lines() { text.line_to_char(end_line + 1) } else { text.len_chars() };
    let mut old_results_end = end;
    let mut line = end_line + 1;
    if line < text.len_lines() && line_text(text, line).is_empty() { line += 1; }
    if line < text.len_lines() && line_text(text, line).eq_ignore_ascii_case("#+RESULTS:") {
        line += 1;
        while line < text.len_lines() && (line_text(text, line).starts_with(": ") || line_text(text, line).starts_with("[[file:")) { line += 1; }
        old_results_end = if line < text.len_lines() { text.line_to_char(line) } else { text.len_chars() };
    }
    Some(Block { language, body, results, file, end, old_results_end })
}

fn line_text(text: &Rope, line: usize) -> String {
    text.line(line).chars().collect::<String>().trim_end_matches('\n').to_owned()
}

pub(crate) fn result_text(value: &str) -> String {
    let mut result = String::from("\n#+RESULTS:\n");
    for line in value.trim_end_matches('\n').split('\n') { result.push_str(": "); result.push_str(line); result.push('\n'); }
    result
}

pub(crate) fn raw_result_text(value: &str) -> String { format!("\n#+RESULTS:\n{}\n", value.trim_end_matches('\n')) }
