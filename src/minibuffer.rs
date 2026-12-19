//! Modal minibuffer input, independent of any particular front end.

use crate::{completion::Completion, keys::{Key, KeyBase, Modifiers}, marginalia::Annotation};

// One value per open prompt, never stored in bulk or moved in loops: boxing Completion would add
// indirection at every construction site for no measurable gain (M14 L12 annotations grew it).
#[allow(clippy::large_enum_variant)]
/// The kind of input requested from the minibuffer.
pub enum MinibufferKind {
    /// An unrestricted one-line string.
    String,
    /// A one-line secret whose contents are never exposed through the rendered view.
    Password,
    /// Ivy-style completion using the supplied completion engine.
    Completion(Completion),
    /// A `y` or `n` question.
    YesOrNo,
    /// A yes-or-no question which accepts the words `yes` and `no` after RET.
    YesOrNoWords,
    /// Dired's `dired-query` confirmation, whose prompt and reply keys differ
    /// from the user's global `y-or-n-p` setting.
    DiredQuery,
}

/// One visible completion row for front ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateLine {
    /// Raw completion value used for matching, selection, and acceptance.
    pub text: String,
    /// Marginalia data rendered beside `text`; never part of the completion value.
    pub annotation: Option<Annotation>,
    pub selected: bool,
}

/// Composes a candidate's display-only marginalia at its recorded character column.
/// The returned string is for front-end presentation only; `CandidateLine::text` is
/// always the raw candidate accepted by the completion engine.
pub fn compose_candidate_line(candidate: &CandidateLine) -> String {
    let Some(annotation) = &candidate.annotation else { return candidate.text.clone(); };
    let column = annotation.column.unwrap_or_else(|| candidate.text.chars().count());
    format!("{}{}{}", candidate.text, " ".repeat(column.saturating_sub(candidate.text.chars().count())), annotation.text)
}

/// A snapshot of the active minibuffer for front-end rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinibufferView {
    pub display_prompt: String,
    /// Column (in chars) of `display_prompt` where the editable input begins.
    pub input_start_column: usize,
    /// Point within the input, in chars from `input_start_column`.
    pub point_column: usize,
    pub candidates: Vec<CandidateLine>,
}

/// Result of processing an input key.
pub enum InputResult {
    /// Input remains active. Completion reports its selection after navigation,
    /// allowing callers to attach non-owning preview hooks.
    Continue { selection_changed: Option<String>, input_changed: bool },
    Finish(Option<String>),
    Message(String),
}

/// An active minibuffer request.
pub struct Minibuffer {
    prompt: String,
    input: String,
    point: usize,
    kind: MinibufferKind,
}

impl Minibuffer {
    pub fn new(prompt: impl Into<String>, kind: MinibufferKind) -> Self {
        Self { prompt: prompt.into(), input: String::new(), point: 0, kind }
    }

    pub fn view(&self) -> MinibufferView {
        match &self.kind {
            MinibufferKind::Completion(completion) => {
                let lines = completion.display_candidates(10);
                let start = completion.selected_index().saturating_add(1).saturating_sub(10);
                let display_prompt = completion.display_prompt(&self.prompt);
                let input_start_column =
                    display_prompt.chars().count() - completion.input().chars().count();
                MinibufferView {
                    display_prompt,
                    input_start_column,
                    point_column: self.point,
                    candidates: lines.into_iter().enumerate().map(|(index, (text, annotation))| CandidateLine {
                        text,
                        annotation,
                        selected: start + index == completion.selected_index(),
                    }).collect(),
                }
            }
            MinibufferKind::YesOrNo => MinibufferView {
                display_prompt: format!("{} (y or n) ", self.prompt),
                input_start_column: self.prompt.chars().count() + " (y or n) ".len(),
                point_column: 0,
                candidates: Vec::new(),
            },
            MinibufferKind::YesOrNoWords => MinibufferView {
                display_prompt: format!("{}{}", self.prompt, self.input),
                input_start_column: self.prompt.chars().count(),
                point_column: self.point,
                candidates: Vec::new(),
            },
            MinibufferKind::DiredQuery => MinibufferView {
                display_prompt: format!("{} [Type yn!q or C-h] ", self.prompt),
                input_start_column: self.prompt.chars().count() + " [Type yn!q or C-h] ".len(),
                point_column: 0,
                candidates: Vec::new(),
            },
            MinibufferKind::String => MinibufferView {
                display_prompt: format!("{}{}", self.prompt, self.input),
                input_start_column: self.prompt.chars().count(),
                point_column: self.point,
                candidates: Vec::new(),
            },
            MinibufferKind::Password => MinibufferView {
                display_prompt: format!("{}{}", self.prompt, "*".repeat(self.input.chars().count())),
                input_start_column: self.prompt.chars().count(),
                point_column: self.point,
                candidates: Vec::new(),
            },
        }
    }

