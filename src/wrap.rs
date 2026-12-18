//! Word-wrap layout in Unicode scalar offsets and editor display cells.
//!
//! `Position` is deliberately a source-character boundary, never a UTF-8 byte.
//! The recorder's `position_screen_rows` uses `count-screen-lines`' *end*
//! boundary convention; cursor rows use `WrapLayout::position` directly and are
//! zero-based, so a boundary at the start of a wrapped row belongs to that row.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position { pub row: usize, pub column: usize }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row { pub start: usize, pub end: usize, pub width: usize }

/// Visible word-wrap rows and a source boundary to display-cell map.
/// Tabs advance to the next two-cell tab stop, as configured by M12 S8.
#[derive(Clone, Debug)]
pub struct WrapLayout { positions: Vec<Position>, rows: Vec<Row> }

impl WrapLayout {
    /// Lays out a complete logical line. Its behavior is deliberately unchanged
    /// from the original wrapper; suffix callers use `continuing` below.
    pub fn new(text: &str, width: usize) -> Self { Self::continuing(text, width, false) }

    /// Lays out a suffix beginning at an already-known wrapped row boundary.
    /// `continues_overlong` says that the boundary is in an overlong word (or
    /// its attached literal spaces), so the first row must keep chopping that
    /// established token instead of treating the suffix as a fresh word.
    pub fn continuing(text: &str, width: usize, continues_overlong: bool) -> Self {
        let width = width.max(1);
        let characters = text.chars().collect::<Vec<_>>();
        let mut positions = vec![Position { row: 0, column: 0 }; characters.len() + 1];
        let mut rows = Vec::new();
        let mut start = 0;
        while start < characters.len() {
            let line_end = characters[start..].iter().position(|character| *character == '\n').map_or(characters.len(), |offset| start + offset);
            layout_line(&characters, start, line_end, width, start == 0 && continues_overlong, &mut positions, &mut rows);
            let row = rows.len();
            if line_end < characters.len() {
                positions[line_end] = Position { row: row.saturating_sub(1), column: rows.last().map_or(0, |line| line.width) };
                positions[line_end + 1] = Position { row, column: 0 };
                rows.push(Row { start: line_end + 1, end: line_end + 1, width: 0 });
                start = line_end + 1;
            } else { start = line_end; }
        }
        if characters.is_empty() { rows.push(Row { start: 0, end: 0, width: 0 }); }
        Self { positions, rows }
    }

    pub fn position(&self, source_char: usize) -> Position { self.positions[source_char.min(self.positions.len().saturating_sub(1))] }
    pub fn rows(&self) -> &[Row] { &self.rows }

    /// Source boundary on `row` closest to `column`, preferring the first boundary
    /// at or beyond it. Source offsets remain Unicode scalar indices.
    pub fn source_at(&self, row: usize, column: usize) -> Option<usize> {
        let mut last = None;
        for (source, position) in self.positions.iter().enumerate() {
            if position.row != row { continue; }
            if position.column >= column { return Some(source); }
            last = Some(source);
        }
        last
    }
}

pub(crate) fn advance_column(column: usize, character: char) -> usize {
    if character == '\t' { (column / 2 + 1) * 2 } else { column + 1 }
}

fn advance(column: usize, character: char) -> usize { advance_column(column, character) }

/// Whether a known wrapped-row boundary continues an overlong token.  Literal
/// spaces attach to the preceding word; every other whitespace scalar (tabs,
/// CR, and newlines) is a token boundary of its own.
pub fn continues_overlong(previous: char, at: char) -> bool {
    (!previous.is_whitespace() && (!at.is_whitespace() || at == ' '))
        || (previous == ' ' && at == ' ')
}

/// Display-cell width of the scalar source range. Tabs share the two-cell
/// tab-stop rule used by wrapping, cursor placement, and hit testing.
pub fn display_width(text: &str, start: usize, end: usize) -> usize {
    text.chars().skip(start).take(end.saturating_sub(start)).fold(0, advance)
}

