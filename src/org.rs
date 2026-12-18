//! Minimal Org-mode scanner for the recorded base mode (M16 S1).

use ropey::Rope;

use crate::invisible::InvisibleRange;

#[derive(Clone, Copy)]
pub(crate) struct Heading { pub start: usize, pub end: usize, pub subtree_end: usize, pub level: usize }

pub(crate) fn headings(text: &Rope) -> Vec<Heading> {
    let mut headings = Vec::new();
    for line in 0..text.len_lines() {
        let start = text.line_to_char(line);
        let end = if line + 1 < text.len_lines() { text.line_to_char(line + 1).saturating_sub(1) } else { text.len_chars() };
        let stars = (start..end).take_while(|index| text.char(*index) == '*').count();
        if stars > 0 && start + stars < end && text.char(start + stars) == ' ' { headings.push(Heading { start, end, subtree_end: text.len_chars(), level: stars }); }
    }
    for index in 0..headings.len() {
        headings[index].subtree_end = headings[index + 1..].iter().find(|next| next.level <= headings[index].level).map_or(text.len_chars(), |next| next.start);
    }
    headings
}

pub(crate) fn heading_at(text: &Rope, point: usize) -> Option<(usize, Vec<Heading>)> {
    let headings = headings(text);
    let line = text.char_to_line(point.min(text.len_chars()));
    let start = text.line_to_char(line);
    headings.iter().position(|heading| heading.start == start).map(|index| (index, headings))
}

pub(crate) fn fold(start: usize, end: usize) -> Option<InvisibleRange> {
    (start < end).then(|| InvisibleRange { start, end, ellipsis: Some("...".into()), display: None })
}

/// Org's `org-link-descriptive` presentation: link syntax is source text,
/// while the target (or description) is the display text.
pub fn invisible_ranges(text: &Rope) -> Vec<InvisibleRange> {
    invisible_ranges_in_lines(text, 0, text.len_lines())
}

/// Scans a small inclusive/exclusive line span without materializing Rope lines.
/// Callers maintain the surrounding sorted range index after an edit.
pub(crate) fn invisible_ranges_in_lines(text: &Rope, first: usize, last: usize) -> Vec<InvisibleRange> {
    let mut ranges = Vec::new();
    for line_no in first..last.min(text.len_lines()) {
        let start = text.line_to_char(line_no);
        let end = if line_no + 1 < text.len_lines() { text.line_to_char(line_no + 1).saturating_sub(1) } else { text.len_chars() };
        let mut index = start;
        while index + 1 < end {
            if text.char(index) != '[' || text.char(index + 1) != '[' { index += 1; continue; }
            let open = index;
            index += 2;
            let mut separator = None;
            while index + 1 < end {
                match (text.char(index), text.char(index + 1)) {
                    (']', '[') if separator.is_none() => { separator = Some(index); index += 2; }
                    (']', ']') => {
                        if let Some(separator) = separator {
                            ranges.push(InvisibleRange::new(open, separator + 2));
                        } else {
                            ranges.push(InvisibleRange::new(open, open + 2));
                        }
                        ranges.push(InvisibleRange::new(index, index + 2));
                        index += 2;
                        break;
                    }
                    _ => index += 1,
                }
            }
        }
    }
    ranges
}

