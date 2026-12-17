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
    pub fn new(text: &str, width: usize) -> Self {
        let width = width.max(1);
        let characters = text.chars().collect::<Vec<_>>();
        let mut positions = vec![Position { row: 0, column: 0 }; characters.len() + 1];
        let mut rows = Vec::new();
        let mut start = 0;
        let mut row = 0;
        while start < characters.len() {
            let line_end = characters[start..].iter().position(|character| *character == '\n').map_or(characters.len(), |offset| start + offset);
            layout_line(&characters, start, line_end, width, row, &mut positions, &mut rows);
            row = rows.len();
            if line_end < characters.len() {
                positions[line_end] = Position { row: row.saturating_sub(1), column: rows.last().map_or(0, |line| line.width) };
                positions[line_end + 1] = Position { row, column: 0 };
                rows.push(Row { start: line_end + 1, end: line_end + 1, width: 0 });
                row = rows.len();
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

fn advance(column: usize, character: char) -> usize {
    if character == '\t' { (column / 2 + 1) * 2 } else { column + 1 }
}

/// Display-cell width of the scalar source range. Tabs share the two-cell
/// tab-stop rule used by wrapping, cursor placement, and hit testing.
pub fn display_width(text: &str, start: usize, end: usize) -> usize {
    text.chars().skip(start).take(end.saturating_sub(start)).fold(0, advance)
}

/// Lazily drives the one authoritative `WrapLayout` algorithm over bounded
/// windows.  Every call starts at a known row boundary and materializes only
/// enough Unicode scalars to decide the next row; source offsets stay scalar
/// indices while `byte` is used solely for UTF-8 slicing.
pub struct IncrementalRows<'a> {
    text: &'a str,
    width: usize,
    source: usize,
    byte: usize,
    emitted_empty: bool,
    /// True when the next boundary remains inside a token that WrapLayout has
    /// already established as overlong.
    overlong_token: bool,
    /// Small logical lines retain their authoritative rows directly; this also
    /// makes parity checking independent of window boundaries.
    full_rows: Option<Vec<Row>>,
    full_index: usize,
}

impl<'a> IncrementalRows<'a> {
    pub fn new(text: &'a str, width: usize) -> Self {
        let width = width.max(1);
        let full_rows = (text.len() <= 4096).then(|| WrapLayout::new(text, width).rows);
        Self { text, width, source: 0, byte: 0, emitted_empty: false, overlong_token: false, full_rows, full_index: 0 }
    }

    /// `source` must be a row boundary returned by `WrapLayout` or an earlier
    /// `IncrementalRows` row.  Resolving a cache miss is scalar-based only.
    pub fn at_source(text: &'a str, width: usize, source: usize) -> Self {
        let byte = text.char_indices().nth(source).map_or(text.len(), |(byte, _)| byte);
        Self { text, width: width.max(1), source, byte, emitted_empty: false, overlong_token: false, full_rows: None, full_index: 0 }
    }
}

impl Iterator for IncrementalRows<'_> {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        if let Some(rows) = &self.full_rows {
            let row = *rows.get(self.full_index)?;
            self.full_index += 1;
            return Some(row);
        }
        if self.text.is_empty() && !self.emitted_empty {
            self.emitted_empty = true;
            return Some(Row { start: 0, end: 0, width: 0 });
        }
        if self.byte >= self.text.len() { return None; }

        if self.overlong_token {
            let mut end = self.byte;
            let mut chars = 0;
            let mut column = 0;
            let mut trailing_spaces = false;
            while end < self.text.len() {
                let character = self.text[end..].chars().next()?;
                // WrapLayout attaches literal spaces to an overlong word's
                // token, but not the word after them. Keep consuming precisely
                // that run so the bounded path reaches the same boundary.
                // Other whitespace (tabs, CR, and newlines) begins its own
                // token.
                if (character.is_whitespace() && character != ' ') || (trailing_spaces && character != ' ') { break; }
                let next = advance(column, character);
                if next > self.width && chars > 0 { break; }
                column = next;
                chars += 1;
                trailing_spaces |= character == ' ';
                end += character.len_utf8();
                if character == '\t' { break; }
            }
            if chars > 0 {
                self.source += chars;
                self.byte = end;
                self.overlong_token = !trailing_spaces && self.text[self.byte..].chars().next().is_some_and(|character| !character.is_whitespace() || character == ' ');
                return Some(Row { start: self.source - chars, end: self.source, width: column });
            }
            self.overlong_token = false;
        }

        // Three rows plus two scalars provides a complete first row and enough
        // look-ahead for the authoritative layout to recognize an overlong
        // token.  The final row of this bounded layout is intentionally never
        // used: its word break can depend on text outside the window.
        let window_chars = self.width.saturating_mul(3).saturating_add(2).max(4096);
        let window = self.text[self.byte..].chars().take(window_chars).collect::<String>();
        let local = WrapLayout::new(&window, self.width);
        let row = *local.rows().first()?;
        let row_byte = window.char_indices().nth(row.end).map_or(window.len(), |(byte, _)| byte);
        self.source += row.end;
        self.byte += row_byte;
        let previous = self.text[..self.byte].chars().next_back();
        self.overlong_token = row.width >= self.width
            && previous.is_some_and(|character| !character.is_whitespace())
            && self.text[self.byte..].chars().next().is_some_and(|character| !character.is_whitespace());
        Some(Row { start: self.source - row.end, end: self.source, width: row.width })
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

fn layout_line(characters: &[char], start: usize, end: usize, width: usize, first_row: usize, positions: &mut [Position], rows: &mut Vec<Row>) {
    if start == end {
        positions[start] = Position { row: first_row, column: 0 };
        rows.push(Row { start, end, width: 0 });
        return;
    }
    let mut segment_start = start;
    let mut row = first_row;
    // Once an overlong word has been identified, later rows must not scan its
    // entire remaining tail merely to rediscover that it is still overlong.
    let mut overlong_token_end = None;
    while segment_start < end {
        if let Some(token_end) = overlong_token_end.filter(|end| segment_start < *end) {
            let mut segment_end = segment_start;
            let mut display_column = 0;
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
            rows.push(Row { start: segment_start, end: segment_end, width: display_column });
            segment_start = segment_end;
            if segment_start >= token_end { overlong_token_end = None; }
            row += 1;
            continue;
        }
        let mut segment_end = segment_start;
        let mut column = 0;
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
        let mut display_column = 0;
        for source in segment_start..segment_end {
            positions[source] = Position { row, column: display_column };
            display_column = advance(display_column, characters[source]);
        }
        positions[segment_end] = Position { row: row + usize::from(segment_end < end), column: if segment_end < end { 0 } else { display_column } };
        rows.push(Row { start: segment_start, end: segment_end, width: display_column });
        segment_start = segment_end;
        row += 1;
    }
}
