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
    Markdown,
    Erb,
    Makefile,
}

/// Returns the language selected by a file's base name or extension.
pub fn language_for_path(path: &Path) -> Option<Language> {
    match path.file_name()?.to_string_lossy().as_ref() {
        "Gemfile" | "Rakefile" => Some(Language::Ruby),
        name if name.ends_with(".rb") || name.ends_with(".gemspec") || name.ends_with(".rake") => Some(Language::Ruby),
        name if name.ends_with(".json") => Some(Language::Json),
        name if name.ends_with(".js") || name.ends_with(".jsx") => Some(Language::JavaScript),
        name if name.ends_with(".css") => Some(Language::Css),
        // Test the compound extension before `.html` so ERB owns template files.
        name if name.ends_with(".html.erb") => Some(Language::Erb),
        name if name.ends_with(".html") => Some(Language::Html),
        "Makefile" | "GNUmakefile" => Some(Language::Makefile),
        name if name.ends_with(".mk") => Some(Language::Makefile),
        name if name.ends_with(".nix") => Some(Language::Nix),
        name if name.ends_with(".yml") || name.ends_with(".yaml") => Some(Language::Yaml),
        name if name.ends_with(".rs") => Some(Language::Rust),
        name if name.ends_with(".md") || name.ends_with(".markdown") => Some(Language::Markdown),
        _ => None,
    }
}

/// The Emacs major-mode name corresponding to the file extension selection.
pub fn mode_name_for_path(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_string_lossy();
    Some(match name.as_ref() {
        "Makefile" | "GNUmakefile" => "makefile-gmake-mode",
        name if name.ends_with(".mk") => "makefile-gmake-mode",
        "Dockerfile.dev" => "dockerfile-ts-mode-maybe",
        "Dockerfile" => "dockerfile-ts-mode",
        name if name.ends_with(".dockerfile") => "dockerfile-ts-mode",
        name if name.ends_with(".journal") => "ledger-mode",
        name if name.ends_with(".org") => "org-mode",
        _ => match language_for_path(path)? {
            Language::Ruby => "ruby-mode",
            Language::Json => "js-json-mode",
            Language::JavaScript => "js-ts-mode",
            Language::Css => "css-mode",
            Language::Html => "web-mode", // the user maps .html to web-mode (M13 S13); highlighting stays HTML
            Language::Nix => "nix-ts-mode",
            Language::Yaml => "yaml-ts-mode",
            Language::Rust => "rust-mode",
            Language::Markdown => "markdown-mode",
            Language::Erb => "web-mode",
            Language::Makefile => unreachable!("named paths are handled above"),
        },
    })
}

/// Returns the Tree-sitter language behind an Emacs-compatible major-mode name.
pub fn language_for_mode_name(mode_name: &str) -> Option<Language> {
    Some(match mode_name {
        "ruby-mode" => Language::Ruby,
        "js-json-mode" => Language::Json,
        "js-mode" | "js-ts-mode" => Language::JavaScript,
        "css-mode" => Language::Css,
        "html-mode" => Language::Html,
        "nix-mode" | "nix-ts-mode" => Language::Nix,
        "yaml-mode" | "yaml-ts-mode" => Language::Yaml,
        "makefile-gmake-mode" => Language::Makefile,
        "rust-mode" => Language::Rust,
        "markdown-mode" => Language::Markdown,
        "web-mode" => Language::Erb,
        _ => return None,
    })
}

struct Layer {
    language: Language,
    tagged: bool,
    parser: Parser,
    tree: Tree,
    query: Query,
}

impl Layer {
    fn new(language: Language, text: &Rope, ranges: Option<&[tree_sitter::Range]>, inline_markdown: bool, tagged: bool) -> Self {
        let grammar = if inline_markdown { tree_sitter_md::INLINE_LANGUAGE.into() } else { grammar(language) };
        let query = Query::new(&grammar, &highlight_query(language, inline_markdown)).expect("bundled highlight query is valid");
        let mut parser = Parser::new();
        parser.set_language(&grammar).expect("grammar ABI matches tree-sitter");
        if let Some(ranges) = ranges { parser.set_included_ranges(ranges).expect("included ranges are ordered and non-overlapping"); }
        let tree = parse(&mut parser, text, None);
        Self { language, tagged, parser, tree, query }
    }