/// Lazily populated wrapped-row checkpoints for one logical buffer line.
///
/// A checkpoint is only produced by `IncrementalRows`, which in turn delegates
/// each bounded window to `WrapLayout`; this cache never owns a second wrapping
/// rule.  The buffer identity and revision make same-size replacements just as
/// invalidating as inserts and deletes.
#[derive(Default)]
pub struct RowIndex {
    key: Option<(u64, u64, usize, usize, usize)>,
    rows: Vec<Row>,
    /// Projected rows and scalar map are populated only for buffers with
    /// invisible ranges; plain buffers keep the original lazy checkpoint path.
    display_rows: Vec<Row>,
    projection: Option<(String, Vec<usize>)>,
    length: usize,
}

impl RowIndex {
    pub fn new() -> Self { Self::default() }

    fn prepare(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize) -> bool {
        let range_key = buffer.invisible_ranges().iter().fold(0usize, |key, range| key.wrapping_add(range.start).wrapping_add(range.end));
        let key = (buffer.id(), buffer.revision(), line, width.max(1), range_key);
        let Some(length) = buffer.line_char_len(line) else { return false; };
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.rows.clear();
            self.display_rows.clear();
            self.projection = None;
            self.length = length;
            if let Some(projected) = buffer.display_line(line) {
                let line_start = buffer.line_start(line).expect("indexed line exists");
                let map = projected.source_offsets.into_iter().map(|source| source - line_start).collect::<Vec<_>>();
                self.display_rows = WrapLayout::new(&projected.text, width).rows().to_vec();
                self.rows = self.display_rows.iter().map(|row| Row {
                    start: map[row.start], end: map[row.end], width: row.width,
                }).collect();
                self.projection = Some((projected.text, map));
            // Small lines get the exact authoritative layout in one pass. This
            // avoids carrying token state between bounded windows; large lines
            // retain the lazy checkpoint path below.
            } else if length <= 8_192
                && let Some((text, _)) = buffer.line_slice(line, 0..length) {
                self.rows = WrapLayout::new(&text, width).rows().to_vec();
            }
        }
        true
    }

    fn extend_to(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, row: usize) {
        if self.projection.is_some() { return; }
        while self.rows.len() <= row {
            let source = self.rows.last().map_or(0, |last| last.end);
            if source >= self.length && !(self.rows.is_empty() && self.length == 0) { break; }
            // The first row of a bounded authoritative layout is exact.  Seed
            // an overlong-token suffix from the two scalars bracketing this
            // known row boundary; tabs and CR deliberately remain boundaries.
            let limit = 4_096.min(self.length.saturating_sub(source));
            let Some((text, _)) = buffer.line_slice(line, source..source.saturating_add(limit).min(self.length)) else { break; };
            let line_start = buffer.line_start(line).expect("indexed line exists");
            let continues_overlong = source > 0
                && buffer.char_at(line_start + source - 1).zip(buffer.char_at(line_start + source))
                    .is_some_and(|(previous, at)| continues_overlong(previous, at));
            let Some(mut next) = WrapLayout::continuing(&text, width, continues_overlong).rows().first().copied() else { break; };
            next.start += source;
            next.end += source;
            if next.end <= source && source < self.length { break; }
            self.rows.push(next);
        }
    }

    /// Returns row `number`, extending checkpoints only through that row.
    pub fn row_start(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, number: usize) -> Option<Row> {
        self.prepare(buffer, line, width);
        self.extend_to(buffer, line, width, number);
        self.rows.get(number).copied()
    }

    /// Returns the row number and row containing a scalar offset. A boundary at
    /// a later row's start belongs to that later row, matching `WrapLayout`.
    pub fn row_containing(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, offset: usize) -> Option<(usize, Row)> {
        if !self.prepare(buffer, line, width) { return None; }
        if let Some((_, map)) = &self.projection {
            let display = map.partition_point(|source| *source < offset.min(self.length)).min(map.len().saturating_sub(1));
            let number = self.display_rows.partition_point(|row| row.start <= display).saturating_sub(1);
            return self.rows.get(number).copied().map(|row| (number, row));
        }
        let offset = offset.min(self.length);
        while self.rows.last().is_none_or(|last| last.end < offset || (last.end == offset && last.end < self.length)) { let next = self.rows.len(); self.extend_to(buffer, line, width, next); if self.rows.len() <= next { break; } }
        let number = self.rows.partition_point(|row| row.start <= offset).saturating_sub(1);
        self.rows.get(number).copied().map(|row| (number, row))
    }

    pub fn next_row(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, number: usize) -> Option<Row> {
        self.row_start(buffer, line, width, number.saturating_add(1))
    }

    pub fn previous_row(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, number: usize) -> Option<Row> {
        number.checked_sub(1).and_then(|previous| self.row_start(buffer, line, width, previous))
    }

    /// Finds a source boundary in one indexed row at a display column.
    pub fn source_at(&mut self, buffer: &crate::buffer::Buffer, line: usize, width: usize, number: usize, column: usize) -> Option<usize> {
        self.prepare(buffer, line, width);
        if let Some((text, map)) = &self.projection {
            let row = *self.display_rows.get(number)?;
            return Some(map[row_source_at(text, row, column)]);
        }
        let row = self.row_start(buffer, line, width, number)?;
        let (text, _) = buffer.line_slice(line, row.start..row.end)?;
        Some(row.start + row_source_at(&text, Row { start: 0, end: row.end - row.start, width: row.width }, column))
    }
}

