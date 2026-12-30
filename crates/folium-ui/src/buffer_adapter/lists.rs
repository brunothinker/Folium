use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter};

/// Strips an alphabetical list prefix matching the requested letter case.
fn strip_alpha_prefix_case(text: &str, uppercase: bool) -> Option<&str> {
    let dot_pos = text.find(". ")?;
    let alpha_part = &text[..dot_pos];
    let valid = !alpha_part.is_empty()
        && alpha_part.chars().all(|c| {
            if uppercase {
                c.is_ascii_uppercase()
            } else {
                c.is_ascii_lowercase()
            }
        });
    if valid {
        Some(&text[dot_pos + 2..])
    } else {
        None
    }
}

/// Strips any alphabetical list prefix (`a. ` or `A. `).
fn strip_alpha_prefix(text: &str) -> Option<&str> {
    strip_alpha_prefix_case(text, false).or_else(|| strip_alpha_prefix_case(text, true))
}

/// Converts a 1-based index into Excel-style letters (1 -> "a"/"A", 27 -> "aa"/"AA").
pub(super) fn index_to_alpha(mut n: usize, uppercase: bool) -> String {
    let base = if uppercase { b'A' } else { b'a' };
    if n == 0 {
        return (base as char).to_string();
    }
    let mut chars = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        chars.push((base + rem as u8) as char);
        n = (n - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

/// Converts letters of the given case back to a 1-based index ("a"/"A" -> 1, "aa"/"AA" -> 27).
pub(super) fn alpha_to_index(s: &str, uppercase: bool) -> Option<usize> {
    let base = if uppercase { b'A' } else { b'a' };
    let valid = !s.is_empty()
        && s.chars().all(|c| {
            if uppercase {
                c.is_ascii_uppercase()
            } else {
                c.is_ascii_lowercase()
            }
        });
    if !valid {
        return None;
    }
    let mut acc = 0usize;
    for b in s.bytes() {
        acc = acc * 26 + (b - base + 1) as usize;
    }
    Some(acc)
}

/// Returns the character length of any leading list/checklist prefix (handles stacked prefixes).
pub(super) fn any_list_prefix_char_len(text: &str) -> usize {
    let mut rest = text;
    let mut total_chars = 0usize;
    loop {
        if let Some(after) = rest
            .strip_prefix("• ")
            .or_else(|| rest.strip_prefix("☐ "))
            .or_else(|| rest.strip_prefix("☑ "))
        {
            total_chars += 2;
            rest = after;
        } else if let Some(after) = strip_numbered_prefix(rest).or_else(|| strip_alpha_prefix(rest))
        {
            total_chars += rest.chars().count() - after.chars().count();
            rest = after;
        } else {
            break;
        }
    }
    total_chars
}

/// Inserts a list prefix carrying the tags of the text that follows it.
fn insert_prefix(buffer: &TextBuffer, iter: &mut TextIter, prefix: &str) {
    let tags = iter.tags();
    let start_offset = iter.offset();
    buffer.insert(iter, prefix);
    let start = buffer.iter_at_offset(start_offset);
    for tag in tags {
        buffer.apply_tag(&tag, &start, iter);
    }
}

/// Toggles an incremental alphabetical list (`a. ` or `A. `) on selected lines or cursor line.
pub fn toggle_alpha_list_with_case(buffer: &TextBuffer, uppercase: bool) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let mut all_alpha = true;
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        if strip_alpha_prefix_case(&line_text, uppercase).is_none() {
            all_alpha = false;
            break;
        }
    }

    buffer.begin_user_action();
    if all_alpha {
        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
        }
    } else {
        let mut next_idx = 1usize;
        if start_line > 0
            && let Some(prev_start) = buffer.iter_at_line(start_line - 1)
        {
            let mut prev_end = prev_start;
            if !prev_end.ends_line() {
                prev_end.forward_to_line_end();
            }
            let prev_text = buffer.text(&prev_start, &prev_end, false);
            if let Some(dot_pos) = prev_text.find(". ")
                && let Some(n) = alpha_to_index(&prev_text[..dot_pos], uppercase)
            {
                next_idx = n + 1;
            }
        }

        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
            let prefix = format!("{}. ", index_to_alpha(next_idx, uppercase));
            insert_prefix(buffer, &mut line_start, &prefix);
            next_idx += 1;
        }
    }
    buffer.end_user_action();
}