    fn edit(&mut self, edit: &InputEdit) { self.tree.edit(edit); }
}

pub(crate) struct Syntax {
    primary: Layer,
    secondary: Vec<Layer>,
    /// Markdown inline grammar, parsed lazily per visible `inline` node at highlight time (M8 S4):
    /// one combined layer over every paragraph made each keystroke O(document).
    inline: Option<InlineMarkdown>,
    dirty: bool,
}

struct InlineMarkdown {
    parser: std::cell::RefCell<Parser>,
    query: Query,
    nodes: Query,
}

impl InlineMarkdown {
    fn new() -> Self {
        let inline_grammar: TsLanguage = tree_sitter_md::INLINE_LANGUAGE.into();
        let mut parser = Parser::new();
        parser.set_language(&inline_grammar).expect("grammar ABI matches tree-sitter");
        let query = Query::new(&inline_grammar, &highlight_query(Language::Markdown, true)).expect("bundled highlight query is valid");
        let nodes = Query::new(&grammar(Language::Markdown), "(inline) @inline").expect("inline node query is valid");
        Self { parser: std::cell::RefCell::new(parser), query, nodes }
    }
}

impl Syntax {
    pub(crate) fn new(language: Language, text: &Rope) -> Self {
        let mut syntax = Self { primary: Layer::new(language, text, None, false, matches!(language, Language::Markdown | Language::Erb)), secondary: Vec::new(), inline: (language == Language::Markdown).then(InlineMarkdown::new), dirty: false };
        syntax.rebuild_secondary(text);
        syntax
    }

    /// Applies Tree-sitter's coordinate transform before the rope is changed.
    pub(crate) fn insert(&mut self, text: &Rope, at: usize, inserted: &str) {
        let start_byte = text.char_to_byte(at);
        let start_position = point_at(text, at);
        self.edit_all(InputEdit { start_byte, old_end_byte: start_byte, new_end_byte: start_byte + inserted.len(), start_position, old_end_position: start_position, new_end_position: point_after_insert(start_position, inserted) });
    }

    /// Applies Tree-sitter's coordinate transform before the rope is changed.
    pub(crate) fn delete(&mut self, text: &Rope, start: usize, end: usize) {
        let start_byte = text.char_to_byte(start);
        let start_position = point_at(text, start);
        self.edit_all(InputEdit { start_byte, old_end_byte: text.char_to_byte(end), new_end_byte: start_byte, start_position, old_end_position: point_at(text, end), new_end_position: start_position });
    }

    fn edit_all(&mut self, edit: InputEdit) {
        self.primary.edit(&edit);
        for layer in &mut self.secondary { layer.edit(&edit); }
        self.dirty = true;
    }

    /// Reparses at an editor-command boundary, using edited old trees in every layer.
    pub(crate) fn reparse(&mut self, text: &Rope) {
        if self.dirty {
            self.primary.tree = parse(&mut self.primary.parser, text, Some(&self.primary.tree));
            self.rebuild_secondary(text);
            self.dirty = false;
        }
    }

    fn rebuild_secondary(&mut self, text: &Rope) {
        let requested = match self.primary.language {
            Language::Erb => vec![(Language::Html, ranges_for(&self.primary.tree, "content")), (Language::Ruby, ranges_for(&self.primary.tree, "code"))],
            _ => Vec::new(),
        };
        let mut old_layers = std::mem::take(&mut self.secondary);
        self.secondary = requested.into_iter().filter_map(|(language, ranges)| {
            // Tree-sitter accepts no empty included-range parse as an empty document, but
            // omitting it avoids work and lets a later edit create the layer normally.
            if ranges.is_empty() { return None; }
            if let Some(index) = old_layers.iter().position(|layer| layer.language == language) {
                let mut layer = old_layers.swap_remove(index);
                layer.parser.set_included_ranges(&ranges).expect("included ranges are ordered and non-overlapping");
                layer.tree = parse(&mut layer.parser, text, Some(&layer.tree));
                Some(layer)
            } else {
                Some(Layer::new(language, text, Some(&ranges), language == Language::Markdown, true))
            }
        }).collect();
    }

