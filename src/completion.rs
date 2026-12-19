//! Pure Ivy-style completion state and matching for milestone 2 (T5).

/// The matching strategy for a completion session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionStyle {
    /// The user's configured Orderless literal, initialism, and dispatcher styles.
    Orderless,
    /// Emacs's `partial-completion` style for file-name completion.
    File,
}

/// The presentation order applied after completion filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplaySort {
    /// Keep the completion source's own order, as Consult does for async sources.
    InputOrder,
    /// Vertico's history-first, then candidate-length, then alphabetical ordering.
    HistoryLengthAlpha(Vec<String>),
}

/// A Unicode-scalar range highlighted by a completion style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchRange {
    pub start: usize,
    pub end: usize,
    pub face: String,
}

/// Front-end-independent state for an Ivy-presented completion session.
#[derive(Debug, Clone)]
pub struct Completion {
    candidates: Vec<String>,
    annotations: Vec<(String, crate::marginalia::Annotation)>,
    input: String,
    /// Input used to match candidates; normally identical to `input`, but Consult
    /// ripgrep keeps its `#async#filter` syntax visible while locally filtering by
    /// only the final filter portion.
    matcher_input: String,
    matches: Vec<String>,
    highlights: Vec<(String, Vec<MatchRange>)>,
    style: CompletionStyle,
    display_sort: DisplaySort,
    selected_index: usize,
    counter_format: String,
}

impl Completion {
    /// Create a completion session with the first matching candidate selected.
    pub fn new(candidates: Vec<String>) -> Self {
        Self::with_style_and_initial_selection(candidates, CompletionStyle::Orderless, 0)
    }

    /// Create a completion session using a caller-selected matching strategy.
    pub fn with_style(candidates: Vec<String>, style: CompletionStyle) -> Self {
        Self::with_style_and_initial_selection(candidates, style, 0)
    }

    /// Create a completion session with an optional caller-selected initial row.
    ///
    /// An out-of-range index is clamped to the final matching candidate.
    pub fn with_initial_selection(candidates: Vec<String>, initial_selection: usize) -> Self {
        Self::with_style_and_initial_selection(candidates, CompletionStyle::Orderless, initial_selection)
    }

    /// Create an Orderless completion session with a caller-selected display sort.
    pub fn with_display_sort(candidates: Vec<String>, display_sort: DisplaySort) -> Self {
        Self::with_style_and_display_sort(candidates, CompletionStyle::Orderless, display_sort)
    }

    /// Create a completion session with independent matching and display ordering.
    /// File prompts use this to combine Emacs's `partial-completion` matcher with
    /// Vertico's history-first display order.
    pub fn with_style_and_display_sort(candidates: Vec<String>, style: CompletionStyle, display_sort: DisplaySort) -> Self {
        let mut completion = Self::with_style_and_initial_selection(candidates, style, 0);
        completion.display_sort = display_sort;
        completion.refilter();
        completion
    }

