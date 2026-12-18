//! Line-local presentation rules for Org Modern's recorded defaults (M16 S3).

use ropey::Rope;
use crate::invisible::InvisibleRange;

pub(crate) fn ranges_in_lines(text: &Rope, first: usize, last: usize) -> Vec<InvisibleRange> {
    let mut ranges = Vec::new();
    for line_no in first..last.min(text.len_lines()) {
        let start = text.line_to_char(line_no);
        let end = if line_no + 1 < text.len_lines() { text.line_to_char(line_no + 1).saturating_sub(1) } else { text.len_chars() };
        let chars = (start..end).map(|index| text.char(index)).collect::<Vec<_>>();
        let replace = |ranges: &mut Vec<InvisibleRange>, from, to, display| ranges.push(InvisibleRange::display(start + from, start + to, display));
        let stars = chars.iter().take_while(|character| **character == '*').count();
        if stars > 0 && chars.get(stars) == Some(&' ') { replace(&mut ranges, 0, stars, match stars { 1 => "▼", 2 => "▽", 3 => "⯆", _ => "▿" }); }
        if chars.starts_with(&['#', '+']) {
            let marker = if chars.starts_with(&['#', '+', 'b', 'e', 'g', 'i', 'n', '_']) { 8 } else if chars.starts_with(&['#', '+', 'e', 'n', 'd', '_']) { 6 } else { 2 };
            replace(&mut ranges, 0, marker, "");
        }
        if matches!(chars.get(0..2), Some(['-' | '+' | '*', ' '])) { replace(&mut ranges, 0, 1, match chars[0] { '-' => "–", '+' => "◦", _ => "•" }); }
        if chars.first() == Some(&'|') {
            for (column, character) in chars.iter().enumerate() {
                if matches!(*character, '|' | '+') { replace(&mut ranges, column, column + 1, "   "); }
                if *character == '-' && chars.iter().all(|character| matches!(character, '-' | '+' | '|')) { replace(&mut ranges, column, column + 1, " "); }
            }
        }
        if chars.iter().all(|character| *character == '-') && chars.len() >= 5 { replace(&mut ranges, 0, chars.len(), " "); }
        for at in find_all(&chars, &['[', ' ', ']']) { replace(&mut ranges, at, at + 3, "□"); }
        for at in find_all(&chars, &['[', 'X', ']']) { replace(&mut ranges, at, at + 3, "☑"); }
        if let Some(at) = find_word(&chars, "TODO") {
            replace(&mut ranges, at, at + 1, " T");
            replace(&mut ranges, at + 3, at + 4, "O ");
        }
        if let Some(at) = find_word(&chars, "DONE") {
            replace(&mut ranges, at, at + 1, " D");
            replace(&mut ranges, at + 3, at + 4, "E ");
        }
        if let Some(at) = find_priority(&chars) { replace(&mut ranges, at, at + 1, " "); replace(&mut ranges, at + 3, at + 4, " "); }
        for (begin, finish) in tags(&chars) {
            if begin + 1 < finish { ranges.push(InvisibleRange::display(start + begin + 1, start + begin + 2, &format!(" {}", chars[begin + 1]))); }
            if finish > begin + 2 { ranges.push(InvisibleRange::display(start + finish - 1, start + finish, &format!("{} ", chars[finish - 1]))); }
        }
        if chars.first() == Some(&'<') && chars.last() == Some(&'>') { replace(&mut ranges, 0, 1, " "); replace(&mut ranges, chars.len() - 1, chars.len(), " "); }
    }
    ranges
}