    /// Parses the inline grammar over each `inline` node intersecting the visible bytes (paragraphs,
    /// heading text, list item text) and collects its captures: cost follows the screen, not the file.
    fn inline_captures(&self, inline: &InlineMarkdown, text: &Rope, start_byte: usize, end_byte: usize, order: &mut usize, captures: &mut Vec<Capture>) {
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(start_byte..end_byte);
        let mut ranges = Vec::new();
        let mut matches = cursor.matches(&inline.nodes, self.primary.tree.root_node(), |node: tree_sitter::Node| std::iter::once(text.byte_slice(node.byte_range()).to_string()));
        while let Some(matched) = matches.next() {
            for capture in matched.captures { ranges.push(capture.node.range()); }
        }
        let mut parser = inline.parser.borrow_mut();
        for range in ranges {
            if parser.set_included_ranges(&[range]).is_err() { continue; }
            let tree = parse(&mut parser, text, None);
            collect_query_captures(&inline.query, &tree, Language::Markdown, true, text, start_byte, end_byte, order, captures);
        }
    }

    /// Computes the two-column indentation of `line` from its enclosing syntax blocks.
    /// A block that starts on the line being indented does not add a level; closing
    /// delimiters dedent one enclosing block.
    pub(crate) fn indentation_for_line(&self, text: &Rope, line: usize) -> usize {
        let start = text.line_to_char(line.min(text.len_lines().saturating_sub(1)));
        let byte = text.char_to_byte(start);
        let mut node = self.primary.tree.root_node().descendant_for_byte_range(byte, byte)
            .unwrap_or_else(|| self.primary.tree.root_node());
        let mut depth = 0usize;
        loop {
            if node.start_position().row < line && indentation_block(self.primary.language, node.kind()) {
                depth += 1;
            }
            let Some(parent) = node.parent() else { break; };
            node = parent;
        }
        let line = line.min(text.len_lines().saturating_sub(1));
        let line_end = if line + 1 < text.len_lines() { text.line_to_char(line + 1).saturating_sub(1) } else { text.len_chars() };
        let trimmed = text.slice(start..line_end).to_string();
        let closing = match self.primary.language {
            Language::Ruby => trimmed.trim_start().starts_with("end"),
            Language::Html | Language::Erb => trimmed.trim_start().starts_with("</"),
            _ => trimmed.trim_start().starts_with('}') || trimmed.trim_start().starts_with(']'),
        };
        depth.saturating_sub(usize::from(closing)) * 2
    }