/// Lazily chains bounded `WrapLayout::continuing` slices.  It deliberately
/// contains no wrapping rules of its own: a slice keeps its final two rows
/// private until the next slice can prove their word boundaries.
pub struct IncrementalRows<'a> {
    text: &'a str,
    width: usize,
    source: usize,
    byte: usize,
    continues_overlong: bool,
    pending: std::collections::VecDeque<Row>,
}

impl<'a> IncrementalRows<'a> {
    pub fn new(text: &'a str, width: usize) -> Self { Self::at_row_source(text, width, 0, false) }

    /// `source` must be a row boundary returned by `WrapLayout` or an earlier
    /// `IncrementalRows` row.
    pub fn at_source(text: &'a str, width: usize, source: usize) -> Self {
        Self::at_row_source(text, width, source, false)
    }

    /// As `at_source`, retaining whether this known row boundary continues an
    /// overlong token from its preceding checkpoint.
    pub fn at_row_source(text: &'a str, width: usize, source: usize, continues_overlong: bool) -> Self {
        let byte = text.char_indices().nth(source).map_or(text.len(), |(byte, _)| byte);
        let mut pending = std::collections::VecDeque::new();
        if text.is_empty() { pending.push_back(Row { start: 0, end: 0, width: 0 }); }
        Self { text, width: width.max(1), source, byte, continues_overlong, pending }
    }

    fn refill(&mut self) {
        if self.byte >= self.text.len() { return; }
        let mut limit = 4_096usize;
        loop {
            let suffix = &self.text[self.byte..];
            let end = suffix.char_indices().nth(limit).map_or(self.text.len(), |(offset, _)| self.byte + offset);
            let local = WrapLayout::continuing(&self.text[self.byte..end], self.width, self.continues_overlong);
            let reaches_end = end == self.text.len();
            if reaches_end || local.rows().len() >= 3 {
                let emitted = if reaches_end { local.rows().len() } else { local.rows().len() - 2 };
                self.pending.extend(local.rows()[..emitted].iter().map(|row| Row { start: self.source + row.start, end: self.source + row.end, width: row.width }));
                if reaches_end {
                    self.source += local.rows().last().map_or(0, |row| row.end);
                    self.byte = self.text.len();
                } else {
                    let next = local.rows()[emitted];
                    self.source += next.start;
                    self.byte += self.text[self.byte..end].char_indices().nth(next.start).map_or(end - self.byte, |(offset, _)| offset);
                    self.continues_overlong = self.byte > 0
                        && self.text[..self.byte].chars().next_back().zip(self.text[self.byte..].chars().next())
                            .is_some_and(|(previous, at)| continues_overlong(previous, at));
                }
                return;
            }
            limit = limit.saturating_mul(2);
        }
    }
}

impl Iterator for IncrementalRows<'_> {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        if self.pending.is_empty() { self.refill(); }
        self.pending.pop_front()
    }
}

/// Finds a scalar source boundary in one already-materialized row at a display
/// column, preferring the first boundary at or beyond the requested column.
pub fn row_source_at(text: &str, row: Row, column: usize) -> usize {
    let mut display = 0;
    for (offset, character) in text.chars().skip(row.start).take(row.end - row.start).enumerate() {
        if display >= column { return row.start + offset; }
        display = advance(display, character);
        if display >= column { return row.start + offset + 1; }
    }
    row.end
}

