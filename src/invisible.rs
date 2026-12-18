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
    /// Replacement text for a source interval.  `None` is ordinary invisibility.
    pub display: Option<String>,
}

impl InvisibleRange {
    pub fn new(start: usize, end: usize) -> Self { Self { start, end, ellipsis: None, display: None } }
    pub fn display(start: usize, end: usize, text: &str) -> Self { Self { start, end, ellipsis: None, display: Some(text.into()) } }
}

/// One logical source line projected through its display-only invisible ranges.
/// `source_offsets` maps each displayed scalar boundary back to a source scalar;
/// `cell_columns` gives its corresponding display-cell column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayLine {
    pub text: String,
    pub source_offsets: Vec<usize>,
    pub cell_columns: Vec<usize>,
}

pub fn display_line(text: &ropey::Rope, ranges: &[InvisibleRange], start: usize, end: usize) -> DisplayLine { display(text, ranges, start, end, true) }

/// Projects an exact source interval without adding a replacement at its end boundary.
pub fn display_range(text: &ropey::Rope, ranges: &[InvisibleRange], start: usize, end: usize) -> DisplayLine { display(text, ranges, start, end, false) }

fn display(text: &ropey::Rope, ranges: &[InvisibleRange], start: usize, end: usize, include_end: bool) -> DisplayLine {
    let mut projected = String::new();
    let mut source_offsets = Vec::new();
    let mut cell_columns = vec![0];
    let mut column = 0;
    for source in start..end {
        let range = ranges.iter().find(|range| range.start <= source && source < range.end);
        if let Some(range) = range.filter(|range| range.start == source)
            && let Some(display) = range.display.as_ref().or(range.ellipsis.as_ref()) {
            for character in display.chars() {
                source_offsets.push(source);
                projected.push(character);
                column = crate::wrap::advance_column(column, character);
                cell_columns.push(column);
            }
        }
        if range.is_some_and(|range| range.start <= source) { continue; }
        source_offsets.push(source);
        let character = text.char(source);
        projected.push(character);
        column = crate::wrap::advance_column(column, character);
        cell_columns.push(column);
    }
    if include_end && let Some(ellipsis) = ranges.iter().find(|range| range.start == end).and_then(|range| range.display.as_ref().or(range.ellipsis.as_ref())) {
        for character in ellipsis.chars() {
            source_offsets.push(end);
            projected.push(character);
            column = crate::wrap::advance_column(column, character);
            cell_columns.push(column);
        }
    }
    source_offsets.push(end);
    DisplayLine { text: projected, source_offsets, cell_columns }
}

pub fn invisible_at(ranges: &[InvisibleRange], source: usize) -> bool {
    ranges.iter().any(|range| range.start <= source && source < range.end)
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
