//! Incremental Tree-sitter parsing and standard grammar highlight queries.

use std::path::Path;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{InputEdit, Language as TsLanguage, Parser, Point, Query, QueryCursor, Tree};

/// Languages selected from file names in S1.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    Ruby,
    Json,
    JavaScript,
    Css,
    Html,
    Nix,
    Yaml,
    Rust,
}

/// Returns the language selected by a file's base name or extension.
pub fn language_for_path(path: &Path) -> Option<Language> {
    match path.file_name()?.to_string_lossy().as_ref() {
        "Gemfile" | "Rakefile" => Some(Language::Ruby),
        name if name.ends_with(".rb") || name.ends_with(".gemspec") || name.ends_with(".rake") => Some(Language::Ruby),
        name if name.ends_with(".json") => Some(Language::Json),
        name if name.ends_with(".js") || name.ends_with(".jsx") => Some(Language::JavaScript),
        name if name.ends_with(".css") => Some(Language::Css),
        name if name.ends_with(".html") => Some(Language::Html),
        name if name.ends_with(".nix") => Some(Language::Nix),
        name if name.ends_with(".yml") || name.ends_with(".yaml") => Some(Language::Yaml),
        name if name.ends_with(".rs") => Some(Language::Rust),
        _ => None,
    }
}

pub(crate) struct Syntax {
    parser: Parser,
    tree: Tree,
    query: Query,
    dirty: bool,
}

impl Syntax {
    pub(crate) fn new(language: Language, text: &Rope) -> Self {
        let query = Query::new(&grammar(language), highlight_query(language)).expect("bundled highlight query is valid");
        let language = grammar(language);
        let mut parser = Parser::new();
        parser.set_language(&language).expect("grammar ABI matches tree-sitter");
        let tree = parse(&mut parser, text, None);
        Self { parser, tree, query, dirty: false }
    }

    /// Applies Tree-sitter's coordinate transform before the rope is changed.
    pub(crate) fn insert(&mut self, text: &Rope, at: usize, inserted: &str) {
        let start_byte = text.char_to_byte(at);
        let start_position = point_at(text, at);
        let new_end_byte = start_byte + inserted.len();
        let new_end_position = point_after_insert(start_position, inserted);
        self.tree.edit(&InputEdit {
            start_byte,
            old_end_byte: start_byte,
            new_end_byte,
            start_position,
            old_end_position: start_position,
            new_end_position,
        });
        self.dirty = true;
    }

    /// Applies Tree-sitter's coordinate transform before the rope is changed.
    pub(crate) fn delete(&mut self, text: &Rope, start: usize, end: usize) {
        let start_byte = text.char_to_byte(start);
        let old_end_byte = text.char_to_byte(end);
        let start_position = point_at(text, start);
        self.tree.edit(&InputEdit {
            start_byte,
            old_end_byte,
            new_end_byte: start_byte,
            start_position,
            old_end_position: point_at(text, end),
            new_end_position: start_position,
        });
        self.dirty = true;
    }

    /// Reparses at an editor-command boundary, using the edited old tree.
    pub(crate) fn reparse(&mut self, text: &Rope) {
        if self.dirty {
            self.tree = parse(&mut self.parser, text, Some(&self.tree));
            self.dirty = false;
        }
    }

    pub(crate) fn highlights(&self, text: &Rope, start_line: usize, end_line: usize) -> Vec<(usize, usize, usize, String)> {
        if start_line >= end_line || start_line >= text.len_lines() { return Vec::new(); }
        let end_line = end_line.min(text.len_lines());
        let start_byte = text.char_to_byte(text.line_to_char(start_line));
        let end_byte = if end_line == text.len_lines() { text.len_bytes() } else { text.char_to_byte(text.line_to_char(end_line)) };
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(start_byte..end_byte);
        let mut captures = Vec::new();
        let mut matches = cursor.captures(&self.query, self.tree.root_node(), |node: tree_sitter::Node| {
            std::iter::once(text.byte_slice(node.byte_range()).to_string())
        });
        let mut order = 0;
        while let Some((matched, capture_index)) = matches.next() {
            let capture = matched.captures[*capture_index];
            let node = capture.node;
            let capture_start = node.start_byte().max(start_byte);
            let capture_end = node.end_byte().min(end_byte);
            if capture_start < capture_end {
                captures.push(Capture {
                    start: capture_start,
                    end: capture_end,
                    name: self.query.capture_names()[capture.index as usize].to_owned(),
                    pattern: matched.pattern_index,
                    order,
                });
                order += 1;
            }
        }
        spans(text, start_line, end_line, captures)
    }
}

