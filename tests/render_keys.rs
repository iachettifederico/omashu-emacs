use omashu_emacs::render::convert_key;
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey, SmolStr};

fn convert(logical: WinitKey, text: Option<&str>, modifiers: ModifiersState) -> Option<String> {
    convert_key(&logical, text, modifiers).map(|key| key.to_string())
}

fn character(value: &str) -> WinitKey {
    WinitKey::Character(SmolStr::new(value))
}

#[test]
fn space_bar_is_spc() {
    assert_eq!(convert(WinitKey::Named(NamedKey::Space), Some(" "), ModifiersState::empty()), Some("SPC".into()));
}

#[test]
fn control_space_keeps_control() {
    assert_eq!(convert(WinitKey::Named(NamedKey::Space), None, ModifiersState::CONTROL), Some("C-SPC".into()));
}

#[test]
fn characters_use_shifted_text_without_shift_modifier() {
    assert_eq!(convert(character("a"), Some("a"), ModifiersState::empty()), Some("a".into()));
    assert_eq!(convert(character("A"), Some("A"), ModifiersState::SHIFT), Some("A".into()));
    assert_eq!(convert(character("!"), Some("!"), ModifiersState::SHIFT), Some("!".into()));
    assert_eq!(convert(character("x"), None, ModifiersState::CONTROL), Some("C-x".into()));
}

#[test]
fn named_keys_map_to_emacs_notation() {
    assert_eq!(convert(WinitKey::Named(NamedKey::Enter), None, ModifiersState::empty()), Some("RET".into()));
    assert_eq!(convert(WinitKey::Named(NamedKey::Backspace), None, ModifiersState::empty()), Some("DEL".into()));
    assert_eq!(convert(WinitKey::Named(NamedKey::ArrowUp), None, ModifiersState::empty()), Some("<up>".into()));
}

#[test]
fn unmapped_named_key_is_ignored() {
    assert_eq!(convert(WinitKey::Named(NamedKey::CapsLock), None, ModifiersState::empty()), None);
}
