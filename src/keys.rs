//! Front-end-independent key events, keymaps and command dispatch (T4).

use std::{fmt, str::FromStr};

use crate::{buffer::Buffer, mouse::MouseKey};

/// Modifier state for a key event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub super_key: bool,
    pub hyper: bool,
}

/// The non-modifier portion of a key event.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyBase {
    Char(char),
    /// Terminal RET event and the ordinary editor newline key.
    Return,
    /// GUI `<return>` event, distinct inside mc-mode-map.
    GuiReturn,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    /// Mouse event names participate in keymap notation, while their positions travel separately.
    Mouse(MouseKey),
}

/// A front-end-independent key event.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub modifiers: Modifiers,
    pub base: KeyBase,
}

impl Key {
    pub fn new(modifiers: Modifiers, base: KeyBase) -> Self {
        Self { modifiers, base }
    }

    pub fn named(base: KeyBase) -> Self {
        Self::new(Modifiers::default(), base)
    }

    fn is_keyboard_quit(&self) -> bool {
        self.modifiers == Modifiers { ctrl: true, ..Modifiers::default() }
            && self.base == KeyBase::Char('g')
    }

    fn is_self_insert(&self) -> Option<char> {
        if !self.modifiers.ctrl
            && !self.modifiers.meta
            && !self.modifiers.super_key
            && !self.modifiers.hyper
            && let KeyBase::Char(character) = self.base
            && !character.is_control()
        {
            return Some(character);
        }
        None
    }
}

impl FromStr for Key {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value == "<backtab>" { return Ok(Self::new(Modifiers { shift: true, ..Modifiers::default() }, KeyBase::Tab)); }
        if value.is_empty() || value.contains(char::is_whitespace) {
            return Err(format!("invalid key notation {value:?}"));
        }

        let mut rest = value;
        let mut modifiers = Modifiers::default();
        while let Some((prefix, after)) = rest.split_once('-') {
            let slot = match prefix {
                "C" => &mut modifiers.ctrl,
                "M" => &mut modifiers.meta,
                "S" => &mut modifiers.shift,
                "s" => &mut modifiers.super_key,
                "H" => &mut modifiers.hyper,
                _ => break,
            };
            if *slot {
                return Err(format!("duplicate modifier in key notation {value:?}"));
            }
            *slot = true;
            rest = after;
        }
        if rest.is_empty() {
            return Err(format!("missing base key in notation {value:?}"));
        }
        Ok(Self::new(modifiers, parse_base(rest)?))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (present, label) in [
            (self.modifiers.ctrl, "C-"),
            (self.modifiers.meta, "M-"),
            (self.modifiers.hyper, "H-"),
            (self.modifiers.shift, "S-"),
            (self.modifiers.super_key, "s-"),
        ] {
            if present {
                formatter.write_str(label)?;
            }
        }
        formatter.write_str(&display_base(&self.base, self.modifiers != Modifiers::default()))
    }
}

/// A sequence of one or more keys.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeySequence(Vec<Key>);

impl KeySequence {
    pub fn new(keys: Vec<Key>) -> Result<Self, String> {
        if keys.is_empty() {
            Err("a key sequence cannot be empty".into())
        } else {
            Ok(Self(keys))
        }
    }

    pub fn keys(&self) -> &[Key] {
        &self.0
    }
}

impl From<Key> for KeySequence {
    fn from(key: Key) -> Self {
        Self(vec![key])
    }
}

impl FromStr for KeySequence {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty() || value.split(' ').any(str::is_empty) {
            return Err(format!("invalid key sequence {value:?}"));
        }
        Self::new(value.split(' ').map(str::parse).collect::<Result<_, _>>()?)
    }
}

impl fmt::Display for KeySequence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, key) in self.0.iter().enumerate() {
            if index > 0 {
                formatter.write_str(" ")?;
            }
            key.fmt(formatter)?;
        }
        Ok(())
    }
}

/// The result of looking up a key sequence in a keymap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Command(String),
    Prefix,
    Unbound,
}

/// A keymap that maps sequences to command names.
#[derive(Debug, Clone, Default)]
pub struct Keymap {
    bindings: Vec<(KeySequence, String)>,
    remappings: Vec<(String, String)>,
}