    pub fn is_empty(&self) -> bool { self.input.is_empty() }

    /// Whether this prompt matches candidates as file names.
    pub fn is_file_completion(&self) -> bool {
        self.completion().is_some_and(Completion::is_file_style)
    }

    /// Replaces the editable input and synchronizes completion state.
    pub fn set_input(&mut self, input: String) {
        self.point = input.chars().count();
        self.input = input;
        self.sync_completion();
    }

    /// Returns the selected completion value for a selection-change preview.
    pub fn selected_completion(&self) -> Option<String> {
        self.completion().and_then(|completion| completion.matches().get(completion.selected_index()).cloned())
    }

    /// Returns the selected completion index, preserving duplicate candidates.
    pub fn selected_index(&self) -> Option<usize> { self.completion().map(|completion| completion.selected_index()) }

    /// Selects an absolute completion row, as mapped from a rendered candidate line.
    pub fn select_completion_index(&mut self, index: usize) -> bool {
        let Some(completion) = self.completion_mut() else { return false; };
        completion.select_index(index);
        true
    }

    pub fn handle_key(&mut self, key: Key) -> InputResult {
        let selection_before = self.selected_completion();
        let input_before = self.input.clone();
        if is_ctrl(&key, 'g') {
            return InputResult::Finish(None);
        }
        if matches!(self.kind, MinibufferKind::YesOrNo | MinibufferKind::DiredQuery) {
            return match key {
                Key { modifiers, base: KeyBase::Char('y') } if modifiers == Modifiers::default() => InputResult::Finish(Some("y".into())),
                Key { modifiers, base: KeyBase::Char('!') } if modifiers == Modifiers::default() && matches!(self.kind, MinibufferKind::DiredQuery) => InputResult::Finish(Some("y".into())),
                Key { modifiers, base: KeyBase::Char('n') } if modifiers == Modifiers::default() => InputResult::Finish(Some("n".into())),
                Key { modifiers, base: KeyBase::Char('q') } if modifiers == Modifiers::default() && matches!(self.kind, MinibufferKind::DiredQuery) => InputResult::Finish(None),
                _ => InputResult::Message("Please answer y or n".into()),
            };
        }
        if matches!(self.kind, MinibufferKind::YesOrNoWords)
            && key == Key::named(KeyBase::Char('n'))
            && self.input.is_empty()
        {
            return InputResult::Finish(Some("no".into()));
        }
        if matches!(self.kind, MinibufferKind::YesOrNoWords) && key == Key::named(KeyBase::Return) {
            return match self.input.as_str() {
                "yes" | "no" => InputResult::Finish(Some(self.input.clone())),
                _ => InputResult::Message("Please answer yes or no".into()),
            };
        }
        match key {
            Key { modifiers, base: KeyBase::Char(character) } if modifiers == Modifiers::default() && !character.is_control() => {
                self.input.insert(char_byte_index(&self.input, self.point), character);
                self.point += 1;
                self.sync_completion();
            }
            Key { modifiers, base: KeyBase::Backspace } if modifiers == Modifiers::default() => {
                self.delete_file_component_or_character();
            }
            Key { modifiers, base: KeyBase::Backspace } if modifiers == Modifiers { meta: true, ..Modifiers::default() } => {
                self.delete_file_word();
            }
            Key { modifiers, base: KeyBase::Return } if modifiers == Modifiers::default() => {
                let answer = match &self.kind {
                    MinibufferKind::Completion(completion) => completion.accept(),
                    _ => Some(self.input.clone()),
                };
                return InputResult::Finish(answer);
            }
            key if is_ctrl(&key, 'a') => self.point = 0,
            key if is_ctrl(&key, 'e') => self.point = self.input.chars().count(),
            key if is_ctrl(&key, 'b') || is_plain(&key, KeyBase::Left) => self.point = self.point.saturating_sub(1),
            key if is_ctrl(&key, 'f') || is_plain(&key, KeyBase::Right) => self.point = (self.point + 1).min(self.input.chars().count()),
            key if matches!(self.kind, MinibufferKind::Completion(_)) && (is_ctrl(&key, 'n') || is_plain(&key, KeyBase::Down)) => self.completion_mut().expect("completion checked").next(),
            key if matches!(self.kind, MinibufferKind::Completion(_)) && (is_ctrl(&key, 'p') || is_plain(&key, KeyBase::Up)) => self.completion_mut().expect("completion checked").previous(),
            key if matches!(self.kind, MinibufferKind::Completion(_)) && is_plain(&key, KeyBase::Tab) => {
                let input = {
                    let completion = self.completion_mut().expect("completion checked");
                    completion.tab();
                    completion.input().to_owned()
                };
                self.point = input.chars().count();
                self.input = input;
            }
            _ => {}
        }
        let selection_after = self.selected_completion();
        InputResult::Continue {
            selection_changed: (selection_before != selection_after).then_some(selection_after).flatten(),
            input_changed: input_before != self.input,
        }
    }