struct Capture {
    start: usize,
    end: usize,
    name: String,
    pattern: usize,
    order: usize,
}

fn spans(text: &Rope, start_line: usize, end_line: usize, captures: Vec<Capture>) -> Vec<(usize, usize, usize, String)> {
    let mut result = Vec::new();
    for line in start_line..end_line {
        let line_start = text.char_to_byte(text.line_to_char(line));
        let line_end = if line + 1 == text.len_lines() { text.len_bytes() } else { text.char_to_byte(text.line_to_char(line + 1)) };
        let mut boundaries = vec![line_start, line_end];
        for capture in &captures {
            if capture.start < line_end && capture.end > line_start {
                boundaries.push(capture.start.max(line_start));
                boundaries.push(capture.end.min(line_end));
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        for window in boundaries.windows(2) {
            let (start, end) = (window[0], window[1]);
            let winner = captures.iter().filter(|capture| capture.start <= start && capture.end >= end).min_by_key(|capture| {
                // An innermost capture wins; ties use the later query pattern/capture.
                (capture.end - capture.start, usize::MAX - capture.pattern, usize::MAX - capture.order)
            });
            let Some(capture) = winner else { continue; };
            let start_col = text.byte_to_char(start) - text.line_to_char(line);
            let end_col = text.byte_to_char(end) - text.line_to_char(line);
            if let Some((previous_line, _, previous_end, previous_name)) = result.last_mut()
                && *previous_line == line && *previous_end == start_col && *previous_name == capture.name
            {
                *previous_end = end_col;
            } else {
                result.push((line, start_col, end_col, capture.name.clone()));
            }
        }
    }
    result
}

fn parse(parser: &mut Parser, text: &Rope, old_tree: Option<&Tree>) -> Tree {
    parser.parse_with_options(&mut |byte, _| chunk_at(text, byte), old_tree, None)
        .expect("tree-sitter parser returned no tree")
}

fn chunk_at(text: &Rope, byte: usize) -> &[u8] {
    if byte >= text.len_bytes() { return &[]; }
    let (chunk, chunk_start, _, _) = text.chunk_at_byte(byte);
    &chunk.as_bytes()[byte - chunk_start..]
}

fn point_at(text: &Rope, char_index: usize) -> Point {
    let row = text.char_to_line(char_index);
    let line_start = text.line_to_char(row);
    Point { row, column: text.char_to_byte(char_index) - text.char_to_byte(line_start) }
}

fn point_after_insert(start: Point, inserted: &str) -> Point {
    let newline_count = inserted.bytes().filter(|byte| *byte == b'\n').count();
    if newline_count == 0 {
        Point { row: start.row, column: start.column + inserted.len() }
    } else {
        Point { row: start.row + newline_count, column: inserted.rsplit('\n').next().expect("split always returns one part").len() }
    }
}

fn grammar(language: Language) -> TsLanguage {
    match language {
        Language::Ruby => tree_sitter_ruby::LANGUAGE.into(),
        Language::Json => tree_sitter_json::LANGUAGE.into(),
        Language::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        Language::Css => tree_sitter_css::LANGUAGE.into(),
        Language::Html => tree_sitter_html::LANGUAGE.into(),
        Language::Nix => tree_sitter_nix::LANGUAGE.into(),
        Language::Yaml => tree_sitter_yaml::LANGUAGE.into(),
        Language::Rust => tree_sitter_rust::LANGUAGE.into(),
    }
}

fn highlight_query(language: Language) -> &'static str {
    match language {
        Language::Ruby => tree_sitter_ruby::HIGHLIGHTS_QUERY,
        Language::Json => tree_sitter_json::HIGHLIGHTS_QUERY,
        Language::JavaScript => tree_sitter_javascript::HIGHLIGHT_QUERY,
        Language::Css => tree_sitter_css::HIGHLIGHTS_QUERY,
        Language::Html => tree_sitter_html::HIGHLIGHTS_QUERY,
        Language::Nix => tree_sitter_nix::HIGHLIGHTS_QUERY,
        Language::Yaml => tree_sitter_yaml::HIGHLIGHTS_QUERY,
        Language::Rust => tree_sitter_rust::HIGHLIGHTS_QUERY,
    }
}