    fn with_style_and_initial_selection(candidates: Vec<String>, style: CompletionStyle, initial_selection: usize) -> Self {
        let mut completion = Self {
            candidates,
            annotations: Vec::new(),
            input: String::new(),
            matcher_input: String::new(),
            matches: Vec::new(),
            highlights: Vec::new(),
            style,
            display_sort: DisplaySort::InputOrder,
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

    /// Replace the presentation order without changing matching semantics.
    pub fn set_display_sort(&mut self, display_sort: DisplaySort) {
        self.display_sort = display_sort;
        self.refilter();
    }

    /// Set Ivy's count format, such as `"%-4d "` or `"(%d/%d) "`.
    pub fn set_counter_format(&mut self, format: impl Into<String>) {
        self.counter_format = format.into();
    }

    /// Format the counter prefix, caller-owned prompt, and current input.
    pub fn display_prompt(&self, prompt: &str) -> String {
        format!("{}{}{}", self.counter_prefix(), prompt, self.input)
    }

    /// Adds display-only marginalia by raw candidate. Matching and acceptance retain the raw value.
    pub fn set_annotations(&mut self, annotations: Vec<(String, crate::marginalia::Annotation)>) { self.annotations = annotations; }

    /// Returns a display-only annotation for a raw candidate.
    pub fn annotation(&self, candidate: &str) -> Option<&crate::marginalia::Annotation> { self.annotations.iter().find(|(name, _)| name == candidate).map(|(_, annotation)| annotation) }

    /// Return at most `height` raw matching candidates, shifting the window to show
    /// the selection.  Display-only annotations deliberately never enter this value.
    pub fn display_lines(&self, height: usize) -> Vec<String> {
        self.display_candidates(height).into_iter().map(|(candidate, _)| candidate).collect()
    }

    /// Return the visible raw candidates with their display-only annotations.  The
    /// annotation column is resolved here because it depends on the candidate width.
    pub fn display_candidates(&self, height: usize) -> Vec<(String, Option<crate::marginalia::Annotation>)> {
        if height == 0 || self.matches.is_empty() {
            return Vec::new();
        }
        let start = self.selected_index.saturating_add(1).saturating_sub(height);
        self.matches.iter().skip(start).take(height).map(|candidate| {
            let annotation = self.annotation(candidate).cloned().map(|mut annotation| {
                annotation.column = Some(annotation.column.unwrap_or_else(|| candidate.chars().count()));
                annotation
            });
            (candidate.clone(), annotation)
        }).collect()
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    /// Whether this session uses file-name completion semantics.
    pub fn is_file_style(&self) -> bool { self.style == CompletionStyle::File }

    pub fn matches(&self) -> Vec<String> {
        self.matches.clone()
    }

    /// Return every matched candidate and the styled Unicode-scalar segments it contains.
    pub fn match_highlights(&self) -> Vec<(String, Vec<MatchRange>)> {
        self.highlights.clone()
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    /// Selects a visible Ivy match by its absolute match index.
    pub fn select_index(&mut self, index: usize) {
        self.selected_index = self.clamp_index(index);
    }

    fn refilter(&mut self) {
        let mut results = match self.style {
            CompletionStyle::Orderless => orderless_matches(&self.candidates, &self.matcher_input),
            CompletionStyle::File => partial_completion_matches(&self.candidates, &self.matcher_input),
        };
        sort_display_matches(&mut results, &self.display_sort);
        self.matches = results.iter().map(|(candidate, _)| candidate.clone()).collect();
        self.highlights = results;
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

fn sort_display_matches(matches: &mut [(String, Vec<MatchRange>)], display_sort: &DisplaySort) {
    let DisplaySort::HistoryLengthAlpha(history) = display_sort else { return; };
    matches.sort_by(|(left, _), (right, _)| {
        let left_history = history.iter().position(|candidate| candidate == left);
        let right_history = history.iter().position(|candidate| candidate == right);
        match (left_history, right_history) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => left.chars().count().cmp(&right.chars().count()).then_with(|| left.cmp(right)),
        }
    });
}

fn orderless_matches(candidates: &[String], input: &str) -> Vec<(String, Vec<MatchRange>)> {
    let components: Vec<_> = input.split_whitespace().collect();
    let case_insensitive = !input.chars().any(char::is_uppercase);
    candidates.iter().filter_map(|candidate| {
        let mut ranges = Vec::new();
        for (component_index, component) in components.iter().enumerate() {
            let (kind, term) = match component.chars().next() {
                Some('~') => (ComponentStyle::Flex, &component[1..]),
                Some('=') => (ComponentStyle::Literal, &component[1..]),
                Some('!') => (ComponentStyle::Exclude, &component[1..]),
                _ => (ComponentStyle::Default, *component),
            };
            // A bare `!` is orderless-without-literal "": every candidate contains the empty
            // string, so it excludes them all (recorded: "f ! other" matches nothing).
            if term.is_empty() { if kind == ComponentStyle::Exclude { return None; } continue; }
            if kind == ComponentStyle::Exclude {
                if literal_ranges(candidate, term, case_insensitive).is_some() { return None; }
                continue;
            }
            let matched = match kind {
                ComponentStyle::Literal => literal_ranges(candidate, term, case_insensitive),
                ComponentStyle::Flex => flex_ranges(candidate, term, case_insensitive),
                ComponentStyle::Default => literal_ranges(candidate, term, case_insensitive)
                    .or_else(|| initialism_ranges(candidate, term, case_insensitive)),
                ComponentStyle::Exclude => unreachable!(),
            }?;
            ranges.extend(matched.into_iter().map(|(start, end)| MatchRange { start, end, face: format!("orderless-match-face-{}", component_index % 4) }));
        }
        ranges.sort_by_key(|range| range.start);
        Some((candidate.clone(), ranges))
    }).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComponentStyle { Default, Flex, Literal, Exclude }

fn literal_ranges(candidate: &str, term: &str, insensitive: bool) -> Option<Vec<(usize, usize)>> {
    let candidate_chars: Vec<_> = candidate.chars().collect();
    let term_chars: Vec<_> = term.chars().collect();
    candidate_chars.windows(term_chars.len()).position(|window| equal_chars(window, &term_chars, insensitive))
        .map(|start| vec![(start, start + term_chars.len())])
}

fn flex_ranges(candidate: &str, term: &str, insensitive: bool) -> Option<Vec<(usize, usize)>> {
    subsequence_ranges(candidate, term, insensitive)
}

fn initialism_ranges(candidate: &str, term: &str, insensitive: bool) -> Option<Vec<(usize, usize)>> {
    let chars: Vec<_> = candidate.chars().collect();
    let initials: String = chars.iter().enumerate().filter_map(|(index, character)| {
        (index == 0 || !chars[index - 1].is_alphanumeric()).then_some(*character)
    }).collect();
    let initial_positions: Vec<_> = chars.iter().enumerate().filter_map(|(index, _)| {
        (index == 0 || !chars[index - 1].is_alphanumeric()).then_some(index)
    }).collect();
    let indexes = subsequence_ranges(&initials, term, insensitive)?;
    Some(indexes.into_iter().map(|(start, _)| (initial_positions[start], initial_positions[start] + 1)).collect())
}

fn partial_completion_matches(candidates: &[String], input: &str) -> Vec<(String, Vec<MatchRange>)> {
    candidates.iter().filter_map(|candidate| {
        partial_completion_ranges(candidate, input).map(|ranges| (candidate.clone(), ranges))
    }).collect()
}

/// `partial-completion` matches each path component as a prefix, expanding an
/// input component across `-`, `.`, and `_` word boundaries.  It deliberately
/// is not a whole-path subsequence match: `~/c/m-e` means `~/code/omashu-emacs`,
/// not arbitrary characters scattered through a file name.
fn partial_completion_ranges(candidate: &str, input: &str) -> Option<Vec<MatchRange>> {
    let candidate_components: Vec<_> = candidate.split('/').collect();
    let input_components: Vec<_> = input.split('/').collect();
    if input_components.len() > candidate_components.len() { return None; }
    let mut component_start = 0;
    let mut ranges: Vec<MatchRange> = Vec::new();
    for (component_index, (input_component, candidate_component)) in input_components.iter().zip(&candidate_components).enumerate() {
        let chars: Vec<_> = candidate_component.chars().collect();
        let expands_words = input_component.contains(['-', '.', '_']);
        let mut offset = 0;
        for (word_index, word_prefix) in input_component.split(['-', '.', '_']).enumerate() {
            if word_prefix.is_empty() { continue; }
            let word_end = chars[offset..].iter().position(|character| matches!(character, '-' | '.' | '_')).map(|end| offset + end).unwrap_or(chars.len());
            let prefix: Vec<_> = word_prefix.chars().collect();
            if prefix.len() > word_end.saturating_sub(offset) || !equal_chars(&chars[offset..offset + prefix.len()], &prefix, true) { return None; }
            // Emacs displays the matched word stem (two characters when
            // available) rather than only the dispatch letter in `m-e`.
            let highlight_len = if expands_words { prefix.len().max(2) } else { prefix.len() };
            let highlight_end = offset + highlight_len.min(word_end - offset);
            let start = component_start + offset;
            if let Some(previous) = ranges.last_mut()
                && word_index == 0 && previous.face == "completions-common-part" && previous.end + 1 == start
            {
                // Adjacent path components retain their slash in the common
                // part, e.g. `~/c` highlights as one `0..3` range.
                previous.end = component_start + highlight_end;
            } else {
                ranges.push(MatchRange { start, end: component_start + highlight_end, face: "completions-common-part".to_owned() });
            }
            offset = word_end;
            if offset < chars.len() { offset += 1; }
        }
        // The recorded completion positions include the leading `~/` slash in
        // its common run, while later path separators do not advance their
        // component offsets.
        component_start += chars.len() + usize::from(component_index == 0);
    }
    if let Some(last) = ranges.last() {
        let candidate_len = candidate.chars().count();
        if last.end < candidate_len && candidate.chars().nth(last.end).is_some_and(|character| character != '/') {
            ranges.push(MatchRange { start: last.end, end: last.end + 1, face: "completions-first-difference".to_owned() });
        }
    }
    Some(ranges)
}

fn subsequence_ranges(candidate: &str, term: &str, insensitive: bool) -> Option<Vec<(usize, usize)>> {
    let chars: Vec<_> = candidate.chars().collect();
    let mut next = 0;
    let mut ranges = Vec::new();
    for wanted in term.chars() {
        let index = (next..chars.len()).find(|&index| chars_equal(chars[index], wanted, insensitive))?;
        ranges.push((index, index + 1));
        next = index + 1;
    }
    Some(ranges)
}

fn equal_chars(left: &[char], right: &[char], insensitive: bool) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(left, right)| chars_equal(*left, *right, insensitive))
}

fn chars_equal(left: char, right: char, insensitive: bool) -> bool {
    if insensitive { left.to_lowercase().eq(right.to_lowercase()) } else { left == right }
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