    /// Returns indentation-guide levels for just `[start_line, end_line)`, with the
    /// innermost block containing `point` marked on its interior rows.  A guide begins
    /// after its opener and ends before its closer; blank lines retain their ancestors.
    pub(crate) fn indent_bar_levels(&self, text: &Rope, start_line: usize, end_line: usize, point: usize) -> Vec<(usize, Vec<usize>, Option<usize>)> {
        let line_count = text.len_lines();
        let point_line = text.char_to_line(point.min(text.len_chars()));
        let point_byte = text.char_to_byte(point.min(text.len_chars()));
        let mut point_node = self.primary.tree.root_node().descendant_for_byte_range(point_byte, point_byte)
            .unwrap_or_else(|| self.primary.tree.root_node());
        let active = loop {
            if point_node.start_position().row < point_line && point_line < point_node.end_position().row
                && indentation_block(self.primary.language, point_node.kind())
            { break Some((point_node.start_byte(), point_node.end_byte())); }
            let Some(parent) = point_node.parent() else { break None; };
            point_node = parent;
        };
        (start_line.min(line_count)..end_line.min(line_count)).map(|line| {
            let start = text.line_to_char(line);
            let byte = text.char_to_byte(start);
            let mut node = self.primary.tree.root_node().descendant_for_byte_range(byte, byte)
                .unwrap_or_else(|| self.primary.tree.root_node());
            let mut blocks = Vec::new();
            loop {
                let start_row = node.start_position().row;
                let end_row = node.end_position().row;
                if start_row < line && line < end_row && indentation_block(self.primary.language, node.kind()) { blocks.push(node); }
                let Some(parent) = node.parent() else { break; };
                node = parent;
            }
            blocks.reverse();
            let levels = if blocks.is_empty() {
                let end = if line + 1 < line_count { text.line_to_char(line + 1).saturating_sub(1) } else { text.len_chars() };
                let spaces = (start..end).take_while(|index| matches!(text.char(*index), ' ' | '\t')).count();
                (1..=spaces / 2).map(|level| level * 2).collect()
            } else { (1..=blocks.len()).map(|level| level * 2).collect() };
            let current = active.and_then(|(start, end)| blocks.iter().position(|block| block.start_byte() == start && block.end_byte() == end).map(|index| (index + 1) * 2));
            (line, levels, current)
        }).collect()
    }

    /// Returns named Tree-sitter ancestors covering a character range and their
    /// delimiter-free contents.  All conversions stay at the syntax boundary:
    /// Tree-sitter supplies bytes; callers receive Rope character offsets.
    pub(crate) fn expansion_candidates(&self, text: &Rope, start: usize, end: usize) -> Vec<(usize, usize)> {
        let start_byte = text.char_to_byte(start);
        let end_byte = text.char_to_byte(end);
        let Some(mut node) = self.primary.tree.root_node().descendant_for_byte_range(start_byte, end_byte) else { return Vec::new(); };
        let mut candidates = Vec::new();
        loop {
            if node.is_named() && node.start_byte() <= start_byte && node.end_byte() >= end_byte {
                candidates.push((text.byte_to_char(node.start_byte()), text.byte_to_char(node.end_byte())));
                if let Some(content) = delimited_content(text, node) { candidates.push(content); }
                if let Some(clause) = modifier_clause(text, node) { candidates.push(clause); }
            }
            let Some(parent) = node.parent() else { break; };
            node = parent;
        }
        candidates
    }

    /// Finds the named direct child of the program containing point.  Ruby's parser
    /// models each definition/expression as one such child, which is the eval-defun unit.
    pub(crate) fn top_level_range(&self, text: &Rope, point: usize) -> Option<(usize, usize)> {
        let byte = text.char_to_byte(point);
        let root = self.primary.tree.root_node();
        let mut cursor = root.walk();
        let children = root.named_children(&mut cursor).collect::<Vec<_>>();
        let node = children.iter().find(|node| node.start_byte() <= byte && byte <= node.end_byte())
            .or_else(|| children.iter().rev().find(|node| node.end_byte() <= byte))?;
        Some((text.byte_to_char(node.start_byte()), text.byte_to_char(node.end_byte())))
    }

