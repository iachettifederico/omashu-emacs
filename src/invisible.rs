//! Per-buffer invisible source ranges used by display features and folding.
//!
//! Ranges are Unicode-scalar half-open offsets.  They retain optional ellipsis
//! text for the forthcoming outline folding UI; ordinary descriptive links use
//! no marker and therefore occupy no display cells.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvisibleRange {
    pub start: usize,
    pub end: usize,
    pub ellipsis: Option<String>,
}

impl InvisibleRange {
    pub fn new(start: usize, end: usize) -> Self { Self { start, end, ellipsis: None } }
}

pub fn normalize(mut ranges: Vec<InvisibleRange>, size: usize) -> Vec<InvisibleRange> {
    ranges.retain(|range| range.start < range.end && range.start < size);
    for range in &mut ranges { range.end = range.end.min(size); }
    ranges.sort_by_key(|range| range.start);
    ranges
}

pub fn adjust_insert(ranges: &mut [InvisibleRange], at: usize, length: usize) {
    for range in ranges {
        if at <= range.start { range.start += length; range.end += length; }
        else if at < range.end { range.end += length; }
    }
}

pub fn adjust_delete(ranges: &mut Vec<InvisibleRange>, start: usize, end: usize) {
    let length = end - start;
    for range in ranges.iter_mut() {
        range.start = adjust_position(range.start, start, end, length);
        range.end = adjust_position(range.end, start, end, length);
    }
    ranges.retain(|range| range.start < range.end);
}

fn adjust_position(position: usize, start: usize, end: usize, length: usize) -> usize {
    if position >= end { position - length } else if position > start { start } else { position }
}
