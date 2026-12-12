//! Pure Ivy-style completion state and matching for milestone 2 (T5).

use regex::{Regex, RegexBuilder};

/// Front-end-independent state for an Ivy completion session.
#[derive(Debug, Clone)]
pub struct Completion {
    candidates: Vec<String>,
    input: String,
    /// Input used to match candidates; normally identical to `input`, but Consult
    /// ripgrep keeps its `#async#filter` syntax visible while locally filtering by
    /// only the final filter portion.
    matcher_input: String,
    matches: Vec<String>,
    selected_index: usize,
    counter_format: String,
}

impl Completion {
    /// Create a completion session with the first matching candidate selected.
    pub fn new(candidates: Vec<String>) -> Self {
        Self::with_initial_selection(candidates, 0)
    }

    /// Create a completion session with an optional caller-selected initial row.
    ///
    /// An out-of-range index is clamped to the final matching candidate.
    pub fn with_initial_selection(candidates: Vec<String>, initial_selection: usize) -> Self {
        let mut completion = Self {
            candidates,
            input: String::new(),
            matcher_input: String::new(),
            matches: Vec::new(),
            selected_index: 0,
            counter_format: "%-4d ".to_owned(),
        };
        completion.refilter();
        completion.selected_index = completion.clamp_index(initial_selection);
        completion
    }

    /// Replace the query and reset selection to Ivy's first candidate.
    pub fn set_input(&mut self, input: impl Into<String>) {
        self.input = input.into();
        self.matcher_input.clone_from(&self.input);
        self.refilter();
        self.selected_index = 0;
    }

    /// Replaces candidates while retaining the visible input and applying `filter`.
    pub fn set_candidates_with_filter(&mut self, candidates: Vec<String>, filter: impl Into<String>) {
        self.candidates = candidates;
        self.matcher_input = filter.into();
        self.refilter();
        self.selected_index = self.clamp_index(0);
    }

    /// Append text to the query.
    pub fn insert(&mut self, text: &str) {
        self.input.push_str(text);
        self.matcher_input.clone_from(&self.input);
        self.refilter();
        self.selected_index = 0;
    }

    /// Delete the final Unicode character from the query.
    pub fn delete(&mut self) {
        self.input.pop();
        self.matcher_input.clone_from(&self.input);
        self.refilter();
        self.selected_index = 0;
    }

    /// Select the next match without wrapping.
    pub fn next(&mut self) {
        self.selected_index = self.clamp_index(self.selected_index.saturating_add(1));
    }

    /// Select the previous match without wrapping.
    pub fn previous(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(1);
    }

    /// Return the selected candidate, or the typed input when nothing matches.
    pub fn accept(&self) -> Option<String> {
        self.matches
            .get(self.selected_index)
            .cloned()
            .or_else(|| Some(self.input.clone()))
    }

    /// Complete the query to the longest common prefix of the current matches.
    pub fn tab(&mut self) {
        let Some(prefix) = longest_common_prefix(&self.matches) else {
            return;
        };
        self.set_input(prefix);
    }

    /// Set Ivy's count format, such as `"%-4d "` or `"(%d/%d) "`.
    pub fn set_counter_format(&mut self, format: impl Into<String>) {
        self.counter_format = format.into();
    }

    /// Format the counter prefix, caller-owned prompt, and current input.
    pub fn display_prompt(&self, prompt: &str) -> String {
        format!("{}{}{}", self.counter_prefix(), prompt, self.input)
    }