impl Keymap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a sequence, replacing any command above or below that sequence.
    pub fn bind(&mut self, sequence: KeySequence, command: impl Into<String>) {
        self.bindings.retain(|(existing, existing_command)| {
            if existing == &sequence { return false; }
            // universal-argument is both a command and the root of user prefix bindings.
            if existing_command == "universal-argument" && starts_with(sequence.keys(), existing.keys()) { return true; }
            !starts_with(existing.keys(), sequence.keys()) && !starts_with(sequence.keys(), existing.keys())
        });
        self.bindings.push((sequence, command.into()));
    }

    fn has_continuation(&self, sequence: &KeySequence) -> bool {
        self.bindings.iter().any(|(binding, _)| binding.keys().starts_with(sequence.keys()) && binding.keys().len() > sequence.keys().len())
    }

    /// Remaps a command inherited from a less-specific map.  This models
    /// Emacs's `[remap COMMAND]` entries without copying every global key into
    /// a major-mode map.
    pub fn remap(&mut self, command: impl Into<String>, replacement: impl Into<String>) {
        let command = command.into();
        self.remappings.retain(|(existing, _)| existing != &command);
        self.remappings.push((command, replacement.into()));
    }

    fn remap_command(&self, command: &str) -> Option<String> {
        self.remappings.iter().find(|(existing, _)| existing == command).map(|(_, replacement)| replacement.clone())
    }

    pub fn lookup(&self, sequence: &KeySequence) -> Lookup {
        if let Some((_, command)) = self.bindings.iter().find(|(binding, _)| binding == sequence) {
            return Lookup::Command(command.clone());
        }
        if self.bindings.iter().any(|(binding, _)| starts_with(binding.keys(), sequence.keys())) {
            Lookup::Prefix
        } else {
            Lookup::Unbound
        }
    }

    /// Immediate continuations of a pending prefix, retaining their command names.
    /// All explicit bindings, used by `embark-bindings` to present the active maps.
    pub fn bindings(&self) -> Vec<(KeySequence, String)> { self.bindings.clone() }

    pub fn continuations(&self, prefix: &KeySequence) -> Vec<(Key, String)> {
        let mut continuations = Vec::new();
        for (binding, command) in self.bindings.iter().filter(|(binding, _)| binding.keys().starts_with(prefix.keys()) && binding.keys().len() > prefix.keys().len()) {
            let key = binding.keys()[prefix.keys().len()].clone();
            if let Some((_, description)) = continuations.iter_mut().find(|(existing, _)| *existing == key) {
                if binding.keys().len() == prefix.keys().len() + 1 { *description = command.clone(); }
            } else {
                let description = if binding.keys().len() == prefix.keys().len() + 1 { command.clone() } else { "+prefix".into() };
                continuations.push((key, description));
            }
        }
        continuations
    }
}

/// Result of feeding one key to a [`Dispatcher`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchOutcome {
    Run(String),
    Pending(String),
    SelfInsert(char),
    Undefined(String),
}

/// Stateful key sequence dispatcher.
pub struct Dispatcher {
    keymap: Keymap,
    pending: Vec<Key>,
    dispatched_prefix: bool,
}

impl Dispatcher {
    pub fn new(keymap: Keymap) -> Self {
        Self { keymap, pending: Vec::new(), dispatched_prefix: false }
    }

    pub fn feed(&mut self, key: Key) -> DispatchOutcome {
        let keymap = self.keymap.clone();
        self.feed_keymaps(&[&keymap], key)
    }

    /// The pending prefix, if dispatch is currently awaiting one more key.
    pub fn pending_sequence(&self) -> Option<KeySequence> { (!self.pending.is_empty()).then(|| KeySequence(self.pending.clone())) }

