//! Bounded, rope-backed candidates for expand-region.
//!
//! Each function below names the `er/` expansion it ports.  Candidates use
//! character offsets and `expand` applies the same strict-containment and tie
//! ordering as `er--expand-region-1`.

use std::cmp::Reverse;

use crate::{buffer::Buffer, electric::Lexer};

pub type Region = (usize, usize);

const SCAN_LIMIT: usize = 64 * 1024;

/// Expands to the smallest strict candidate containing the active region.
pub fn expand(buffer: &mut Buffer) -> bool {
    let point = buffer.point_char_index();
    let mark = buffer.active_mark_char_index().unwrap_or(point);
    let current = (point.min(mark), point.max(mark));

    // S5 deliberately replaces recorded er/ behavior only where a grammar is
    // available.  The tree walk is O(depth); syntax converts its byte offsets
    // before this module sees them.
    if let Some(mut candidates) = buffer.syntax_expansion_candidates(current.0, current.1) {
        if let Some(line) = buffer.statement_line_candidate(current.0, current.1) { candidates.push(line); }
        candidates.push((0, buffer.size()));
        return select_smallest_strict(buffer, current, candidates);
    }

    let mut candidates = basic_candidates(buffer, point);
    match buffer.mode_name() {
        "text-mode" => candidates.extend(text_candidates(buffer, point)),
        "ruby-mode" => candidates.extend(ruby_block_candidates(buffer, point)),
        "js-json-mode" | "json-mode" | "js-mode" | "js-ts-mode" => {}
        _ => {}
    }
    candidates.push((0, buffer.size())); // er/mark-defun at the buffer level
    select_smallest_strict(buffer, current, candidates)
}

fn select_smallest_strict(buffer: &mut Buffer, current: Region, candidates: Vec<Region>) -> bool {
    let best = candidates.into_iter()
        .filter(|&(start, end)| start <= current.0 && end >= current.1 && end - start > current.1 - current.0)
        .min_by_key(|&(start, end)| (Reverse(start), end));
    if let Some((start, end)) = best {
        buffer.set_point(start).expect("candidate is in buffer");
        buffer.set_mark_at(end).expect("candidate is in buffer");
        true
    } else { false }
}

/// A bounded character window around point, never a materialized whole buffer.
fn window(buffer: &Buffer, point: usize) -> (usize, Vec<char>) {
    let start = point.saturating_sub(SCAN_LIMIT);
    let end = point.saturating_add(SCAN_LIMIT).min(buffer.size());
    let text = buffer
        .substring(start, end)
        .expect("bounded window is in buffer");
    (start, text.chars().collect())
}

/// `er/mark-word` and `er/mark-symbol`.
fn word_candidate(buffer: &Buffer, point: usize) -> Option<Region> {
    let len = buffer.size();
    let word_at_point = point < len && is_word(buffer.char_at(point)?);
    let word_before_point = point > 0 && is_word(buffer.char_at(point - 1)?);
    if !word_at_point && !word_before_point {
        return None;
    }

    let mut start = point;
    while start > 0 && is_word(buffer.char_at(start - 1).expect("in buffer")) {
        start -= 1;
    }
    let mut end = point;
    while end < len && is_word(buffer.char_at(end).expect("in buffer")) {
        end += 1;
    }
    Some((start, end))
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `er/mark-method-call`.
fn method_call_candidate(buffer: &Buffer, point: usize) -> Option<Region> {
    let (word_start, mut end) = word_candidate(buffer, point)?;
    let mut start = word_start;
    let scan_start = point.saturating_sub(SCAN_LIMIT);
    while start > scan_start {
        let character = buffer.char_at(start - 1).expect("in buffer");
        if is_word(character) || character == '.' {
            start -= 1;
        } else {
            break;
        }
    }
    if buffer.char_at(end) == Some('(') {
        let (_, chars) = window(buffer, point);
        // Pair candidates already cover this form; retaining the call makes a
        // dot-chain with arguments one semantic step, as er/mark-method-call.
        let mut depth = 0usize;
        while end < buffer.size() {
            match buffer.char_at(end).expect("in buffer") {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((start, end + 1));
                    }
                }
                _ => {}
            }
            end += 1;
            if end.saturating_sub(point) > chars.len() {
                break;
            }
        }
    }
    Some((start, end))
}