    /// Emacs tree-sitter imenu entries, using the same maintained parse tree as
    /// highlighting and indentation. Positions are Rope character offsets.
    pub(crate) fn imenu_entries(&self, text: &Rope) -> Vec<(String, usize)> {
        #[derive(Debug)]
        struct Entry { group: usize, order: usize, label: String, point: usize }
        fn name(node: tree_sitter::Node, text: &Rope) -> Option<String> {
            node.child_by_field_name("name").or_else(|| {
                let mut cursor = node.walk();
                node.named_children(&mut cursor).next()
            }).map(|node| text.byte_slice(node.byte_range()).to_string())
        }
        fn walk(node: tree_sitter::Node, language: Language, text: &Rope, ruby_class: Option<String>, entries: &mut Vec<Entry>) {
            let mut next_ruby_class = ruby_class.clone();
            let add = |group, label: String, entries: &mut Vec<Entry>| {
                let order = entries.len();
                entries.push(Entry { group, order, label, point: text.byte_to_char(node.start_byte()) });
            };
            match (language, node.kind()) {
                (Language::Ruby, "class") | (Language::Ruby, "module") => {
                    if let Some(label) = name(node, text) { add(0, label, entries); }
                    next_ruby_class = name(node, text);
                }
                (Language::Ruby, "method") | (Language::Ruby, "singleton_method") => {
                    if let Some(method) = name(node, text) {
                        let label = ruby_class.as_deref().map_or(method.clone(), |class| format!("{class}#{method}"));
                        add(0, label, entries);
                    }
                }
                (Language::JavaScript, "class_declaration") => if let Some(value) = name(node, text) { add(0, format!("Class {value}"), entries); },
                (Language::JavaScript, "method_definition") => if let Some(value) = name(node, text) { add(1, format!("Method {value}"), entries); },
                (Language::JavaScript, "function_declaration") => if let Some(value) = name(node, text) { add(2, format!("Function {value}"), entries); },
                (Language::JavaScript, "lexical_declaration" | "using_declaration" | "variable_declaration") => if let Some(value) = name(node, text) { add(3, format!("Variable {value}"), entries); },
                (Language::Rust, "mod_item") => if let Some(value) = name(node, text) { add(0, format!("Module {value}"), entries); },
                (Language::Rust, "enum_item") => if let Some(value) = name(node, text) { add(1, format!("Enum {value}"), entries); },
                (Language::Rust, "impl_item") => if let Some(value) = name(node, text) { add(2, format!("Impl {value}"), entries); },
                (Language::Rust, "type_item") => if let Some(value) = name(node, text) { add(3, format!("Type {value}"), entries); },
                (Language::Rust, "struct_item") => if let Some(value) = name(node, text) { add(4, format!("Struct {value}"), entries); },
                (Language::Rust, "function_item") => if let Some(value) = name(node, text) { add(5, format!("Fn {value}"), entries); },
                _ => {}
            }
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) { walk(child, language, text, next_ruby_class.clone(), entries); }
        }
        let mut entries = Vec::new();
        walk(self.primary.tree.root_node(), self.primary.language, text, None, &mut entries);
        if !matches!(self.primary.language, Language::Ruby) { entries.sort_by_key(|entry| (entry.group, entry.order)); }
        entries.into_iter().map(|entry| (entry.label, entry.point)).collect()
    }

    pub(crate) fn highlights(&self, text: &Rope, start_line: usize, end_line: usize) -> Vec<(usize, usize, usize, String)> {
        if start_line >= end_line || start_line >= text.len_lines() { return Vec::new(); }
        let end_line = end_line.min(text.len_lines());
        let start_byte = text.char_to_byte(text.line_to_char(start_line));
        let end_byte = if end_line == text.len_lines() { text.len_bytes() } else { text.char_to_byte(text.line_to_char(end_line)) };
        let mut captures = Vec::new();
        let mut order = 0;
        for layer in std::iter::once(&self.primary).chain(&self.secondary) {
            collect_captures(layer, text, start_byte, end_byte, &mut order, &mut captures);
        }
        if let Some(inline) = &self.inline { self.inline_captures(inline, text, start_byte, end_byte, &mut order, &mut captures); }
        spans(text, start_line, end_line, captures)
    }
}

/// A trailing modifier (`body if cond`, `unless`, `while`, `until`, `rescue`: tree-sitter `*_modifier`
/// nodes) also offers its clause, from the keyword through the end, so the whole condition can be
/// selected and deleted before the expansion reaches the line (milestone 9 L9).
fn indentation_block(language: Language, kind: &str) -> bool {
    match language {
        Language::Ruby => matches!(kind, "if" | "unless" | "while" | "until" | "for" | "case" | "begin" | "class" | "module" | "method" | "do_block" | "block"),
        Language::JavaScript => matches!(kind, "statement_block" | "object" | "array"),
        Language::Css => kind == "block",
        Language::Json => matches!(kind, "object" | "array"),
        Language::Html | Language::Erb => kind == "element",
        _ => false,
    }
}