    /// Feeds a key using keymaps ordered from most to least specific. An exact binding
    /// in an earlier map wins, while prefixes from every map remain available. GUI
    /// `<return>` first has its own lookup; an unbound lookup falls back to RET,
    /// matching Emacs's local-function-key-map translation.
    pub fn feed_keymaps(&mut self, keymaps: &[&Keymap], key: Key) -> DispatchOutcome {
        if key.is_keyboard_quit() {
            self.pending.clear();
            self.dispatched_prefix = false;
            return DispatchOutcome::Run("keyboard-quit".into());
        }

        self.pending.push(key.clone());
        let mut sequence = KeySequence(self.pending.clone());
        let mut lookup = lookup_keymaps(keymaps, &sequence);
        if matches!(lookup, Lookup::Unbound) && sequence.keys().len() == 1 && key.base == KeyBase::GuiReturn {
            let fallback = gui_return_fallback(key.clone());
            self.pending[0] = fallback;
            sequence = KeySequence(self.pending.clone());
            lookup = lookup_keymaps(keymaps, &sequence);
        }
        match lookup {
            Lookup::Command(command) if keymaps.iter().any(|keymap| keymap.has_continuation(&sequence)) => {
                self.dispatched_prefix = true;
                DispatchOutcome::Run(command)
            }
            Lookup::Command(command) => {
                self.pending.clear();
                self.dispatched_prefix = false;
                DispatchOutcome::Run(command)
            }
            Lookup::Prefix => DispatchOutcome::Pending(format!("{sequence}-")),
            Lookup::Unbound if self.dispatched_prefix => {
                self.pending.clear();
                self.dispatched_prefix = false;
                self.feed_keymaps(keymaps, key)
            }
            Lookup::Unbound => {
                self.pending.clear();
                if sequence.keys().len() == 1 && let Some(character) = key.is_self_insert() {
                    return DispatchOutcome::SelfInsert(character);
                }
                DispatchOutcome::Undefined(format!("{sequence} is undefined"))
            }
        }
    }
}

/// Characters the user's config translates from `C-M-s-` to `H-`
/// (~/.emacs.d/Readme.org, § Global keybindings / Menu key as Hyper).
const HYPER_CHARS: &str = "abcdefghijklmnopqrstuvwxyz0123456789-=[]\\;',./`!@#$%^&*()_+{}|:\"<>?~";

/// Applies Emacs's GUI Return fallback after no `<return>` binding matched.
pub fn gui_return_fallback(mut key: Key) -> Key {
    if key.base == KeyBase::GuiReturn { key.base = KeyBase::Return; }
    key
}

/// The Menu key holds Super+Alt+Ctrl on the user's Wayland keymap; like their Emacs
/// config, turn `C-M-s-<key>` into `H-<key>` (Shift is kept: `C-M-s-S-d` is `H-S-d`)
/// for the keys their config lists. Every other key is returned unchanged.
/// Shift held with a letter arrives as the uppercase character with Shift consumed
/// (`C-M-s-E` is `H-E`, the user's er/contract-region binding; milestone 9 L7).
pub fn translate_hyper(key: Key) -> Key {
    let menu = key.modifiers.ctrl && key.modifiers.meta && key.modifiers.super_key && !key.modifiers.hyper;
    let listed = match key.base {
        KeyBase::Char(character) => HYPER_CHARS.contains(character) || character.is_ascii_uppercase(),
        KeyBase::Return | KeyBase::GuiReturn | KeyBase::Tab | KeyBase::Backspace | KeyBase::Delete | KeyBase::Escape
        | KeyBase::Left | KeyBase::Right | KeyBase::Up | KeyBase::Down | KeyBase::Home | KeyBase::End
        | KeyBase::PageUp | KeyBase::PageDown => true,
        KeyBase::F(number) => (1..=12).contains(&number),
        KeyBase::Mouse(_) => true,
    };
    if !(menu && listed) {
        return key;
    }
    let consumed = matches!(key.base, KeyBase::Char(character) if character.is_ascii_uppercase());
    let modifiers = Modifiers { hyper: true, shift: key.modifiers.shift && !consumed, ..Modifiers::default() };
    Key::new(modifiers, key.base)
}