pub(crate) fn highlights(text: &Rope, first: usize, last: usize) -> Vec<(usize, usize, usize, String)> {
    let mut spans = Vec::new();
    for line_no in first..last.min(text.len_lines()) {
        let chars = text.line(line_no).chars().filter(|character| *character != '\n').collect::<Vec<_>>();
        let add = |spans: &mut Vec<_>, start, end, face: &str| if start < end { spans.push((line_no, start, end, face.into())); };
        if let Some(at) = find_word(&chars, "TODO") { add(&mut spans, at, at + 4, "org-modern-todo"); }
        if let Some(at) = find_word(&chars, "DONE") {
            add(&mut spans, at, at + 4, "org-modern-done");
            let stars = chars.iter().take_while(|character| **character == '*').count();
            add(&mut spans, at + 4, at + 5, &format!("org-level-{stars}"));
        }
        if let Some(at) = find_all(&chars, &['[', 'X', ']']).into_iter().next() {
            add(&mut spans, at, at + 3, "(org-headline-done org-checkbox)");
            add(&mut spans, at + 3, chars.len(), "(org-headline-done)");
        }
        if let Some(at) = find_priority(&chars) { add(&mut spans, at, at + 4, "org-modern-priority"); }
        let stars = chars.iter().take_while(|character| **character == '*').count();
        let tag_outer_face = if chars.windows(4).any(|word| word == ['D', 'O', 'N', 'E']) { format!("(org-headline-done org-headline-done org-level-{stars})") } else { format!("org-level-{stars}") };
        for (begin, finish) in tags(&chars) {
            add(&mut spans, begin, begin + 1, &tag_outer_face);
            add(&mut spans, begin + 1, finish, "org-modern-tag");
            add(&mut spans, finish, finish + 1, &tag_outer_face);
        }
        if chars.first() == Some(&'<') && chars.last() == Some(&'>') { add(&mut spans, 0, chars.len(), "org-modern-date-active"); }
        if chars.iter().all(|character| *character == '-') && chars.len() >= 5 { add(&mut spans, 0, chars.len(), "org-modern-horizontal-rule"); }
        if chars.starts_with(&['#', '+']) && let Some(at) = chars.iter().position(|character| *character == '_') {
            let end = chars[at + 1..].iter().position(|character| character.is_whitespace()).map_or(chars.len(), |offset| at + 1 + offset);
            let face = if chars.starts_with(&['#', '+', 'b']) { "(org-block-begin-line org-modern-block-name)" } else { "(org-block-end-line org-modern-block-name)" };
            add(&mut spans, at + 1, end, face);
        }
        if chars.first() == Some(&'|') {
            let separator = chars.iter().all(|character| matches!(character, '|' | '+' | '-'));
            for (column, character) in chars.iter().enumerate() {
                if matches!(*character, '|' | '+') { add(&mut spans, column, column + 1, if separator { "((:inherit org-table :inverse-video t) (:overline t) (:height 0.1))" } else { "(:inherit org-table :inverse-video t)" }); }
                if separator && *character == '-' { add(&mut spans, column, column + 1, "(org-table (:overline t) (:height 0.1))"); }
            }
        }
    }
    spans
}

fn find_word(chars: &[char], word: &str) -> Option<usize> {
    let word = word.chars().collect::<Vec<_>>();
    chars.windows(word.len()).enumerate().find_map(|(at, window)| (window == word && (at == 0 || !chars[at - 1].is_alphanumeric())).then_some(at))
}
fn find_all(chars: &[char], needle: &[char]) -> Vec<usize> { chars.windows(needle.len()).enumerate().filter_map(|(at, window)| (window == needle).then_some(at)).collect() }
fn find_priority(chars: &[char]) -> Option<usize> { chars.windows(4).position(|window| window[0] == '[' && window[1] == '#' && window[3] == ']') }
fn tags(chars: &[char]) -> Vec<(usize, usize)> {
    let Some(mut at) = chars.iter().rposition(|character| *character == ' ') else { return Vec::new(); };
    while at < chars.len() && chars[at] == ' ' { at += 1; }
    let mut result = Vec::new();
    while at < chars.len() && chars[at] == ':' {
        let Some(close) = (at + 1..chars.len()).find(|index| chars[*index] == ':') else { break; };
        result.push((at, close)); at = close;
    }
    result
}