fn layout_line(characters: &[char], start: usize, end: usize, width: usize, continues_overlong: bool, positions: &mut [Position], rows: &mut Vec<Row>) {
    let first_row = rows.len();
    if start == end {
        positions[start] = Position { row: first_row, column: 0 };
        rows.push(Row { start, end, width: 0 });
        return;
    }
    let mut segment_start = start;
    let mut row = first_row;
    // Once an overlong word has been identified, later rows must not scan its
    // entire remaining tail merely to rediscover that it is still overlong.
    // A suffix at a known row start can seed precisely the same state locally.
    let mut overlong_token_end = if continues_overlong {
        let mut token_end = start;
        while token_end < end && !characters[token_end].is_whitespace() { token_end += 1; }
        while token_end < end && characters[token_end] == ' ' { token_end += 1; }
        Some(token_end)
    } else { None };
    while segment_start < end {
        if let Some(token_end) = overlong_token_end.filter(|end| segment_start < *end) {
            let mut segment_end = segment_start;
            let row_column = 0;
            let mut display_column = row_column;
            while segment_end < token_end {
                let next = advance(display_column, characters[segment_end]);
                if next > width && segment_end > segment_start { break; }
                display_column = next;
                let tab = characters[segment_end] == '\t';
                segment_end += 1;
                if tab { break; }
            }
            for source in segment_start..segment_end {
                positions[source] = Position { row, column: if source == segment_start { 0 } else { positions[source - 1].column + if characters[source - 1] == '\t' { 2 - positions[source - 1].column % 2 } else { 1 } } };
            }
            positions[segment_end] = Position { row: row + usize::from(segment_end < end), column: if segment_end < end { 0 } else { display_column } };
            rows.push(Row { start: segment_start, end: segment_end, width: display_column.saturating_sub(row_column) });
            segment_start = segment_end;
            if segment_start >= token_end { overlong_token_end = None; }
            row += 1;
            continue;
        }
        let mut segment_end = segment_start;
        let row_column = 0;
        let mut column = row_column;
        while segment_end < end {
            // Emacs decides ordinary word boundaries from a word and its
            // following spaces. A tab is its own two-cell token: it does not
            // make the preceding word wrap merely because the following word
            // will not fit.
            let token_start = segment_end;
            if characters[segment_end] == '\t' {
                segment_end += 1;
            } else {
                while segment_end < end && !characters[segment_end].is_whitespace() { segment_end += 1; }
                while segment_end < end && characters[segment_end] == ' ' { segment_end += 1; }
                // Space runs belong to the preceding word, but every other
                // whitespace scalar (notably CR retained by CRLF input) is a
                // one-cell token of its own.  Leaving it unconsumed would
                // emit a zero-length row forever.
                if segment_end == token_start && characters[segment_end].is_whitespace() { segment_end += 1; }
            }
            let mut token_column = column;
            for &character in &characters[token_start..segment_end] { token_column = advance(token_column, character); }
            if token_column > width && token_start > segment_start {
                segment_end = token_start;
                break;
            }
            if token_column > width {
                // An overlong word has no usable word boundary; break it at the
                // Remember its end so following rows are linear in the line size.
                overlong_token_end = Some(segment_end);
                // edge, preserving the remaining source characters for the next row.
                segment_end = token_start;
                while segment_end < end {
                    let next = advance(column, characters[segment_end]);
                    if next > width && segment_end > token_start { break; }
                    column = next;
                    let tab = characters[segment_end] == '\t';
                    segment_end += 1;
                    if tab { break; }
                }
                break;
            }
            column = token_column;
        }
        let mut display_column = row_column;
        for source in segment_start..segment_end {
            positions[source] = Position { row, column: display_column };
            display_column = advance(display_column, characters[source]);
        }
        positions[segment_end] = Position { row: row + usize::from(segment_end < end), column: if segment_end < end { 0 } else { display_column } };
        rows.push(Row { start: segment_start, end: segment_end, width: display_column.saturating_sub(row_column) });
        segment_start = segment_end;
        row += 1;
    }
}
