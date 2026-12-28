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

    let key_lower = key_part.to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();

    match key_lower.as_str() {
        "=" | "equal" | "+" | "plus" => {
            matches!(
                name_lower.as_str(),
                "equal" | "kp_equal" | "plus" | "kp_add"
            )
        }
        "-" | "minus" => matches!(name_lower.as_str(), "minus" | "kp_subtract"),
        "0" => matches!(name_lower.as_str(), "0" | "kp_0"),
        "delete" | "del" => name_lower == "delete",
        "backspace" | "bksp" => name_lower == "backspace",
        _ => name_lower == key_lower,
    }
}

/// Normalizes a shortcut expression for duplicate/conflict comparison.
pub fn normalize_shortcut(shortcut: &str) -> String {
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key_part = String::new();

    for part in shortcut.split('+') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" => alt = true,
            other => {
                key_part = match other.to_ascii_lowercase().as_str() {
                    "minus" | "kp_subtract" => "-".to_string(),
                    "equal" | "kp_equal" => "=".to_string(),
                    "plus" | "kp_add" => "+".to_string(),
                    s => s.to_string(),
                };
            }
        }
    }

    if key_part.is_empty() {
        return String::new();
    }

    let mut parts = Vec::new();
    if ctrl {
        parts.push("ctrl");
    }
    if shift {
        parts.push("shift");
    }
    if alt {
        parts.push("alt");
    }

    let mut out = parts.join("+");
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(&key_part);
    out
}

/// Scope in which a keyboard shortcut is active and checked for conflicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutScope {
    Vault,
    Editor,
}

/// Returns the action id of another shortcut already bound to `candidate`
/// within the same `ShortcutScope`, if any.
pub fn find_shortcut_conflict_in_scope<'a>(
    entries: &[(&'a str, &str, ShortcutScope)],
    current_action: &str,
    current_scope: ShortcutScope,
    candidate: &str,
) -> Option<&'a str> {
    let target = normalize_shortcut(candidate);
    if target.is_empty() {
        return None;
    }

    entries
        .iter()
        .find(|(action, expr, scope)| {
            *scope == current_scope
                && *action != current_action
                && normalize_shortcut(expr) == target
        })
        .map(|(action, _, _)| *action)
}

/// Returns the action id of another shortcut already bound to `candidate`, if any.
#[cfg(test)]
pub fn find_shortcut_conflict<'a>(
    entries: &[(&'a str, &str)],
    current_action: &str,
    candidate: &str,
) -> Option<&'a str> {
    let target = normalize_shortcut(candidate);
    if target.is_empty() {
        return None;
    }

    entries
        .iter()
        .find(|(action, expr)| *action != current_action && normalize_shortcut(expr) == target)
        .map(|(action, _)| *action)
}

#[cfg(test)]
mod tests;