/// Returns the global bindings provided by the editor core.
pub fn default_global_keymap() -> Keymap {
    let mut keymap = Keymap::new();
    for (keys, command) in [
        ("<left>", "backward-char"),
        ("C-b", "backward-char"),
        ("<right>", "forward-char"),
        ("C-f", "forward-char"),
        ("<up>", "previous-line"),
        ("C-p", "previous-line"),
        ("<down>", "next-line"),
        ("C-n", "next-line"),
        ("C-a", "move-beginning-of-line"),
        ("C-e", "move-end-of-line"),
        ("C-<", "beginning-of-buffer"),
        ("C->", "end-of-buffer"),
        ("M-<", "beginning-of-buffer"),
        ("M->", "end-of-buffer"),
        ("RET", "newline"),
        ("TAB", "indent-for-tab-command"),
        ("C-M-\\", "indent-region"),
        ("DEL", "delete-backward-char"),
        ("<delete>", "delete-forward-char"),
        ("C-d", "delete-char"),
        ("M-f", "forward-word"),
        ("M-b", "backward-word"),
        // Emacs binds C-<right>/C-<left> to right-word/left-word (milestone 9 L7).
        ("C-<right>", "forward-word"),
        ("C-<left>", "backward-word"),
        ("C-x C-s", "save-buffer"),
        ("C-x C-w", "switch-to-scratch"),
        ("C-x #", "server-edit"),
        ("C-x C-x", "exchange-point-and-mark"),
        ("C-x u", "undo-tree-visualize"),
        ("C-SPC", "set-mark-command"),
        ("C-w", "kill-region"),
        ("M-w", "kill-ring-save"),
        ("C-k", "kill-line"),
        ("C-y", "yank"),
        ("M-y", "consult-yank-pop"),
        ("C-c a", "mc/mark-all-like-this"),
        ("C-c C-a", "mc/edit-lines"),
        ("C-M-<return>", "mc/edit-lines"),
        ("H-.", "mc/mark-next-like-this"),
        ("H-,", "mc/mark-previous-like-this"),
        ("H->", "mc/skip-to-next-like-this"),
        ("H-f", "project-find-file"),
        ("H-g", "fiachetti/consult-ripgrep-project"),
        ("H-G", "fiachetti/consult-ripgrep-dir"),
        ("C-s", "consult-line"),
        ("C-.", "embark-act"),
        ("C-;", "embark-dwim"),
        ("C-h B", "embark-bindings"),
        ("C-u", "universal-argument"),
        ("C-u C-h B", "embark-bindings"),
        ("C-c f", "consult-find"),
        ("C-c r", "consult-ripgrep"),
        ("C-c m", "consult-imenu"),
        ("C-/", "undo-tree-undo"),
        ("C-_", "undo-tree-undo"),
        ("C-?", "undo-tree-redo"),
        ("M-_", "undo-tree-redo"),
        ("H--", "kill-whole-line"),
        ("H-r r", "rspec-rerun"),
        ("H-r t", "rspec-toggle"),
        ("H-r v", "rspec-verify"),
        ("H-r a", "rspec-verify-all"),
        ("H-r H-a", "rspec-verify-all"),
        ("H-r s", "rspec-verify-single"),
        ("H-r f", "rspec-last-failed"),
        ("H-s", "save-buffer"),
        ("H-[", "increase-font"),
        ("H-]", "decrease-font"),
        ("<f5>", "revert-buffer"),
        ("C-x C-c", "save-buffers-kill-terminal"),
        ("M-x", "execute-extended-command"),
        ("C-x C-f", "find-file"),
        ("C-x d", "dired"),
        ("C-c g", "magit-status"),
        ("C-c C-g", "magit-status"),
        ("C-x b", "consult-buffer"),
        ("C-x 2", "split-window-below"),
        ("C-x 3", "split-window-right"),
        ("C-x 0", "delete-window"),
        ("C-x 1", "delete-other-windows"),
        ("C-x o", "other-window"),
        ("H-<left>", "windmove-left"),
        ("H-<right>", "windmove-right"),
        ("H-<up>", "windmove-up"),
        ("H-<down>", "windmove-down"),
        ("H-w", "balance-windows"),
        ("C-c <left>", "winner-undo"),
        ("C-c <right>", "winner-redo"),
        ("<mouse-2>", "mouse-yank-primary"),
        ("<mouse-3>", "mouse-save-then-kill"),
        ("C-x 4 b", "consult-buffer-other-window"),
        ("C-x 4 f", "find-file-other-window"),
        ("<wheel-up>", "mwheel-scroll"),
        ("<wheel-down>", "mwheel-scroll"),
        ("S-<wheel-up>", "mwheel-scroll"),
        ("S-<wheel-down>", "mwheel-scroll"),
        ("C-<wheel-up>", "text-scale-increase"),
        ("C-<wheel-down>", "text-scale-decrease"),
    ] {
        keymap.bind(keys.parse().expect("static key notation is valid"), command);
    }
    keymap
}

