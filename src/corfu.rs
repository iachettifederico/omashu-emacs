//! Bounded dabbrev-style in-buffer completion for Corfu (M14 S7).

use crate::buffer::Buffer;

/// The recorded Corfu candidate box width, in terminal cells.
pub const POPUP_WIDTH: usize = 15;
/// A popup update examines at most this many buffer characters.  Large generated
/// buffers therefore cannot turn an idle timer into an unbounded UI stall.
pub const SCAN_CAP: usize = 100_000;

/// Display state for the in-buffer completion popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    pub candidates: Vec<String>,
    pub selection: usize,
    pub width: usize,
    pub(crate) prefix_start: usize,
    pub(crate) prefix_end: usize,
}

/// Whether the buffer has a nonempty word prefix immediately before point.
pub fn has_word_prefix(buffer: &Buffer) -> bool {
    buffer.point_char_index() > 0 && buffer.char_at(buffer.point_char_index() - 1).is_some_and(word_char)
}

impl Popup {
    /// Builds one popup from the current buffer.  This is called once when the
    /// idle deadline fires, never from the renderer.
    pub fn from_buffer(buffer: &Buffer) -> Option<Self> {
        let prefix_end = buffer.point_char_index();
        let mut prefix_start = prefix_end;
        while prefix_start > 0 && buffer.char_at(prefix_start - 1).is_some_and(word_char) { prefix_start -= 1; }
        if prefix_start == prefix_end { return None; }
        let prefix = (prefix_start..prefix_end).filter_map(|index| buffer.char_at(index)).collect::<String>();
        let mut at_word_end = prefix_end;
        while buffer.char_at(at_word_end).is_some_and(word_char) { at_word_end += 1; }
        let at_word = (prefix_start..at_word_end).filter_map(|index| buffer.char_at(index)).collect::<String>();

        let mut words = Vec::<String>::new();
        let mut start = None;
        let limit = buffer.size().min(SCAN_CAP);
        for index in 0..=limit {
            let character = (index < limit).then(|| buffer.char_at(index)).flatten();
            if character.is_some_and(word_char) {
                start.get_or_insert(index);
            } else if let Some(word_start) = start.take() {
                let word = (word_start..index).filter_map(|offset| buffer.char_at(offset)).collect::<String>();
                if word != at_word && word.starts_with(&prefix) && !words.contains(&word) { words.push(word); }
            }
        }
        words.sort_by(|left, right| left.chars().count().cmp(&right.chars().count()).then_with(|| left.cmp(right)));
        (!words.is_empty()).then_some(Self { candidates: words, selection: 0, width: POPUP_WIDTH, prefix_start, prefix_end })
    }

    pub(crate) fn next(&mut self) { self.selection = (self.selection + 1) % self.candidates.len(); }
    pub(crate) fn previous(&mut self) { self.selection = (self.selection + self.candidates.len() - 1) % self.candidates.len(); }
    pub(crate) fn selected(&self) -> &str { &self.candidates[self.selection] }
}

fn word_char(character: char) -> bool { character.is_alphanumeric() || character == '_' }