    /// Implements Vertico directory's DEL binding for file completion, while
    /// leaving ordinary minibuffer input as a one-character backspace.
    fn delete_file_component_or_character(&mut self) {
        if self.point == 0 { return; }
        let before_point = &self.input[..char_byte_index(&self.input, self.point)];
        let file_component = self.completion().is_some_and(|completion| completion.is_file_style())
            && before_point.ends_with('/');
        let start_char = if file_component {
            before_point[..before_point.len() - 1].rfind('/').map_or(0, |index| before_point[..index].chars().count() + 1)
        } else {
            self.point - 1
        };
        let end = char_byte_index(&self.input, self.point);
        let start = char_byte_index(&self.input, start_char);
        self.input.replace_range(start..end, "");
        self.point = start_char;
        self.sync_completion();
    }

    /// Implements Vertico directory's M-DEL binding for file completion.
    fn delete_file_word(&mut self) {
        if self.point == 0 { return; }
        if !self.completion().is_some_and(|completion| completion.is_file_style()) {
            self.delete_file_component_or_character();
            return;
        }
        let before_point = &self.input[..char_byte_index(&self.input, self.point)];
        let start_char = if let Some(stripped) = before_point.strip_suffix('/') {
            stripped.rfind('/').map_or(0, |index| before_point[..index].chars().count() + 1)
        } else {
            before_point.rfind('/').map_or(0, |index| before_point[..index].chars().count() + 1)
        };
        let end = char_byte_index(&self.input, self.point);
        let start = char_byte_index(&self.input, start_char);
        self.input.replace_range(start..end, "");
        self.point = start_char;
        self.sync_completion();
    }

    fn sync_completion(&mut self) {
        let input = self.input.clone();
        if let Some(completion) = self.completion_mut() {
            completion.set_input(input);
        }
    }

    /// The completion state, when this minibuffer completes.
    /// Replaces asynchronous candidates and applies a separate local completion filter.
    pub fn set_completion_candidates(&mut self, candidates: Vec<String>, filter: &str) {
        if let Some(completion) = self.completion_mut() {
            completion.set_candidates_with_filter(candidates, filter);
        }
    }

    pub fn input(&self) -> &str { &self.input }

    pub fn completion(&self) -> Option<&Completion> {
        match &self.kind { MinibufferKind::Completion(completion) => Some(completion), _ => None }
    }

    /// Returns display-only marginalia spans for a raw completion candidate.
    pub fn candidate_face_spans(&self, candidate: &str) -> Vec<crate::marginalia::FaceSpan> {
        self.completion().and_then(|completion| completion.annotation(candidate)).map(|annotation| annotation.spans.clone()).unwrap_or_default()
    }

    /// Returns the annotation's starting column in its rendered completion row.
    pub fn candidate_annotation_column(&self, candidate: &str) -> Option<usize> {
        self.completion().and_then(|completion| completion.annotation(candidate).map(|annotation| annotation.column.unwrap_or_else(|| candidate.chars().count())))
    }

    fn completion_mut(&mut self) -> Option<&mut Completion> {
        match &mut self.kind { MinibufferKind::Completion(completion) => Some(completion), _ => None }
    }
}

fn char_byte_index(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset)
}
fn is_ctrl(key: &Key, character: char) -> bool { key.modifiers == Modifiers { ctrl: true, ..Modifiers::default() } && key.base == KeyBase::Char(character) }
fn is_plain(key: &Key, base: KeyBase) -> bool { key.modifiers == Modifiers::default() && key.base == base }