/// Built-in and editor-level command names offered by `M-x`.
pub fn command_names() -> Vec<String> {
    [
        "backward-char", "consult-buffer", "consult-buffer-other-window", "consult-find", "consult-imenu", "consult-line", "consult-ripgrep", "consult-yank-pop", "delete-backward-char", "delete-char", "delete-forward-char",
        "dired", "dired-find-alternate-file", "dired-find-file", "dired-narrow", "dired-next-line", "dired-omit-mode", "dired-previous-line", "dired-toggle-details", "dired-up-directory", "execute-extended-command", "fiachetti/consult-ripgrep-dir", "fiachetti/consult-ripgrep-project", "fiachetti/dired-bottom", "fiachetti/dired-top", "find-file", "forward-char", "keyboard-quit", "magit-status", "project-find-file", "revert-buffer",
        "beginning-of-buffer", "end-of-buffer", "move-beginning-of-line", "move-end-of-line", "newline", "indent-for-tab-command", "indent-region", "next-line", "forward-word", "backward-word",
        "previous-line", "save-buffer", "increase-font", "decrease-font", "server-edit", "save-buffers-kill-terminal", "switch-to-buffer", "switch-to-scratch", "undo-tree-visualize",
        "split-window-below", "split-window-right", "delete-window", "delete-other-windows", "other-window",
        "windmove-left", "windmove-right", "windmove-up", "windmove-down", "balance-windows", "winner-undo", "winner-redo",
        "switch-to-buffer-other-window", "find-file-other-window",
        "undo-tree-redo", "undo-tree-undo", "mc/mark-all-like-this", "mc/mark-next-like-this", "mc/mark-previous-like-this", "mc/skip-to-next-like-this", "mc/edit-lines",
    ].into_iter().map(str::to_owned).collect()
}

/// Inserts a character at point for a self-insert dispatch outcome.
pub fn self_insert(character: char, buffer: &mut Buffer) {
    buffer.insert_str(&character.to_string());
}

/// Runs a core command, or returns `None` for commands handled by Ruby in T6.
pub fn run_builtin(name: &str, buffer: &mut Buffer) -> Option<Result<Option<String>, String>> {
    let result = match name {
        "forward-char" => { buffer.forward_char(); Ok(None) }
        "backward-char" => { buffer.backward_char(); Ok(None) }
        "forward-word" => { buffer.forward_word(); Ok(None) }
        "backward-word" => { buffer.backward_word(); Ok(None) }
        "next-line" => { buffer.next_line(); Ok(None) }
        "previous-line" => { buffer.previous_line(); Ok(None) }
        "move-beginning-of-line" => { buffer.beginning_of_line(); Ok(None) }
        "move-end-of-line" => { buffer.end_of_line(); Ok(None) }
        "newline" => { buffer.newline(); Ok(None) }
        "indent-for-tab-command" => { buffer.indent_for_tab(); Ok(None) }
        "indent-region" => { buffer.indent_region(); Ok(None) }
        "delete-backward-char" => { buffer.delete_backward(); Ok(None) }
        "delete-forward-char" => { buffer.delete_forward(); Ok(None) }
        // C-d: delete-char ignores an active region (only delete-forward-char and DEL delete it).
        "delete-char" => { if buffer.point_char_index() == buffer.size() { return Some(Err("End of buffer".into())); } buffer.delete_forward(); Ok(None) }
        "save-buffer" => buffer.save().map(Some).map_err(|error| error.to_string()),
        "keyboard-quit" => Ok(Some("Quit".to_string())),
        _ => return None,
    };
    Some(result)
}

fn lookup_keymaps(keymaps: &[&Keymap], sequence: &KeySequence) -> Lookup {
    let mut prefix = false;
    for (index, keymap) in keymaps.iter().enumerate() {
        match keymap.lookup(sequence) {
            Lookup::Command(mut command) => {
                // A local `[remap COMMAND]` transforms a command found in a
                // less-specific map; a direct local binding has already won.
                for remapping_map in keymaps[..index].iter() {
                    if let Some(remapped) = remapping_map.remap_command(&command) { command = remapped; break; }
                }
                return Lookup::Command(command);
            }
            Lookup::Prefix => prefix = true,
            Lookup::Unbound => {}
        }
    }
    if prefix { Lookup::Prefix } else { Lookup::Unbound }
}

fn starts_with(keys: &[Key], prefix: &[Key]) -> bool {
    keys.starts_with(prefix)
}