fn modifier_clause(text: &Rope, node: tree_sitter::Node) -> Option<(usize, usize)> {
    if !node.kind().ends_with("_modifier") { return None; }
    let mut cursor = node.walk();
    let keyword = node.children(&mut cursor).find(|child| !child.is_named())?;
    Some((text.byte_to_char(keyword.start_byte()), text.byte_to_char(node.end_byte())))
}

/// The first and last children delimit content only for actual paired syntax.
/// Bodies represented as named child nodes are already returned by the ancestor
/// walk, so this deliberately avoids language-specific node-kind tables.
fn delimited_content(text: &Rope, node: tree_sitter::Node) -> Option<(usize, usize)> {
    let first = node.child(0)?;
    let last = node.child(node.child_count().checked_sub(1)?)?;
    let opening = text.byte_slice(first.byte_range()).to_string();
    let closing = text.byte_slice(last.byte_range()).to_string();
    let paired = matches!((opening.as_str(), closing.as_str()),
        ("\"", "\"") | ("'", "'") | ("(", ")") | ("[", "]") | ("{", "}") | ("#{", "}"));
    paired.then(|| (text.byte_to_char(first.end_byte()), text.byte_to_char(last.start_byte())))
}

fn collect_captures(layer: &Layer, text: &Rope, start_byte: usize, end_byte: usize, order: &mut usize, captures: &mut Vec<Capture>) {
    collect_query_captures(&layer.query, &layer.tree, layer.language, layer.tagged, text, start_byte, end_byte, order, captures);
}

#[allow(clippy::too_many_arguments)]
fn collect_query_captures(query: &Query, tree: &Tree, language: Language, tagged: bool, text: &Rope, start_byte: usize, end_byte: usize, order: &mut usize, captures: &mut Vec<Capture>) {
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(start_byte..end_byte);
    let mut matches = cursor.captures(query, tree.root_node(), |node: tree_sitter::Node| std::iter::once(text.byte_slice(node.byte_range()).to_string()));
    while let Some((matched, capture_index)) = matches.next() {
        let capture = matched.captures[*capture_index];
        let node = capture.node;
        let start = node.start_byte().max(start_byte);
        let end = node.end_byte().min(end_byte);
        if start < end {
            let name = query.capture_names()[capture.index as usize];
            if name == "none" { continue; }
            let name = if tagged { tagged_capture(language, name) } else { name.to_owned() };
            captures.push(Capture { start, end, name, pattern: matched.pattern_index, order: *order });
            *order += 1;
        }
    }
}

fn ranges_for(tree: &Tree, kind: &str) -> Vec<tree_sitter::Range> {
    let mut cursor = tree.walk();
    let mut ranges = Vec::new();
    fn visit(node: tree_sitter::Node, kind: &str, ranges: &mut Vec<tree_sitter::Range>, cursor: &mut tree_sitter::TreeCursor) {
        if node.kind() == kind { ranges.push(node.range()); return; }
        if cursor.goto_first_child() {
            loop {
                visit(cursor.node(), kind, ranges, cursor);
                if !cursor.goto_next_sibling() { break; }
            }
            cursor.goto_parent();
        }
    }
    visit(tree.root_node(), kind, &mut ranges, &mut cursor);
    ranges
}

fn tagged_capture(language: Language, capture: &str) -> String {
    match language {
        Language::Markdown => format!("markdown:{capture}"),
        Language::Erb => format!("erb:{capture}"),
        Language::Html => format!("html:{capture}"),
        Language::Ruby => format!("ruby:{capture}"),
        _ => capture.to_owned(),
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
        Language::Markdown => tree_sitter_md::LANGUAGE.into(),
        Language::Erb => tree_sitter_embedded_template::LANGUAGE.into(),
        Language::Makefile => tree_sitter_make::LANGUAGE.into(),
    }
}