    /// Return at most `height` matches, shifting the window to show the selection.
    pub fn display_lines(&self, height: usize) -> Vec<String> {
        if height == 0 || self.matches.is_empty() {
            return Vec::new();
        }
        let start = self
            .selected_index
            .saturating_add(1)
            .saturating_sub(height);
        self.matches
            .iter()
            .skip(start)
            .take(height)
            .cloned()
            .collect()
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn matches(&self) -> Vec<String> {
        self.matches.clone()
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    /// Selects a visible Ivy match by its absolute match index.
    pub fn select_index(&mut self, index: usize) {
        self.selected_index = self.clamp_index(index);
    }

    fn refilter(&mut self) {
        self.matches = ivy_matches(&self.candidates, &self.matcher_input);
    }

    fn clamp_index(&self, index: usize) -> usize {
        index.min(self.matches.len().saturating_sub(1))
    }

    fn counter_prefix(&self) -> String {
        let count = self.matches.len();
        let current = self.selected_index + 1;
        let mut remaining = self.counter_format.as_str();
        let mut result = String::new();
        let mut substitutions = 0;

        while let Some(percent) = remaining.find('%') {
            result.push_str(&remaining[..percent]);
            remaining = &remaining[percent..];
            if let Some(rest) = remaining.strip_prefix("%-4d") {
                result.push_str(&format!("{count:<4}"));
                remaining = rest;
                substitutions += 1;
            } else if let Some(rest) = remaining.strip_prefix("%d") {
                let value = if substitutions == 0 && self.counter_format.matches("%d").count() > 1 {
                    current
                } else {
                    count
                };
                result.push_str(&value.to_string());
                remaining = rest;
                substitutions += 1;
            } else {
                result.push('%');
                remaining = &remaining[1..];
            }
        }
        result.push_str(remaining);
        result
    }
}

/// Filter candidates using Ivy's `ivy--regex-plus` behavior needed by S3.
pub fn ivy_matches(candidates: &[String], input: &str) -> Vec<String> {
    if input.is_empty() {
        return candidates.to_vec();
    }

    let (positive, negative) = split_negation(input);
    let case_insensitive = !input.chars().any(char::is_uppercase);
    let positive = compile_ordered(positive, case_insensitive);
    let negative: Vec<_> = negative
        .split_whitespace()
        .map(|term| compile_emacs_regex(term, case_insensitive))
        .collect();

    candidates
        .iter()
        .filter(|candidate| {
            positive
                .as_ref()
                .is_none_or(|regex| regex.is_match(candidate))
                && negative.iter().all(|regex| match regex {
                    Some(regex) => !regex.is_match(candidate),
                    // Invalid input is Ivy's permissive match-all fallback.
                    None => false,
                })
        })
        .cloned()
        .collect()
}

fn split_negation(input: &str) -> (&str, &str) {
    let mut escaped = false;
    for (index, character) in input.char_indices() {
        if character == '!' && !escaped {
            return (&input[..index], &input[index + character.len_utf8()..]);
        }
        escaped = character == '\\' && !escaped;
        if character != '\\' {
            escaped = false;
        }
    }
    (input, "")
}

fn compile_ordered(input: &str, case_insensitive: bool) -> Option<Regex> {
    let terms: Vec<_> = input.split_whitespace().collect();
    if terms.is_empty() {
        return Regex::new("(?s:.*)").ok();
    }
    let translated: Option<Vec<_>> = terms
        .into_iter()
        .map(translate_emacs_regex)
        .collect();
    let pattern = translated?.join(".*?");
    build_regex(&pattern, case_insensitive)
}

fn compile_emacs_regex(input: &str, case_insensitive: bool) -> Option<Regex> {
    build_regex(&translate_emacs_regex(input)?, case_insensitive)
}

fn translate_emacs_regex(input: &str) -> Option<String> {
    let mut translated = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            let escaped = chars.next()?;
            match escaped {
                '(' | ')' | '|' => translated.push(escaped),
                _ => {
                    translated.push('\\');
                    translated.push(escaped);
                }
            }
        } else {
            translated.push(character);
        }
    }
    Some(translated)
}

fn build_regex(pattern: &str, case_insensitive: bool) -> Option<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .build()
        .ok()
}

fn longest_common_prefix(matches: &[String]) -> Option<String> {
    let first = matches.first()?;
    let mut prefix: Vec<char> = first.chars().collect();
    for candidate in &matches[1..] {
        let candidate: Vec<char> = candidate.chars().collect();
        let common = prefix
            .iter()
            .zip(&candidate)
            .take_while(|(left, right)| left == right)
            .count();
        prefix.truncate(common);
    }
    Some(prefix.into_iter().collect())
}
