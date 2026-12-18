//! Seeing Is Believing's editor-owned annotation alignment.
//!
//! The gem supplies values; this module deliberately only normalizes `# =>`
//! columns, leaving output (`# >>`) and exception (`# ~>`) lines untouched.

fn display_width(text: &str) -> usize {
    text.chars().map(|character| {
        let value = character as u32;
        if character == '\t' { 4 }
        else if character.is_control() || matches!(value, 0x0300..=0x036f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0xfe20..=0xfe2f) { 0 }
        else if matches!(value, 0x1100..=0x115f | 0x2329..=0x232a | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe10..=0xfe19 | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff | 0x20000..=0x3fffd) { 2 }
        else { 1 }
    }).sum()
}

fn marked_parts(line: &str) -> Option<(&str, &str)> {
    let (code, mark) = line.split_once("# =>")?;
    Some((code.trim_end_matches([' ', '\t']), mark))
}

/// Consecutive line-index ranges whose source lines bear `# =>` marks.
pub fn marked_chunks(text: &str) -> Vec<std::ops::Range<usize>> {
    let lines = text.lines().collect::<Vec<_>>(); let mut chunks = Vec::new(); let mut start = None;
    for (index, line) in lines.iter().enumerate() {
        if marked_parts(line).is_some() { if start.is_none() { start = Some(index); } }
        else if let Some(first) = start.take() { chunks.push(first..index); }
    }
    if let Some(first) = start { chunks.push(first..lines.len()); }
    chunks
}

fn align_chunks(text: &str, selected: impl Fn(&std::ops::Range<usize>) -> bool) -> String {
    let ending = text.ends_with('\n'); let mut lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
    for chunk in marked_chunks(text).into_iter().filter(|chunk| selected(chunk)) {
        let width = chunk.clone().filter_map(|index| marked_parts(&lines[index]).map(|(code, _)| display_width(code))).max().unwrap_or(0);
        for index in chunk {
            let Some((code, mark)) = marked_parts(&lines[index]) else { continue; };
            let padding = " ".repeat(width + 1 - display_width(code));
            lines[index] = format!("{code}{padding}# =>{mark}");
        }
    }
    let mut result = lines.join("\n"); if ending { result.push('\n'); } result
}

/// Aligns each marked chunk one display column after its longest code text.
pub fn align_marks(text: &str) -> String { align_chunks(text, |_| true) }

/// Aligns only the marked chunk containing `line`.
pub fn align_chunk_at(text: &str, line: usize) -> String { align_chunks(text, |chunk| chunk.contains(&line)) }

/// Installs a successful xmpfilter response while retaining every gem-owned
/// output/exception line byte-for-byte, except for the editor's `# =>` spacing.
pub fn merge_output(output: &str) -> String { align_marks(output) }
