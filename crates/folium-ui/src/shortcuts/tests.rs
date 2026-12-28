use super::*;
use gtk4::gdk::{Key, ModifierType};

const CTRL: ModifierType = ModifierType::CONTROL_MASK;
const SHIFT: ModifierType = ModifierType::SHIFT_MASK;

#[test]
fn captured_shortcut_has_canonical_order() {
    let mods = CTRL | SHIFT | ModifierType::ALT_MASK;
    assert_eq!(
        format_captured_shortcut(Key::n, mods).as_deref(),
        Some("Ctrl+Shift+Alt+N")
    );
    assert_eq!(
        format_captured_shortcut(Key::F2, ModifierType::empty()).as_deref(),
        Some("F2")
    );
}

#[test]
fn modifier_alone_is_not_a_shortcut() {
    assert_eq!(format_captured_shortcut(Key::Control_L, CTRL), None);
    assert_eq!(format_captured_shortcut(Key::Shift_R, SHIFT), None);
}

#[test]
fn matching_requires_exact_modifiers() {
    assert!(key_matches_shortcut(Key::s, CTRL, "Ctrl+S"));
    assert!(!key_matches_shortcut(Key::s, CTRL | SHIFT, "Ctrl+S"));
    assert!(!key_matches_shortcut(
        Key::s,
        ModifierType::empty(),
        "Ctrl+S"
    ));
    assert!(!key_matches_shortcut(Key::s, CTRL, ""));
}

#[test]
fn zoom_keys_accept_keypad_variants() {
    assert!(key_matches_shortcut(Key::equal, CTRL, "Ctrl+="));
    assert!(key_matches_shortcut(Key::KP_Add, CTRL, "Ctrl+="));
    assert!(key_matches_shortcut(Key::KP_Subtract, CTRL, "Ctrl+-"));
    assert!(key_matches_shortcut(Key::KP_0, CTRL, "Ctrl+0"));
}

#[test]
fn normalization_ignores_case_spaces_and_order() {
    assert_eq!(normalize_shortcut(" Shift + Control + F "), "ctrl+shift+f");
    assert_eq!(normalize_shortcut("Ctrl+"), "");
}

#[test]
fn conflict_detects_duplicates_except_on_the_same_action() {
    let entries = [("find", "Ctrl+F"), ("bold", "Ctrl+B")];
    assert_eq!(
        find_shortcut_conflict(&entries, "bold", "ctrl+f"),
        Some("find")
    );
    assert_eq!(find_shortcut_conflict(&entries, "find", "Ctrl+F"), None);
    assert_eq!(find_shortcut_conflict(&entries, "bold", "Ctrl+I"), None);
}

#[test]
fn captured_minus_conflicts_with_default_zoom_out() {
    let captured = format_captured_shortcut(Key::minus, CTRL).unwrap();
    let entries = [("zoom_out", "Ctrl+-")];
    assert_eq!(
        find_shortcut_conflict(&entries, "bold", &captured),
        Some("zoom_out")
    );
}

#[test]
fn scoped_conflict_allows_same_key_across_scopes() {
    let entries = [
        ("delete", "Delete", ShortcutScope::Vault),
        ("editor_delete", "Backspace", ShortcutScope::Editor),
        ("rename", "F2", ShortcutScope::Vault),
    ];
    // Same key in different scope -> allowed
    assert_eq!(
        find_shortcut_conflict_in_scope(&entries, "editor_delete", ShortcutScope::Editor, "Delete",),
        None
    );
    // Same key in same scope -> conflict
    assert_eq!(
        find_shortcut_conflict_in_scope(&entries, "rename", ShortcutScope::Vault, "Delete",),
        Some("delete")
    );
    // Same action keeping its own key -> allowed
    assert_eq!(
        find_shortcut_conflict_in_scope(
            &entries,
            "editor_delete",
            ShortcutScope::Editor,
            "Backspace",
        ),
        None
    );
}