fn parse_base(value: &str) -> Result<KeyBase, String> {
    let named = match value {
        "RET" => Some(KeyBase::Return),
        "DEL" => Some(KeyBase::Backspace),
        "TAB" => Some(KeyBase::Tab),
        "SPC" => Some(KeyBase::Char(' ')),
        _ => None,
    };
    if let Some(base) = named {
        return Ok(base);
    }
    if value.starts_with('<') && value.ends_with('>') {
        return match &value[1..value.len() - 1] {
            "return" => Ok(KeyBase::GuiReturn),
            "backspace" => Ok(KeyBase::Backspace),
            "delete" => Ok(KeyBase::Delete),
            "tab" | "backtab" => Ok(KeyBase::Tab),
            "escape" => Ok(KeyBase::Escape),
            "left" => Ok(KeyBase::Left),
            "right" => Ok(KeyBase::Right),
            "up" => Ok(KeyBase::Up),
            "down" => Ok(KeyBase::Down),
            "home" => Ok(KeyBase::Home),
            "end" => Ok(KeyBase::End),
            "prior" | "pageup" => Ok(KeyBase::PageUp),
            "next" | "pagedown" => Ok(KeyBase::PageDown),
            name if name.strip_prefix('f').and_then(|number| number.parse::<u8>().ok()).is_some_and(|number| (1..=12).contains(&number)) => {
                Ok(KeyBase::F(name[1..].parse().unwrap()))
            }
            "mouse-1" => Ok(KeyBase::Mouse(MouseKey::Mouse1)),
            "down-mouse-1" => Ok(KeyBase::Mouse(MouseKey::DownMouse1)),
            "drag-mouse-1" => Ok(KeyBase::Mouse(MouseKey::DragMouse1)),
            "double-mouse-1" => Ok(KeyBase::Mouse(MouseKey::DoubleMouse1)),
            "triple-mouse-1" => Ok(KeyBase::Mouse(MouseKey::TripleMouse1)),
            "mouse-2" => Ok(KeyBase::Mouse(MouseKey::Mouse2)),
            "down-mouse-2" => Ok(KeyBase::Mouse(MouseKey::DownMouse2)),
            "drag-mouse-2" => Ok(KeyBase::Mouse(MouseKey::DragMouse2)),
            "mouse-3" => Ok(KeyBase::Mouse(MouseKey::Mouse3)),
            "down-mouse-3" => Ok(KeyBase::Mouse(MouseKey::DownMouse3)),
            "drag-mouse-3" => Ok(KeyBase::Mouse(MouseKey::DragMouse3)),
            "wheel-up" => Ok(KeyBase::Mouse(MouseKey::WheelUp)),
            "wheel-down" => Ok(KeyBase::Mouse(MouseKey::WheelDown)),
            // These private-use scalars carry named dead-key events through the
            // frontend-independent keymap without making ordinary text input
            // self-insert them.  The GUI still needs WinitKey::Dead translation.
            "dead-acute" => Ok(KeyBase::Char('\u{f000}')),
            "dead-grave" => Ok(KeyBase::Char('\u{f001}')),
            "dead-diaeresis" => Ok(KeyBase::Char('\u{f002}')),
            "dead-tilde" => Ok(KeyBase::Char('\u{f003}')),
            _ => Err(format!("unknown named key {value:?}")), 
        };
    }
    let mut characters = value.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) if !character.is_control() && !character.is_whitespace() => Ok(KeyBase::Char(character)),
        _ => Err(format!("invalid base key {value:?}")),
    }
}

fn display_base(base: &KeyBase, modified: bool) -> String {
    match base {
        KeyBase::Char(' ') => "SPC".into(),
        KeyBase::Char('\u{f000}') => "<dead-acute>".into(),
        KeyBase::Char('\u{f001}') => "<dead-grave>".into(),
        KeyBase::Char('\u{f002}') => "<dead-diaeresis>".into(),
        KeyBase::Char('\u{f003}') => "<dead-tilde>".into(),
        KeyBase::Char(character) => character.to_string(),
        KeyBase::Return if !modified => "RET".into(),
        KeyBase::GuiReturn if !modified => "RET".into(),
        KeyBase::Backspace if !modified => "DEL".into(),
        KeyBase::Tab if !modified => "TAB".into(),
        KeyBase::Return => "<return>".into(),
        KeyBase::GuiReturn => "<return>".into(),
        KeyBase::Backspace => "<backspace>".into(),
        KeyBase::Tab => "<tab>".into(),
        KeyBase::Delete => "<delete>".into(),
        KeyBase::Escape => "<escape>".into(),
        KeyBase::Left => "<left>".into(),
        KeyBase::Right => "<right>".into(),
        KeyBase::Up => "<up>".into(),
        KeyBase::Down => "<down>".into(),
        KeyBase::Home => "<home>".into(),
        KeyBase::End => "<end>".into(),
        KeyBase::PageUp => "<pageup>".into(),
        KeyBase::PageDown => "<pagedown>".into(),
        KeyBase::F(number) => format!("<f{number}>"),
        KeyBase::Mouse(mouse) => format!("<{}>", mouse.notation()),
    }
}