/// Returns `(line, start-column, end-column, face)` spans.  Org's font-lock
/// grammar is line-oriented for the base constructs, so this deliberately does
/// not require a Tree-sitter grammar.
pub fn highlights(text: &Rope, start_line: usize, end_line: usize) -> Vec<(usize, usize, usize, String)> {
    let mut spans = Vec::new();
    let mut block: Option<String> = None;
    for line_no in start_line..end_line.min(text.len_lines()) {
        let line = text.line(line_no).chars().collect::<String>();
        let line = line.strip_suffix('\n').unwrap_or(&line);
        let lower = line.to_ascii_lowercase();
        let add = |spans: &mut Vec<_>, start, end, face: &str| if start < end { spans.push((line_no, start, end, face.into())); };
        if let Some(ref kind) = block {
            if lower.starts_with("#+end_") {
                add(&mut spans, 0, line.chars().count(), "org-block-end-line");
                block = None;
            } else if kind != "quote" { block_highlights(line_no, line, kind, &mut spans); }
            continue;
        }
        if let Some(kind) = lower.strip_prefix("#+begin_") {
            let mut words = kind.split_whitespace();
            let kind = words.next().unwrap_or("");
            block = Some(if kind == "src" { words.next().unwrap_or("") } else { kind }.to_owned());
            add(&mut spans, 0, line.chars().count(), "org-block-begin-line");
            continue;
        }
        if lower.starts_with("#+property:") {
            add(&mut spans, 0, line.chars().count(), "org-meta-line");
            continue;
        }
        if lower.starts_with("#+") {
            let key_end = line.find(char::is_whitespace).unwrap_or(line.len());
            let key_chars = line[..key_end].chars().count();
            add(&mut spans, 0, key_chars, "org-document-info-keyword");
            let value_start = line[..key_end].chars().count() + usize::from(line[key_end..].starts_with(' '));
            let face = if lower.starts_with("#+title:") { "org-document-title" } else { "org-document-info" };
            add(&mut spans, value_start, line.chars().count(), face);
            continue;
        }
        if line.starts_with('#') { add(&mut spans, 0, line.chars().count(), "font-lock-comment-face"); continue; }
        if line.starts_with('|') { add(&mut spans, 0, line.chars().count(), "org-table"); continue; }
        if let Some((stars, rest)) = heading(line) {
            let rest = rest.strip_prefix(' ').unwrap_or(rest);
            let level = stars.chars().count().min(8);
            let level_face = format!("org-level-{level}");
            let prefix = stars.chars().count() + 1;
            let done = rest.starts_with("DONE ");
            let mut at = prefix;
            if !rest.starts_with("TODO ") && !done {
                add(&mut spans, 0, line.chars().count(), &level_face);
                continue;
            }
            add(&mut spans, 0, prefix, &level_face);
            if rest.starts_with("TODO ") {
                add(&mut spans, at, at + 4, &format!("(org-todo org-todo org-level-{level})"));
                at += 4;
            }
            if done {
                add(&mut spans, at, at + 4, &format!("(org-done org-done org-level-{level})"));
                at += 4;
            }
            let before_priority = level_face.as_str();
            let after_priority = if done { format!("(org-headline-done org-headline-done org-level-{level})") } else { level_face.clone() };
            let rest_chars = line.chars().skip(at).collect::<String>();
            if let Some(priority) = rest_chars.find("[#") {
                let start = at + priority;
                if let Some(end) = line.chars().skip(start).position(|character| character == ']') {
                    let priority_face = if done { format!("(org-headline-done org-priority org-headline-done org-level-{level})") } else { format!("(org-priority org-level-{level})") };
                    add(&mut spans, at, start, before_priority);
                    add(&mut spans, start, start + end + 1, &priority_face);
                    at = start + end + 1;
                }
            }
            if let Some(tag) = line[char_byte(line, at)..].rfind(" :") {
                let tag_at = at + line[char_byte(line, at)..char_byte(line, at) + tag + 1].chars().count();
                add(&mut spans, at, tag_at, &after_priority);
                let tag_face = if done { format!("(org-headline-done org-headline-done org-tag org-level-{level})") } else { format!("(org-tag org-level-{level})") };
                let tag_end = line.chars().count();
                add(&mut spans, tag_at, tag_end.saturating_sub(1), &tag_face);
                add(&mut spans, tag_end.saturating_sub(1), tag_end, &tag_face);
            } else {
                add(&mut spans, at, line.chars().count(), &after_priority);
            }
            continue;
        }
        let chars = line.chars().collect::<Vec<_>>();
        let indentation = chars.iter().take_while(|character| **character == ' ').count();
        if matches!(chars.get(indentation..), Some(['-' | '+' | '*', ' ', ..])) { add(&mut spans, indentation, indentation + 1, "(org-list-dt)"); }
        if chars.get(indentation).is_some_and(|character| character.is_ascii_digit())
            && line[char_byte(line, indentation)..].find(". ").is_some_and(|index| index > 0)
        {
            let end = indentation + line[char_byte(line, indentation)..].find('.').unwrap() + 1;
            add(&mut spans, indentation, end, "(org-list-dt)");
        }
        if let Some(start) = line.find("[ ]") { add(&mut spans, line[..start].chars().count(), line[..start + 3].chars().count(), "(org-checkbox)"); }
        inline(line_no, line, &mut spans);
    }
    spans
}

