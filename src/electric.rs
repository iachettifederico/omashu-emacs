//! Emacs-compatible electric-pair decisions for the self-insert hot path.
//!
//! Pair-balance preservation lexes a bounded 64 KiB window around point.  This
//! covers multiline forms without materializing the full rope; delimiters in
//! Ruby and JavaScript strings/comments do not affect the balance.

use crate::buffer::Buffer;

const BALANCE_SCAN_LIMIT: usize = 64 * 1024;

pub fn self_insert(buffer: &mut Buffer, character: char) {
    // A quote is both its opener and closer.  At an existing quote electric-pair
    // skips it before considering whether it would normally open a new pair.
    if is_closer(buffer.mode_name(), character) && buffer.char_at(buffer.point_char_index()) == Some(character) {
        buffer.forward_char();
    } else if let Some(close) = matching_open(buffer.mode_name(), character) {
        insert_open(buffer, character, close);
    } else if buffer.region_active() {
        buffer.delete_region();
        buffer.insert_str(&character.to_string());
    } else {
        buffer.insert_str(&character.to_string());
    }
}

pub fn delete_backward(buffer: &mut Buffer) -> bool {
    let point = buffer.point_char_index();
    let Some(open) = point.checked_sub(1).and_then(|index| buffer.char_at(index)) else { return false; };
    let Some(close) = buffer.char_at(point) else { return false; };
    if matching_open(buffer.mode_name(), open) == Some(close) {
        let _ = buffer.delete_range(point - 1, point + 1);
        true
    } else {
        false
    }
}

pub fn newline_between_pairs(buffer: &mut Buffer) -> bool {
    let point = buffer.point_char_index();
    let Some(open) = point.checked_sub(1).and_then(|index| buffer.char_at(index)) else { return false; };
    let Some(close) = buffer.char_at(point) else { return false; };
    if matching_open(buffer.mode_name(), open) != Some(close) { return false; }
    let indent = if matches!(buffer.mode_name(), "js-json-mode" | "json-mode") { "    " } else { "" };
    buffer.insert_str(&format!("\n{indent}\n"));
    let _ = buffer.set_point(point + 1 + indent.chars().count());
    true
}

fn insert_open(buffer: &mut Buffer, open: char, close: char) {
    if let Some((start, end)) = active_region(buffer) {
        let text = buffer.substring(start, end).expect("active region is in buffer");
        let _ = buffer.delete_range(start, end);
        buffer.insert_str(&open.to_string());
        buffer.insert_str(&text);
        buffer.insert_str(&close.to_string());
        let _ = buffer.set_point(start + 1);
        buffer.deactivate_mark();
        return;
    }

    let reuse_close = if open == close {
        buffer.char_at(buffer.point_char_index()) == Some(close)
    } else {
        unbalanced_closer_ahead(buffer, open, close)
    };
    let point = buffer.point_char_index();
    buffer.insert_str(&open.to_string());
    // Read-only buffers reject the insertion.  Do not continue electric-pair
    // processing (in particular, never subtract one from point zero).
    if buffer.point_char_index() == point { return; }
    if !reuse_close {
        buffer.insert_str(&close.to_string());
        let _ = buffer.set_point(buffer.point_char_index() - 1);
    }
}

fn active_region(buffer: &Buffer) -> Option<(usize, usize)> {
    let mark = buffer.active_mark_char_index()?;
    let point = buffer.point_char_index();
    Some((mark.min(point), mark.max(point)))
}

/// Returns true when the bounded lexical scan reaches a closer that is unmatched
/// at point. Inserting only the opener then preserves balance by using it.
fn unbalanced_closer_ahead(buffer: &Buffer, open: char, close: char) -> bool {
    let point = buffer.point_char_index();
    let start = point.saturating_sub(BALANCE_SCAN_LIMIT);
    let end = (point + BALANCE_SCAN_LIMIT).min(buffer.size());
    let text = buffer.substring(start, end).expect("bounded range is in buffer");
    let point_offset = point - start;
    let mut balance = 0isize;
    let mut lexer = Lexer::new(buffer.mode_name());
    for (offset, character) in text.chars().enumerate() {
        if lexer.consume(character) { continue; }
        if offset < point_offset {
            if character == open { balance += 1; }
            if character == close { balance -= 1; }
        } else {
            if character == open { balance += 1; }
            if character == close {
                balance -= 1;
                if balance < 0 { return true; }
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
enum LexState { Normal, Quote(char), LineComment, BlockComment, BlockCommentStar }

pub(crate) struct Lexer { mode: String, state: LexState, escaped: bool, slash: bool }

impl Lexer {
    pub(crate) fn new(mode: &str) -> Self { Self { mode: mode.to_owned(), state: LexState::Normal, escaped: false, slash: false } }

    /// True while the scanner is inside a quoted string.
    pub(crate) fn in_quote(&self) -> bool { matches!(self.state, LexState::Quote(_)) }

    /// Consumes string/comment syntax and reports whether CHARACTER is non-code.
    pub(crate) fn consume(&mut self, character: char) -> bool {
        match self.state {
            LexState::Quote(quote) => {
                if self.escaped { self.escaped = false; }
                else if character == '\\' { self.escaped = true; }
                else if character == quote { self.state = LexState::Normal; }
                true
            }
            LexState::LineComment => {
                if character == '\n' { self.state = LexState::Normal; }
                true
            }
            LexState::BlockComment => {
                if character == '*' { self.state = LexState::BlockCommentStar; }
                true
            }
            LexState::BlockCommentStar => {
                self.state = if character == '/' { LexState::Normal } else { LexState::BlockComment };
                true
            }
            LexState::Normal => self.consume_normal(character),
        }
    }

    fn consume_normal(&mut self, character: char) -> bool {
        let ruby = self.mode == "ruby-mode";
        let javascript = matches!(self.mode.as_str(), "js-json-mode" | "json-mode" | "js-mode" | "js-ts-mode");
        if matches!(character, '"' | '\'') {
            self.state = LexState::Quote(character);
            self.slash = false;
            return true;
        }
        if ruby && character == '#' { self.state = LexState::LineComment; return true; }
        if javascript && self.slash {
            self.slash = false;
            if character == '/' { self.state = LexState::LineComment; return true; }
            if character == '*' { self.state = LexState::BlockComment; return true; }
        }
        self.slash = javascript && character == '/';
        false
    }
}

fn matching_open(mode: &str, character: char) -> Option<char> {
    match character {
        '(' => Some(')'), '[' => Some(']'), '{' => Some('}'), '"' => Some('"'),
        '\'' | '`' if quote_pairs(mode) => Some(character),
        _ => None,
    }
}

fn is_closer(mode: &str, character: char) -> bool {
    matches!(character, ')' | ']' | '}' | '"') || (quote_pairs(mode) && matches!(character, '\'' | '`'))
}

fn quote_pairs(mode: &str) -> bool { matches!(mode, "ruby-mode" | "js-json-mode" | "json-mode" | "js-mode" | "js-ts-mode") }