/// Toggles an incremental lowercase alphabetical list (`a. `, `b. `, `c. `).
pub fn toggle_alpha_list(buffer: &TextBuffer) {
    toggle_alpha_list_with_case(buffer, false);
}

/// Toggles an incremental uppercase alphabetical list (`A. `, `B. `, `C. `).
pub fn toggle_alpha_list_upper(buffer: &TextBuffer) {
    toggle_alpha_list_with_case(buffer, true);
}

/// Toggles a list prefix on selected lines or the cursor line, replacing any other list kind.
pub fn toggle_list_prefix(buffer: &TextBuffer, prefix: &str) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let is_checkbox_target = prefix == "☐ " || prefix == "☑ ";

    buffer.begin_user_action();
    for line in start_line..=end_line {
        let Some(mut line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        let existing_len = any_list_prefix_char_len(&line_text);
        let already_same = line_text.starts_with(prefix)
            || (is_checkbox_target && (line_text.starts_with("☐ ") || line_text.starts_with("☑ ")));
        let only_same = already_same && existing_len == prefix.chars().count();

        if existing_len > 0 {
            let mut prefix_end = line_start;
            prefix_end.forward_chars(existing_len as i32);
            buffer.delete(&mut line_start, &mut prefix_end);
        }
        if !only_same {
            insert_prefix(buffer, &mut line_start, prefix);
        }
    }
    buffer.end_user_action();
}

/// Toggles `☐` / `☑` when `iter` is over a checklist marker at line start.
pub fn toggle_checkbox_at_iter(buffer: &TextBuffer, iter: &TextIter) -> bool {
    let line = iter.line();
    let Some(mut line_start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let line_text = buffer.text(&line_start, &line_end, false);

    // Only toggle within the leading checkbox marker.
    if iter.line_offset() > 2 {
        return false;
    }

    let replacement = if line_text.starts_with("☐ ") {
        Some("☑ ")
    } else if line_text.starts_with("☑ ") {
        Some("☐ ")
    } else {
        None
    };

    if let Some(new_prefix) = replacement {
        let mut size_tags = Vec::new();
        for tag in line_start.tags() {
            if let Some(name) = tag.name()
                && name.starts_with("size:")
            {
                size_tags.push(tag.clone());
            }
        }
        let mut prefix_end = line_start;
        prefix_end.forward_chars(2);
        buffer.begin_user_action();
        let insert_offset = line_start.offset();
        buffer.delete(&mut line_start, &mut prefix_end);
        buffer.insert(&mut line_start, new_prefix);
        let new_start = buffer.iter_at_offset(insert_offset);
        let mut new_end = new_start;
        new_end.forward_chars(2);
        for tag in size_tags {
            buffer.apply_tag(&tag, &new_start, &new_end);
        }
        buffer.end_user_action();
        return true;
    }
    false
}

/// Strips a numeric list prefix (e.g. `12. `) and returns the remaining text.
fn strip_numbered_prefix(text: &str) -> Option<&str> {
    let dot_pos = text.find(". ")?;
    let num_part = &text[..dot_pos];
    if !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit()) {
        Some(&text[dot_pos + 2..])
    } else {
        None
    }
}