/// `er/mark-inside-quotes`, `er/mark-outside-quotes`, and pair expansions.
/// The electric-pair lexer is shared so delimiters in Ruby/JavaScript strings
/// and comments never become structural pairs.
fn lexical_candidates(buffer: &Buffer, point: usize) -> Vec<Region> {
    let (offset, chars) = window(buffer, point);
    let mut candidates = Vec::new();
    let mut pairs = Vec::new();
    let mut quote_start = None;
    let mut lexer = Lexer::new(buffer.mode_name());

    for (index, character) in chars.iter().copied().enumerate() {
        let position = offset + index;
        let was_in_quote = lexer.in_quote();
        let non_code = lexer.consume(character);
        let is_in_quote = lexer.in_quote();

        if !was_in_quote && is_in_quote {
            quote_start = Some(position);
            continue;
        }
        if was_in_quote {
            if !is_in_quote
                && let Some(start) = quote_start.take()
                && start < point
                && point < position
            {
                candidates.push((start + 1, position));
                candidates.push((start, position + 1));
            }
            continue;
        }
        if non_code {
            continue;
        }

        match character {
            '(' | '[' | '{' => pairs.push((character, position)),
            ')' | ']' | '}' => {
                if let Some((open, start)) = pairs.pop()
                    && matches!((open, character), ('(', ')') | ('[', ']') | ('{', '}'))
                    && start < point
                    && point < position
                {
                    let (inside_start, inside_end) =
                        trim_pair_contents(buffer, start + 1, position);
                    candidates.push((inside_start, inside_end));
                    candidates.push((start, position + 1));
                }
            }
            _ => {}
        }
    }
    candidates
}

fn trim_pair_contents(buffer: &Buffer, mut start: usize, mut end: usize) -> Region {
    while start < end && buffer.char_at(start).is_some_and(char::is_whitespace) {
        start += 1;
    }
    while end > start && buffer.char_at(end - 1).is_some_and(char::is_whitespace) {
        end -= 1;
    }
    (start, end)
}

fn basic_candidates(buffer: &Buffer, point: usize) -> Vec<Region> {
    let mut candidates = lexical_candidates(buffer, point);
    if let Some(region) = word_candidate(buffer, point) {
        candidates.push(region);
    }
    if let Some(region) = method_call_candidate(buffer, point) {
        candidates.push(region);
    }
    candidates
}

/// `er/mark-text-sentence` and `er/mark-text-paragraph`.
fn text_candidates(buffer: &Buffer, point: usize) -> Vec<Region> {
    let (offset, chars) = window(buffer, point);
    let local_point = point - offset;
    let mut candidates = Vec::new();

    // `er/mark-text-sentence` uses Emacs's sentence motion.  In these prose
    // modes it grows from the current word through the preceding sentence.
    let mut sentence_start = local_point;
    while sentence_start > 0 && !is_sentence_end(chars[sentence_start - 1]) {
        sentence_start -= 1;
    }
    while sentence_start > 0 && chars[sentence_start - 1].is_whitespace() {
        sentence_start -= 1;
    }
    while sentence_start > 0 && !is_sentence_end(chars[sentence_start - 1]) {
        sentence_start -= 1;
    }
    if sentence_start > 0 && is_sentence_end(chars[sentence_start - 1]) {
        sentence_start -= 1;
        while sentence_start > 0 && !is_sentence_end(chars[sentence_start - 1]) {
            sentence_start -= 1;
        }
    }
    while sentence_start < chars.len() && chars[sentence_start].is_whitespace() {
        sentence_start += 1;
    }
    let mut sentence_end = local_point;
    while sentence_end < chars.len() && !is_sentence_end(chars[sentence_end]) {
        sentence_end += 1;
    }
    if sentence_end < chars.len() {
        // At the first sentence, `forward-sentence` continues through the
        // following sentence when expansion has already consumed its word.
        if sentence_start == 0 {
            let mut next = sentence_end + 1;
            while next < chars.len() && chars[next].is_whitespace() && chars[next] != '\n' {
                next += 1;
            }
            if next < chars.len() && chars[next] != '\n' {
                while next < chars.len() && !is_sentence_end(chars[next]) {
                    next += 1;
                }
                if next < chars.len() {
                    sentence_end = next;
                }
            }
        }
        candidates.push((offset + sentence_start, offset + sentence_end + 1));
    }

    let mut paragraph_start = 0;
    for index in 0..local_point.saturating_sub(1) {
        if chars[index] == '\n' && chars[index + 1] == '\n' {
            paragraph_start = index + 2;
        }
    }
    let mut paragraph_end = chars.len();
    for index in local_point..chars.len().saturating_sub(1) {
        if chars[index] == '\n' && chars[index + 1] == '\n' {
            // `mark-paragraph` includes the first newline of the separator.
            paragraph_end = index + 1;
            break;
        }
    }
    candidates.push((offset + paragraph_start, offset + paragraph_end));
    candidates
}