fn highlight_query(language: Language, inline_markdown: bool) -> String {
    match language {
        Language::Ruby => tree_sitter_ruby::HIGHLIGHTS_QUERY.to_owned(),
        Language::Json => tree_sitter_json::HIGHLIGHTS_QUERY.to_owned(),
        Language::JavaScript => tree_sitter_javascript::HIGHLIGHT_QUERY.to_owned(),
        Language::Css => tree_sitter_css::HIGHLIGHTS_QUERY.to_owned(),
        Language::Html => tree_sitter_html::HIGHLIGHTS_QUERY.to_owned(),
        Language::Nix => tree_sitter_nix::HIGHLIGHTS_QUERY.to_owned(),
        Language::Yaml => tree_sitter_yaml::HIGHLIGHTS_QUERY.to_owned(),
        Language::Rust => tree_sitter_rust::HIGHLIGHTS_QUERY.to_owned(),
        Language::Markdown if inline_markdown => format!("{}\n{}", tree_sitter_md::HIGHLIGHT_QUERY_INLINE, MARKDOWN_INLINE_EXTRA_QUERY),
        Language::Markdown => format!("{}\n{}", tree_sitter_md::HIGHLIGHT_QUERY_BLOCK, MARKDOWN_BLOCK_EXTRA_QUERY),
        Language::Erb => tree_sitter_embedded_template::HIGHLIGHTS_QUERY.to_owned(),
        Language::Makefile => tree_sitter_make::HIGHLIGHTS_QUERY.to_owned()
    }
}

const MARKDOWN_INLINE_EXTRA_QUERY: &str = r#"
(code_span) @text.literal.inline
; Inline link titles ([text](url "title")) live in the inline tree, so the block query cannot match them.
(link_title) @link.title
"#;

const MARKDOWN_BLOCK_EXTRA_QUERY: &str = r#"
; The upstream query does not identify a title's heading level, so retain it in
; the capture name for the theme without inspecting nodes after query execution.
(atx_heading (atx_h1_marker) @heading.marker.1 (inline) @text.title.1)
(atx_heading (atx_h2_marker) @heading.marker.2 (inline) @text.title.2)
(atx_heading (atx_h3_marker) @heading.marker.3 (inline) @text.title.3)
(atx_heading (atx_h4_marker) @heading.marker.4 (inline) @text.title.4)
(atx_heading (atx_h5_marker) @heading.marker.5 (inline) @text.title.5)
(atx_heading (atx_h6_marker) @heading.marker.6 (inline) @text.title.6)
(setext_heading (paragraph) @text.title.1 (setext_h1_underline) @heading.marker.1)
(setext_heading (paragraph) @text.title.2 (setext_h2_underline) @heading.marker.2)
[(list_marker_plus) (list_marker_minus) (list_marker_star) (list_marker_dot) (list_marker_parenthesis)] @list.marker
(block_quote_marker) @blockquote.marker
[(fenced_code_block) (indented_code_block)] @text.literal.block
(link_title) @link.title
"#;

/// Dockerfile and Ledger have no compatible Tree-sitter grammar crate in this
/// dependency set. Keep their named major modes useful with comment and quoted
/// string highlighting, without pretending this scanner supplies structure.
pub(crate) fn comment_string_highlights(text: &Rope, start_line: usize, end_line: usize, comment_character: char) -> Vec<(usize, usize, usize, String)> {
    let mut spans = Vec::new();
    for line in start_line..end_line.min(text.len_lines()) {
        let source = text.line(line).to_string();
        let source = source.strip_suffix('\n').unwrap_or(&source);
        let characters = source.chars().collect::<Vec<_>>();
        let comment = characters.iter().position(|character| *character == comment_character).unwrap_or(characters.len());
        let mut quoted = None;
        for (index, character) in characters.iter().take(comment).enumerate() {
            if *character == '"' {
                if let Some(start) = quoted.take() { spans.push((line, start, index + 1, "string".into())); }
                else { quoted = Some(index); }
            }
        }
        if let Some(start) = quoted { spans.push((line, start, comment, "string".into())); }
        if comment < characters.len() { spans.push((line, comment, characters.len(), "comment".into())); }
    }
    spans
}