/// Toggles an incremental numbered list on selected lines or the cursor line.
pub fn toggle_numbered_list(buffer: &TextBuffer) {
    let (start, end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    let start_line = start.line();
    let end_line = end.line();

    let mut all_numbered = true;
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, false);
        if strip_numbered_prefix(&line_text).is_none() {
            all_numbered = false;
            break;
        }
    }

    buffer.begin_user_action();
    if all_numbered {
        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);
            if let Some(rest) = strip_numbered_prefix(&line_text) {
                let prefix_len = line_text.chars().count() - rest.chars().count();
                let mut prefix_end = line_start;
                prefix_end.forward_chars(prefix_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
        }
    } else {
        let mut next_num = 1usize;
        if start_line > 0
            && let Some(prev_start) = buffer.iter_at_line(start_line - 1)
        {
            let mut prev_end = prev_start;
            if !prev_end.ends_line() {
                prev_end.forward_to_line_end();
            }
            let prev_text = buffer.text(&prev_start, &prev_end, false);
            if let Some(dot_pos) = prev_text.find(". ")
                && let Ok(n) = prev_text[..dot_pos].parse::<usize>()
            {
                next_num = n + 1;
            }
        }

        for line in start_line..=end_line {
            let Some(mut line_start) = buffer.iter_at_line(line) else {
                continue;
            };
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, false);

            let existing_len = any_list_prefix_char_len(&line_text);
            if existing_len > 0 {
                let mut prefix_end = line_start;
                prefix_end.forward_chars(existing_len as i32);
                buffer.delete(&mut line_start, &mut prefix_end);
            }
            let prefix = format!("{next_num}. ");
            insert_prefix(buffer, &mut line_start, &prefix);
            next_num += 1;
        }
    }
    buffer.end_user_action();
}

/// Scales `list-tab:N` left margins to match the current page margin and zoom scale.
pub fn scale_list_tags(buffer: &TextBuffer, page_left_margin: i32, render_scale: f64) {
    let table = buffer.tag_table();
    let step = (18.0 * render_scale).round() as i32;
    let marker_offset = (12.0 * render_scale).round() as i32;
    for level in 1..=8i32 {
        if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
            // Subtract marker_offset from left_margin so the bullet aligns exactly
            // with plain-text tab stops (page_left_margin + level * step).
            tag.set_left_margin(page_left_margin + level * step);
            tag.set_indent(-marker_offset);
        }
    }
}

/// Returns a `TabArray` matching the exact pixel step used by `list-tab:N`.
pub fn build_list_tab_array(render_scale: f64) -> gtk4::pango::TabArray {
    let step = (18.0 * render_scale).round() as i32;
    let mut tabs = gtk4::pango::TabArray::new(1, true);
    tabs.set_tab(0, gtk4::pango::TabAlign::Left, step);
    tabs
}

fn is_list_line_text(line_text: &str) -> bool {
    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    let body = &line_text[leading_tabs..];
    body.starts_with("• ")
        || body.starts_with("☐ ")
        || body.starts_with("☑ ")
        || strip_numbered_prefix(body).is_some()
        || strip_alpha_prefix(body).is_some()
}

fn line_text_at(buffer: &TextBuffer, line: i32) -> Option<String> {
    let line_start = buffer.iter_at_line(line)?;
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    Some(buffer.text(&line_start, &line_end, true).to_string())
}

/// Returns `(first_line, last_line)` of the contiguous list block containing `line`.
fn list_block_bounds(buffer: &TextBuffer, line: i32) -> Option<(i32, i32)> {
    let text = line_text_at(buffer, line)?;
    if !is_list_line_text(&text) {
        return None;
    }
    let mut first = line;
    while first > 0 {
        match line_text_at(buffer, first - 1) {
            Some(t) if is_list_line_text(&t) => first -= 1,
            _ => break,
        }
    }
    let last_possible = (buffer.line_count() - 1).max(0);
    let mut last = line;
    while last < last_possible {
        match line_text_at(buffer, last + 1) {
            Some(t) if is_list_line_text(&t) => last += 1,
            _ => break,
        }
    }
    Some((first, last))
}

/// Applies `list-tab:N` margin tags so wrapped list lines align with the item indent.
pub fn sync_list_tab_indent_on_line(buffer: &TextBuffer, line: i32) {
    let Some(line_start) = buffer.iter_at_line(line) else {
        return;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let table = buffer.tag_table();
    for level in 1..=8i32 {
        if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
            buffer.remove_tag(&tag, &line_start, &line_end);
        }
    }
    if let Some(hidden) = table.lookup("list-tab:hidden") {
        buffer.remove_tag(&hidden, &line_start, &line_end);
    }
    let line_text = buffer.text(&line_start, &line_end, true).to_string();
    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    if leading_tabs == 0 || !is_list_line_text(&line_text) {
        return;
    }
    let level = leading_tabs.min(8);
    if let Some(tag) = table.lookup(&format!("list-tab:{level}")) {
        buffer.apply_tag(&tag, &line_start, &line_end);
    }
    if let Some(hidden) = table.lookup("list-tab:hidden") {
        let mut tabs_end = line_start;
        tabs_end.forward_chars(leading_tabs as i32);
        buffer.apply_tag(&hidden, &line_start, &tabs_end);
    }
}