fn heading(line: &str) -> Option<(&str, &str)> { let count = line.chars().take_while(|c| *c == '*').count(); (count > 0 && line.chars().nth(count) == Some(' ')).then(|| line.split_at(count)) }
fn char_byte(text: &str, column: usize) -> usize { text.char_indices().nth(column).map_or(text.len(), |(byte, _)| byte) }

fn block_highlights(line_no: usize, line: &str, kind: &str, spans: &mut Vec<(usize, usize, usize, String)>) {
    let add = |start, end, face: &str, spans: &mut Vec<_>| if start < end { spans.push((line_no, start, end, face.into())); };
    match kind {
        "ruby" => {
            let builtin_end = line.find(' ').unwrap_or(line.len());
            add(0, builtin_end, "(font-lock-builtin-face org-block)", spans);
            add(builtin_end, builtin_end + 1, "(org-block)", spans);
            let argument = &line[builtin_end + 1..];
            let face = if argument.starts_with(':') { "(font-lock-constant-face org-block)" } else { "(font-lock-string-face org-block)" };
            add(builtin_end + 1, line.chars().count(), face, spans);
        }
        "emacs-lisp" => {
            let string_start = line.find('\"').unwrap_or(line.len());
            let string_end = line.rfind('\"').map_or(string_start, |index| index + 1);
            add(0, string_start, "(org-block)", spans);
            add(string_start, string_end, "(font-lock-string-face org-block)", spans);
            add(string_end, line.chars().count(), "(org-block)", spans);
        }
        "sh" => {
            let builtin_end = line.find(' ').unwrap_or(line.len());
            add(0, builtin_end, "(font-lock-builtin-face org-block)", spans);
            add(builtin_end, line.chars().count(), "(org-block)", spans);
        }
        _ => add(0, line.chars().count(), "(org-block)", spans),
    }
}

fn inline(line_no: usize, line: &str, spans: &mut Vec<(usize, usize, usize, String)>) {
    let chars = line.chars().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '[' && chars.get(index + 1) == Some(&'[') {
            let rest = &line[char_byte(line, index + 2)..];
            if let Some(separator) = rest.find("][") {
                let separator = index + 2 + rest[..separator].chars().count();
                if let Some(close) = chars[separator + 2..].iter().position(|character| *character == ']') {
                    let description_end = separator + 2 + close;
                    spans.push((line_no, index, separator + 1, "org-link".into()));
                    spans.push((line_no, separator + 1, separator + 2, "org-link".into()));
                    spans.push((line_no, separator + 2, description_end - 1, "org-link".into()));
                    spans.push((line_no, description_end - 1, description_end, "org-link".into()));
                    spans.push((line_no, description_end, description_end + 1, "org-link".into()));
                    spans.push((line_no, description_end + 1, description_end + 2, "org-link".into()));
                    index = description_end + 2;
                    continue;
                }
            }
        }
        if matches!(chars[index], '*' | '/' | '_' | '=' | '~' | '+') && (index == 0 || (!chars[index - 1].is_alphanumeric() && chars[index - 1] != ':' && !(chars[index] == '/' && chars[index - 1] == '/'))) {
            let marker = chars[index];
            if let Some(end) = chars[index + 1..].iter().position(|c| *c == marker).map(|offset| index + offset + 1).filter(|end| *end > index + 1 && !chars[*end - 1].is_whitespace()) {
                let face = match marker { '*' => "(bold)", '/' => "(italic)", '_' => "(underline)", '=' => "(org-verbatim)", '~' => "(org-code)", '+' => "((:strike-through t))", _ => unreachable!() };
                spans.push((line_no, index, end + 1, face.into())); index = end + 1; continue;
            }
        }
        index += 1;
    }
    let mut from = 0;
    while let Some(found) = line[char_byte(line, from)..].find("http") {
        let start = from + line[char_byte(line, from)..char_byte(line, from) + found].chars().count();
        if start == 0 || chars[start - 1].is_whitespace() {
            let end = (start..chars.len()).find(|index| chars[*index].is_whitespace()).unwrap_or(chars.len());
            if end - start > 1 {
                spans.push((line_no, start, end - 1, "org-link".into()));
                spans.push((line_no, end - 1, end, "org-link".into()));
            } else { spans.push((line_no, start, end, "org-link".into())); }
        }
        from = start + 4;
    }
}
