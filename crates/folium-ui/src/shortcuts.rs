use gtk4::gdk;

/// Formats a captured key event into a canonical shortcut string, or None for modifiers alone.
pub fn format_captured_shortcut(key: gdk::Key, mods: gdk::ModifierType) -> Option<String> {
    use gdk::Key;

    if matches!(
        key,
        Key::Control_L
            | Key::Control_R
            | Key::Shift_L
            | Key::Shift_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::Super_L
            | Key::Super_R
            | Key::ISO_Level3_Shift
    ) {
        return None;
    }

    let raw_name = key.name()?;
    let key_name = if raw_name.len() == 1 {
        raw_name.to_uppercase()
    } else {
        raw_name.to_string()
    };

    let mut parts = Vec::new();
    if mods.contains(gdk::ModifierType::CONTROL_MASK) {
        parts.push("Ctrl".to_string());
    }
    if mods.contains(gdk::ModifierType::SHIFT_MASK) {
        parts.push("Shift".to_string());
    }
    if mods.contains(gdk::ModifierType::ALT_MASK) {
        parts.push("Alt".to_string());
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

/// Checks whether a GTK key event matches a configured shortcut expression.
pub fn key_matches_shortcut(key: gdk::Key, mods: gdk::ModifierType, shortcut: &str) -> bool {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return false;
    }

    let mut need_ctrl = false;
    let mut need_shift = false;
    let mut need_alt = false;
    let mut key_part = "";

    for part in trimmed.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => need_ctrl = true,
            "shift" => need_shift = true,
            "alt" => need_alt = true,
            _ => key_part = p,
        }
    }

    let has_ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
    let has_shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
    let has_alt = mods.contains(gdk::ModifierType::ALT_MASK);

    if has_ctrl != need_ctrl || has_shift != need_shift || has_alt != need_alt {
        return false;
    }

    let Some(name) = key.name() else {
        return false;
    };

    name.eq_ignore_ascii_case(key_part)
        || (key_part.eq_ignore_ascii_case("delete") && name.eq_ignore_ascii_case("Delete"))
        || (key_part.eq_ignore_ascii_case("del") && name.eq_ignore_ascii_case("Delete"))
}