fn is_sentence_end(character: char) -> bool {
    matches!(character, '.' | '!' | '?')
}

/// `er/mark-ruby-block-up`, ported from ruby-mode-expansions.el rather than
/// Tree-sitter: Buffer has no public Ruby node API and expand-region itself
/// uses ruby-mode's `ruby-beginning-of-block` / `ruby-end-of-block` behavior.
fn ruby_block_candidates(buffer: &Buffer, point: usize) -> Vec<Region> {
    let (offset, chars) = window(buffer, point);
    // Keep lexical state across lines: Ruby strings and comments can span the
    // window, and their apparent keywords must never affect block nesting.
    let mut lexer = Lexer::new("ruby-mode");
    let code = chars.iter().map(|&character| if lexer.consume(character) { ' ' } else { character }).collect::<Vec<_>>();
    let mut stack = Vec::new();
    let mut candidates = Vec::new();
    let mut line_start = 0;

    for line_end in 0..=code.len() {
        if line_end != code.len() && code[line_end] != '\n' { continue; }
        let line = &code[line_start..line_end];
        if ruby_line_ends_block(line) && let Some(start) = stack.pop() {
            let end = offset + (line_end + 1).min(code.len());
            if start < point && point < end { candidates.push((start, end)); }
        }
        if let Some(indentation) = ruby_block_opener(line) {
            stack.push(offset + line_start + indentation);
        }
        line_start = line_end + 1;
    }
    candidates
}

fn ruby_line_ends_block(line: &[char]) -> bool {
    let trimmed = trim_start(line);
    trimmed.starts_with(&['e', 'n', 'd']) && trimmed.get(3).is_none_or(|character| !is_word(*character))
}

/// Returns a block opener's indentation only when its keyword begins a Ruby
/// statement. Modifier `if`/`unless`/`while`/`until` therefore stay expressions.
fn ruby_block_opener(line: &[char]) -> Option<usize> {
    let mut index = 0;
    let mut previous_word = None;
    while index < line.len() {
        while index < line.len() && line[index].is_whitespace() { index += 1; }
        let statement_start = line[..index].iter().all(|character| character.is_whitespace())
            || previous_word.as_deref() == Some("then")
            || index > 0 && matches!(line[index - 1], ';' | '=' | '(' | '[' | '{' | ',' | ':' | '+' | '-' | '*' | '/' | '%' | '!' | '&' | '|' | '<' | '>');
        let start = index;
        while index < line.len() && is_word(line[index]) { index += 1; }
        if start == index { index += 1; continue; }
        let word = line[start..index].iter().collect::<String>();
        if statement_start && ruby_block_keyword(&line[start..index]) { return Some(start); }
        previous_word = Some(word);
    }
    None
}

fn trim_start(characters: &[char]) -> &[char] {
    let first = characters
        .iter()
        .position(|character| !character.is_whitespace())
        .unwrap_or(characters.len());
    &characters[first..]
}

fn ruby_block_keyword(word: &[char]) -> bool {
    matches!(
        word,
        ['c', 'l', 'a', 's', 's']
            | ['m', 'o', 'd', 'u', 'l', 'e']
            | ['d', 'e', 'f']
            | ['i', 'f']
            | ['u', 'n', 'l', 'e', 's', 's']
            | ['w', 'h', 'i', 'l', 'e']
            | ['u', 'n', 't', 'i', 'l']
            | ['c', 'a', 's', 'e']
            | ['b', 'e', 'g', 'i', 'n']
            | ['f', 'o', 'r']
            | ['d', 'o']
    )
}
