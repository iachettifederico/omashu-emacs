//! Point-local matching-delimiter lookup for `show-paren-mode`.

use ropey::Rope;

/// Emacs's `blink-matching-paren-distance`; do not search an entire minified file.
const MAX_MATCHING_DISTANCE: usize = 102_400;

/// Returns the character range of the delimiter matching point's adjacent delimiter.
///
/// Point after a closer highlights its opener; point before an opener highlights its closer.
/// Offsets are Unicode scalar indices, matching `Buffer` and render face spans.
pub fn matching_delimiter(text: &Rope, point: usize) -> Option<std::ops::Range<usize>> {
    let (at, opening) = if point < text.len_chars() && opener(text.get_char(point)?).is_some() {
        (point, true)
    } else if point > 0 && closer(text.get_char(point - 1)?).is_some() {
        (point - 1, false)
    } else {
        return None;
    };
    let delimiter = text.get_char(at)?;
    let matching = if opening {
        let close = opener(delimiter)?;
        let mut depth = 0;
        let end = (at + 1).saturating_add(MAX_MATCHING_DISTANCE).min(text.len_chars());
        (at + 1..end).find(|&index| {
            let character = text.get_char(index).expect("index bounded by rope length");
            if character == delimiter { depth += 1; }
            if character == close {
                if depth == 0 { return true; }
                depth -= 1;
            }
            false
        })
    } else {
        let open = closer(delimiter)?;
        let mut depth = 0;
        let start = at.saturating_sub(MAX_MATCHING_DISTANCE);
        (start..at).rev().find(|&index| {
            let character = text.get_char(index).expect("index bounded by rope length");
            if character == delimiter { depth += 1; }
            if character == open {
                if depth == 0 { return true; }
                depth -= 1;
            }
            false
        })
    }?;
    Some(matching..matching + 1)
}

fn opener(character: char) -> Option<char> { match character { '(' => Some(')'), '[' => Some(']'), '{' => Some('}'), _ => None } }
fn closer(character: char) -> Option<char> { match character { ')' => Some('('), ']' => Some('['), '}' => Some('{'), _ => None } }