/// Indents or outdents the entire contiguous list block containing the cursor.
pub fn indent_list_block(buffer: &TextBuffer, outdent: bool) -> bool {
    let cursor = buffer.iter_at_offset(buffer.cursor_position());
    let Some((first, last)) = list_block_bounds(buffer, cursor.line()) else {
        return false;
    };
    buffer.begin_user_action();
    for line in first..=last {
        let Some(mut line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        if outdent {
            let mut next = line_start;
            if next.forward_char() && buffer.text(&line_start, &next, true) == "\t" {
                buffer.delete(&mut line_start, &mut next);
            }
        } else {
            buffer.insert(&mut line_start, "\t");
        }
        sync_list_tab_indent_on_line(buffer, line);
    }
    buffer.end_user_action();
    true
}

/// Handles Enter inside list items:
/// - Empty item: strips the prefix and exits the list.
/// - Non-empty item: inserts a newline with the next sequential prefix.
///
/// Returns `true` if the event was handled.
pub fn handle_list_enter(buffer: &TextBuffer) -> bool {
    let cursor = buffer.iter_at_offset(buffer.cursor_position());
    let line = cursor.line();
    let Some(mut line_start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let line_text = buffer.text(&line_start, &line_end, true).to_string();

    let leading_tabs = line_text.chars().take_while(|&c| c == '\t').count();
    let indent = "\t".repeat(leading_tabs);
    let body = &line_text[indent.len()..];

    let next_prefix: Option<(usize, String)> = if body.starts_with("• ") {
        Some(("• ".chars().count(), "• ".to_string()))
    } else if body.starts_with("☐ ") || body.starts_with("☑ ") {
        Some((2, "☐ ".to_string()))
    } else if let Some((head, _)) = body.split_once(". ") {
        let marker_chars = head.chars().count() + 2;
        if !head.is_empty() && head.bytes().all(|b| b.is_ascii_digit()) {
            let n: usize = head.parse().unwrap_or(1);
            Some((marker_chars, format!("{}. ", n + 1)))
        } else if !head.is_empty()
            && head.len() <= 2
            && head.bytes().all(|b| b.is_ascii_lowercase())
        {
            let idx = alpha_to_index(head, false).unwrap_or(1);
            Some((
                marker_chars,
                format!("{}. ", index_to_alpha(idx + 1, false)),
            ))
        } else if !head.is_empty()
            && head.len() <= 2
            && head.bytes().all(|b| b.is_ascii_uppercase())
        {
            let idx = alpha_to_index(head, true).unwrap_or(1);
            Some((marker_chars, format!("{}. ", index_to_alpha(idx + 1, true))))
        } else {
            None
        }
    } else {
        None
    };

    let Some((marker_chars, next)) = next_prefix else {
        return false;
    };

    let prefix_chars = leading_tabs + marker_chars;
    let after_prefix = line_text.chars().skip(prefix_chars).collect::<String>();
    if after_prefix.trim().is_empty() {
        let mut del_end = line_start;
        del_end.forward_chars(prefix_chars as i32);
        buffer.begin_user_action();
        buffer.delete(&mut line_start, &mut del_end);
        buffer.end_user_action();
        sync_list_tab_indent_on_line(buffer, line);
        return true;
    }

    let mut ins = cursor;
    let insert_text = format!("\n{indent}{next}");
    buffer.begin_user_action();
    buffer.insert(&mut ins, &insert_text);
    buffer.end_user_action();
    sync_list_tab_indent_on_line(buffer, line + 1);
    true
}
