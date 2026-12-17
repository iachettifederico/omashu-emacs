//! Point-local matching-delimiter lookup for `show-paren-mode`.

/// Returns the character range of the delimiter matching point's adjacent delimiter.
///
/// Point after a closer highlights its opener; point before an opener highlights its closer.
/// Offsets are Unicode scalar indices, matching `Buffer` and render face spans.
pub fn matching_delimiter(text: &str, point: usize) -> Option<std::ops::Range<usize>> {
    let characters = text.chars().collect::<Vec<_>>();
    let (at, opening) = if point < characters.len() && opener(characters[point]).is_some() {
        (point, true)
    } else if point > 0 && closer(characters[point - 1]).is_some() {
        (point - 1, false)
    } else {
        return None;
    };
    let delimiter = characters[at];
    let matching = if opening {
        let close = opener(delimiter)?;
        let mut depth = 0;
        (at + 1..characters.len()).find(|&index| {
            if characters[index] == delimiter { depth += 1; }
            if characters[index] == close {
                if depth == 0 { return true; }
                depth -= 1;
            }
            false
        })
    } else {
        let open = closer(delimiter)?;
        let mut depth = 0;
        (0..at).rev().find(|&index| {
            if characters[index] == delimiter { depth += 1; }
            if characters[index] == open {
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
