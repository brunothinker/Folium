use folium_core::{Block, Span, TextAlign};
use gtk4::glib::translate::IntoGlib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Justification, TextBuffer, TextIter, TextTag, TextTagTable};

/// Initializes static tags in the editor `TextTagTable`.
/// Dynamic tags (`size:N`, `fg:#RRGGBB`, `bg:#RRGGBB`) are created on demand.
pub fn init_tag_table(table: &TextTagTable) {
    let ensure = |tag: TextTag| {
        if let Some(name) = tag.name()
            && table.lookup(&name).is_none() {
                table.add(&tag);
            }
    };

    ensure(
        TextTag::builder()
            .name("bold")
            .weight(pango::Weight::Bold.into_glib())
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("italic")
            .style(pango::Style::Italic)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("underline")
            .underline(pango::Underline::Single)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("strikethrough")
            .strikethrough(true)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:center")
            .justification(Justification::Center)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:right")
            .justification(Justification::Right)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("align:justify")
            .justification(Justification::Fill)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:title")
            .size_points(28.0)
            .weight(pango::Weight::Bold.into_glib())
            .pixels_above_lines(14)
            .pixels_below_lines(6)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:subtitle")
            .size_points(16.0)
            .foreground("#888888")
            .pixels_above_lines(4)
            .pixels_below_lines(8)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:h1")
            .size_points(24.0)
            .weight(pango::Weight::Bold.into_glib())
            .pixels_above_lines(12)
            .pixels_below_lines(6)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:h2")
            .size_points(19.0)
            .weight(pango::Weight::Bold.into_glib())
            .pixels_above_lines(10)
            .pixels_below_lines(4)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:h3")
            .size_points(15.0)
            .weight(pango::Weight::Bold.into_glib())
            .pixels_above_lines(8)
            .pixels_below_lines(4)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:quote")
            .style(pango::Style::Italic)
            .left_margin(64)
            .foreground("#9a9996")
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:code")
            .family("monospace")
            .background_rgba(&gtk4::gdk::RGBA::new(0.5, 0.5, 0.5, 0.14))
            .left_margin(56)
            .right_margin(48)
            .build(),
    );
    ensure(
        TextTag::builder()
            .name("block:divider")
            .justification(Justification::Center)
            .foreground("#77767b")
            .size_points(12.0)
            .editable(false)
            .pixels_above_lines(8)
            .pixels_below_lines(8)
            .build(),
    );
}

fn ensure_size_tag(table: &TextTagTable, points: f64) -> TextTag {
    let clean = format!("{points:.2}").trim_end_matches('0').trim_end_matches('.').to_string();
    let name = format!("size:{clean}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder()
        .name(&name)
        .size_points(points)
        .build();
    table.add(&tag);
    tag
}

fn ensure_fg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("fg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).foreground(hex).build();
    table.add(&tag);
    tag
}

fn ensure_bg_tag(table: &TextTagTable, hex: &str) -> TextTag {
    let name = format!("bg:{hex}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder().name(&name).background(hex).build();
    table.add(&tag);
    tag
}

fn ensure_link_tag(table: &TextTagTable, url: &str) -> TextTag {
    let name = format!("link:{url}");
    if let Some(existing) = table.lookup(&name) {
        return existing;
    }
    let tag = TextTag::builder()
        .name(&name)
        .foreground("#3584e4")
        .underline(pango::Underline::Single)
        .build();
    table.add(&tag);
    tag
}

/// Visual placeholder line used to represent `Block::Divider` in the buffer.
pub const DIVIDER_TEXT: &str = "─────────────────────────────────────────────────────────────────────────────────────────────────────────";

/// Returns the URL of a `link:<URL>` tag at `iter`, if present.
pub fn link_at_iter(iter: &TextIter) -> Option<String> {
    for tag in iter.tags() {
        if let Some(name) = tag.name()
            && let Some(url) = name.strip_prefix("link:")
        {
            return Some(url.to_string());
        }
    }
    None
}

/// Automatically detects `http://` and `https://` URLs in the buffer and applies `link:<URL>` tags.
pub fn autolink_buffer(buffer: &TextBuffer) {
    let table = buffer.tag_table();
    let line_count = buffer.line_count();
    for line in 0..line_count {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let text = buffer.text(&line_start, &line_end, false).to_string();
        let mut search_from = 0usize;
        while search_from < text.len() {
            let slice = &text[search_from..];
            let next_http = slice.find("http://");
            let next_https = slice.find("https://");
            let rel_pos = match (next_http, next_https) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => break,
            };
            let url_byte_start = search_from + rel_pos;
            let rest = &text[url_byte_start..];
            let url_byte_len = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                .unwrap_or(rest.len());
            let raw_url = &rest[..url_byte_len];
            let url = raw_url.trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if !url.is_empty() {
                let char_start = text[..url_byte_start].chars().count() as i32;
                let char_len = url.chars().count() as i32;
                let mut s = line_start;
                s.forward_chars(char_start);
                let mut e = s;
                e.forward_chars(char_len);
                if link_at_iter(&s).as_deref() != Some(url) {
                    let tag = ensure_link_tag(&table, url);
                    buffer.apply_tag(&tag, &s, &e);
                }
            }
            search_from = url_byte_start + url_byte_len.max(1);
        }
    }
}

/// Sets the exact `block:*` tag (or clears all `block:h*` when `None`) on the active line/selection.
pub fn set_heading_tag(buffer: &TextBuffer, tag_name: Option<&str>) {
    let (mut start, mut end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    start.set_line_offset(0);
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    let table = buffer.tag_table();
    remove_tags_with_prefix(buffer, &start, &end, "size:");
    for name in ["block:title", "block:subtitle", "block:h1", "block:h2", "block:h3"] {
        if let Some(t) = table.lookup(name) {
            buffer.remove_tag(&t, &start, &end);
        }
    }
    if let Some(name) = tag_name
        && let Some(t) = table.lookup(name)
    {
        buffer.apply_tag(&t, &start, &end);
    }
}

/// Returns the current heading tag (`block:h1`..`block:h3`) at the cursor line, if any.
pub fn current_heading_tag(buffer: &TextBuffer) -> Option<&'static str> {
    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    iter.set_line_offset(0);
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "block:title" => return Some("block:title"),
            "block:subtitle" => return Some("block:subtitle"),
            "block:h1" => return Some("block:h1"),
            "block:h2" => return Some("block:h2"),
            "block:h3" => return Some("block:h3"),
            _ => {}
        }
    }
    None
}


/// Returns true if the given line has the `block:divider` tag.
pub fn is_divider_line(buffer: &TextBuffer, line: i32) -> bool {
    let Some(dt) = buffer.tag_table().lookup("block:divider") else {
        return false;
    };
    let Some(iter) = buffer.iter_at_line(line) else {
        return false;
    };
    iter.has_tag(&dt)
}

/// Deletes an entire divider line and clears the `block:divider` tag so the line is editable again.
pub fn delete_divider_line(buffer: &TextBuffer, line: i32) -> bool {
    if !is_divider_line(buffer, line) {
        return false;
    }
    let Some(mut start) = buffer.iter_at_line(line) else {
        return false;
    };
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if let Some(dt) = buffer.tag_table().lookup("block:divider") {
        buffer.remove_tag(&dt, &start, &end);
    }
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    buffer.end_user_action();
    true
}

/// Inserts a divider block at the current cursor position.
pub fn insert_divider(buffer: &TextBuffer) {
    let table = buffer.tag_table();
    let Some(tag) = table.lookup("block:divider") else {
        return;
    };
    buffer.begin_user_action();
    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    if iter.line_offset() > 0 {
        buffer.insert(&mut iter, "\n");
    }
    let start_off = iter.offset();
    buffer.insert(&mut iter, DIVIDER_TEXT);
    let start = buffer.iter_at_offset(start_off);
    buffer.apply_tag(&tag, &start, &iter);
    buffer.insert(&mut iter, "\n");
    buffer.end_user_action();
}

fn remove_tags_with_prefix(buffer: &TextBuffer, start: &TextIter, end: &TextIter, prefix: &str) {
    let table = buffer.tag_table();
    let mut to_remove = Vec::new();
    table.foreach(|tag| {
        if let Some(name) = tag.name()
            && name.starts_with(prefix) {
                to_remove.push(tag.clone());
            }
    });
    for tag in to_remove {
        buffer.remove_tag(&tag, start, end);
    }
}

/// Toggles an inline tag (`bold`, `italic`, `underline`, `strikethrough`) on the current selection.
pub fn toggle_inline_tag(buffer: &TextBuffer, tag_name: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    let Some(tag) = buffer.tag_table().lookup(tag_name) else {
        return;
    };

    if start.has_tag(&tag) {
        buffer.remove_tag(&tag, &start, &end);
    } else {
        buffer.apply_tag(&tag, &start, &end);
    }
}

/// Applies a font family (`font:Name`), replacing any previous `font:*` tag.
pub fn apply_font_family(buffer: &TextBuffer, family: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    let name = format!("font:{family}");
    let table = buffer.tag_table();
    let tag = if let Some(existing) = table.lookup(&name) {
        existing
    } else {
        let created = gtk4::TextTag::builder()
            .name(&name)
            .family(family)
            .build();
        table.add(&created);
        created
    };
    remove_tags_with_prefix(buffer, &start, &end, "font:");
    buffer.apply_tag(&tag, &start, &end);
}

/// Applies a numeric font size (`size:N`), replacing any previous `size:*` tag.
pub fn apply_font_size(buffer: &TextBuffer, points: f64) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    apply_font_size_range(buffer, &start, &end, points);
}

/// Applies a font size over an explicit range, keeping leading checklist markers aligned.
pub fn apply_font_size_range(buffer: &TextBuffer, start: &TextIter, end: &TextIter, points: f64) {
    let table = buffer.tag_table();
    let divider_tag = table.lookup("block:divider");
    let tag = ensure_size_tag(&table, points);

    let start_line = start.line();
    let end_line = end.line();
    for line in start_line..=end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            continue;
        };
        if let Some(ref dt) = divider_tag
            && line_start.has_tag(dt)
        {
            continue;
        }
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let seg_start = if line == start_line { *start } else { line_start };
        let seg_end = if line == end_line { *end } else { line_end };
        remove_tags_with_prefix(buffer, &seg_start, &seg_end, "size:");
        buffer.apply_tag(&tag, &seg_start, &seg_end);

        let line_text = buffer.text(&line_start, &line_end, false);
        if line_text.starts_with("☐ ") || line_text.starts_with("☑ ") {
            let mut prefix_end = line_start;
            prefix_end.forward_chars(2);
            remove_tags_with_prefix(buffer, &line_start, &prefix_end, "size:");
            buffer.apply_tag(&tag, &line_start, &prefix_end);
        }
    }
}

/// Applies foreground color (`fg:#RRGGBB`), replacing any previous `fg:*` tag.
pub fn apply_foreground(buffer: &TextBuffer, hex: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, "fg:");
    let tag = ensure_fg_tag(&buffer.tag_table(), hex);
    buffer.apply_tag(&tag, &start, &end);
}

/// Applies highlight color (`bg:#RRGGBB`), replacing any previous `bg:*` tag.
pub fn apply_background(buffer: &TextBuffer, hex: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, "bg:");
    let tag = ensure_bg_tag(&buffer.tag_table(), hex);
    buffer.apply_tag(&tag, &start, &end);
}

/// Removes all tags matching `prefix` from the current selection.
pub fn clear_color(buffer: &TextBuffer, prefix: &str) {
    let Some((start, end)) = buffer.selection_bounds() else {
        return;
    };
    remove_tags_with_prefix(buffer, &start, &end, prefix);
}

/// Applies paragraph alignment to selected lines or the cursor line.
pub fn apply_alignment(buffer: &TextBuffer, align: TextAlign) {
    let (mut start, mut end) = buffer.selection_bounds().unwrap_or_else(|| {
        let iter = buffer.iter_at_offset(buffer.cursor_position());
        (iter, iter)
    });
    start.set_line_offset(0);
    if !end.ends_line() {
        end.forward_to_line_end();
    }

    remove_tags_with_prefix(buffer, &start, &end, "align:");

    let tag_name = match align {
        TextAlign::Left => return,
        TextAlign::Center => "align:center",
        TextAlign::Right => "align:right",
        TextAlign::Justify => "align:justify",
    };

    if let Some(tag) = buffer.tag_table().lookup(tag_name) {
        buffer.apply_tag(&tag, &start, &end);
    }
}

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
fn index_to_alpha(mut n: usize, uppercase: bool) -> String {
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
fn alpha_to_index(s: &str, uppercase: bool) -> Option<usize> {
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
fn any_list_prefix_char_len(text: &str) -> usize {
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
        } else if let Some(after) = strip_numbered_prefix(rest).or_else(|| strip_alpha_prefix(rest)) {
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
                && name.starts_with("size:") {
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
            && let Some(prev_start) = buffer.iter_at_line(start_line - 1) {
                let mut prev_end = prev_start;
                if !prev_end.ends_line() {
                    prev_end.forward_to_line_end();
                }
                let prev_text = buffer.text(&prev_start, &prev_end, false);
                if let Some(dot_pos) = prev_text.find(". ")
                    && let Ok(n) = prev_text[..dot_pos].parse::<usize>() {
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

/// Loads `Block` entries into the `TextBuffer`, preserving inline styles and alignment.
pub fn load_blocks_into_buffer(buffer: &TextBuffer, blocks: &[Block]) {
    buffer.set_text("");
    let table = buffer.tag_table();

    let mut iter = buffer.start_iter();
    let mut num_index = 1usize;
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            buffer.insert(&mut iter, "\n");
        }
        let line_start_offset = iter.offset();

        if !matches!(block, Block::NumberedItem { .. }) {
            num_index = 1;
        }

        match block {
            Block::Paragraph { align, spans } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Heading { level, align, spans } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let h_tag_name = match level {
                    1 => "block:h1",
                    2 => "block:h2",
                    4 => "block:title",
                    5 => "block:subtitle",
                    _ => "block:h3",
                };
                if let Some(tag) = table.lookup(h_tag_name) {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::BulletItem { spans } => {
                insert_marker(buffer, &mut iter, "• ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::NumberedItem { spans } => {
                insert_marker(buffer, &mut iter, &format!("{num_index}. "), spans);
                num_index += 1;
                insert_spans(buffer, &mut iter, spans);
            }
            Block::ChecklistItem { checked, spans } => {
                insert_marker(buffer, &mut iter, if *checked { "☑ " } else { "☐ " }, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Quote { spans } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:quote") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Code { code, .. } => {
                buffer.insert(&mut iter, code);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:code") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Divider => {
                buffer.insert(&mut iter, DIVIDER_TEXT);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:divider") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Image { .. } => {}
        }
    }
}

/// Inserts a list marker using the style of the item's first text span.
fn insert_marker(buffer: &TextBuffer, iter: &mut TextIter, marker: &str, spans: &[Span]) {
    let mut span = spans
        .iter()
        .find(|s| !s.text.is_empty())
        .cloned()
        .unwrap_or_default();
    span.text = marker.to_string();
    insert_spans(buffer, iter, &[span]);
}

fn insert_spans(buffer: &TextBuffer, iter: &mut TextIter, spans: &[Span]) {
    let table = buffer.tag_table();
    for span in spans {
        let start_offset = iter.offset();
        buffer.insert(iter, &span.text);
        let start = buffer.iter_at_offset(start_offset);

        if span.bold
            && let Some(tag) = table.lookup("bold") {
                buffer.apply_tag(&tag, &start, iter);
            }
        if span.italic
            && let Some(tag) = table.lookup("italic") {
                buffer.apply_tag(&tag, &start, iter);
            }
        if span.underline
            && let Some(tag) = table.lookup("underline") {
                buffer.apply_tag(&tag, &start, iter);
            }
        if span.strikethrough
            && let Some(tag) = table.lookup("strikethrough") {
                buffer.apply_tag(&tag, &start, iter);
            }
        if let Some(ref family) = span.font_family {
            let name = format!("font:{family}");
            let tag = if let Some(existing) = table.lookup(&name) {
                existing
            } else {
                let created = gtk4::TextTag::builder()
                    .name(&name)
                    .family(family)
                    .build();
                table.add(&created);
                created
            };
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(size) = span.font_size {
            let tag = ensure_size_tag(&table, size as f64);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref color) = span.color {
            let tag = ensure_fg_tag(&table, color);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref highlight) = span.highlight {
            let tag = ensure_bg_tag(&table, highlight);
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref url) = span.link {
            let tag = ensure_link_tag(&table, url);
            buffer.apply_tag(&tag, &start, iter);
        }
    }
}

fn span_style_from_iter(iter: &TextIter) -> Span {
    let mut span = Span::default();
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "bold" => span.bold = true,
            "italic" => span.italic = true,
            "underline" => span.underline = true,
            "strikethrough" => span.strikethrough = true,
            n if n.starts_with("font:") => {
                span.font_family = Some(n["font:".len()..].to_string());
            }
            n if n.starts_with("size:") => {
                if let Ok(pts) = n["size:".len()..].parse::<u8>() {
                    span.font_size = Some(pts);
                }
            }
            n if n.starts_with("fg:") => {
                span.color = Some(n["fg:".len()..].to_string());
            }
            n if n.starts_with("bg:") => {
                span.highlight = Some(n["bg:".len()..].to_string());
            }
            n if n.starts_with("link:") => {
                span.link = Some(n["link:".len()..].to_string());
            }
            _ => {}
        }
    }
    span
}

fn align_from_iter(iter: &TextIter) -> TextAlign {
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "align:center" => return TextAlign::Center,
            "align:right" => return TextAlign::Right,
            "align:justify" => return TextAlign::Justify,
            _ => {}
        }
    }
    TextAlign::Left
}

fn block_tag_from_iter(iter: &TextIter) -> Option<&'static str> {
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "block:title" => return Some("block:title"),
            "block:subtitle" => return Some("block:subtitle"),
            "block:h1" => return Some("block:h1"),
            "block:h2" => return Some("block:h2"),
            "block:h3" => return Some("block:h3"),
            "block:quote" => return Some("block:quote"),
            "block:code" => return Some("block:code"),
            "block:divider" => return Some("block:divider"),
            _ => {}
        }
    }
    None
}

/// Serializes the `TextBuffer` into `Vec<Block>` using tag-toggle line sweeps.
pub fn save_buffer_to_blocks(buffer: &TextBuffer) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let line_count = buffer.line_count();

    for line in 0..line_count {
        let Some(mut cur) = buffer.iter_at_line(line) else {
            continue;
        };
        let mut line_end = cur;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let block_tag = block_tag_from_iter(&cur);
        if block_tag == Some("block:divider") {
            blocks.push(Block::Divider);
            continue;
        }
        if block_tag == Some("block:code") {
            let line_text = buffer.text(&cur, &line_end, false).to_string();
            if let Some(Block::Code { code, .. }) = blocks.last_mut() {
                code.push('\n');
                code.push_str(&line_text);
            } else {
                blocks.push(Block::Code {
                    language: None,
                    code: line_text,
                });
            }
            continue;
        }

        let align = align_from_iter(&cur);
        let mut spans: Vec<Span> = Vec::new();

        if cur.offset() == line_end.offset() {
            spans.push(Span::default());
        } else {
            while cur.offset() < line_end.offset() {
                let mut next = cur;
                if !next.forward_to_tag_toggle(None::<&TextTag>) || next.offset() > line_end.offset() {
                    next = line_end;
                }
                let text = buffer.text(&cur, &next, false).to_string();
                if !text.is_empty() {
                    let mut seg = span_style_from_iter(&cur);
                    seg.text = text;
                    // Merge adjacent spans with identical styles.
                    if let Some(prev) = spans.last_mut() {
                        if prev.bold == seg.bold
                            && prev.italic == seg.italic
                            && prev.underline == seg.underline
                            && prev.strikethrough == seg.strikethrough
                            && prev.color == seg.color
                            && prev.highlight == seg.highlight
                            && prev.font_size == seg.font_size && prev.font_family == seg.font_family
                            && prev.link == seg.link
                        {
                            prev.text.push_str(&seg.text);
                        } else {
                            spans.push(seg);
                        }
                    } else {
                        spans.push(seg);
                    }
                }
                cur = next;
            }
        }

        match block_tag {
            Some("block:h1") => blocks.push(Block::Heading {
                level: 1,
                align,
                spans,
            }),
            Some("block:h2") => blocks.push(Block::Heading {
                level: 2,
                align,
                spans,
            }),
            Some("block:h3") => blocks.push(Block::Heading {
                level: 3,
                align,
                spans,
            }),
            Some("block:quote") => blocks.push(Block::Quote { spans }),
            _ => {
                // Detect list prefixes on the first span.
                let first_text = spans.first().map(|s| s.text.as_str()).unwrap_or("");
                if let Some(stripped) = first_text.strip_prefix("• ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::BulletItem { spans });
                } else if let Some(stripped) = strip_numbered_prefix(first_text) {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::NumberedItem { spans });
                } else if let Some(stripped) = first_text.strip_prefix("☑ ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::ChecklistItem {
                        checked: true,
                        spans,
                    });
                } else if let Some(stripped) = first_text.strip_prefix("☐ ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::ChecklistItem {
                        checked: false,
                        spans,
                    });
                } else {
                    blocks.push(Block::Paragraph { align, spans });
                }
            }
        }
    }

    blocks
}


/// Extracts the current selection as plain text and rich `Block`s.
pub fn extract_selection_blocks(buffer: &TextBuffer) -> Option<(String, Vec<Block>)> {
    let (start, end) = buffer.selection_bounds()?;
    let plain_text = buffer.text(&start, &end, false).to_string();
    if plain_text.is_empty() {
        return None;
    }

    let mut blocks = Vec::new();
    let mut line = start.line();
    let end_line = end.line();

    while line <= end_line {
        let Some(line_start) = buffer.iter_at_line(line) else {
            break;
        };
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let seg_start = if line == start.line() { start } else { line_start };
        let seg_end = if line == end_line { end } else { line_end };

        let align = align_from_iter(&line_start);
        let mut spans: Vec<Span> = Vec::new();
        let mut cur = seg_start;

        while cur.offset() < seg_end.offset() {
            let mut next = cur;
            if !next.forward_to_tag_toggle(None::<&TextTag>) || next.offset() > seg_end.offset() {
                next = seg_end;
            }
            let text = buffer.text(&cur, &next, false).to_string();
            if !text.is_empty() {
                let mut seg = span_style_from_iter(&cur);
                seg.text = text;
                if let Some(prev) = spans.last_mut() {
                    if prev.bold == seg.bold
                        && prev.italic == seg.italic
                        && prev.underline == seg.underline
                        && prev.strikethrough == seg.strikethrough
                        && prev.color == seg.color
                        && prev.highlight == seg.highlight
                        && prev.font_size == seg.font_size && prev.font_family == seg.font_family
                        && prev.link == seg.link
                    {
                        prev.text.push_str(&seg.text);
                    } else {
                        spans.push(seg);
                    }
                } else {
                    spans.push(seg);
                }
            }
            cur = next;
        }

        if spans.is_empty() {
            spans.push(Span::default());
        }
        blocks.push(Block::Paragraph { align, spans });
        line += 1;
    }

    Some((plain_text, blocks))
}

/// Inserts rich `Block`s at the current cursor position (replacing any active selection).
pub fn insert_blocks_at_cursor(buffer: &TextBuffer, blocks: &[Block]) {
    if blocks.is_empty() {
        return;
    }
    let table = buffer.tag_table();
    buffer.begin_user_action();
    if let Some((mut s, mut e)) = buffer.selection_bounds() {
        buffer.delete(&mut s, &mut e);
    }

    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            buffer.insert(&mut iter, "\n");
        }
        let line_start_offset = iter.offset();
        match block {
            Block::Paragraph { align, spans } | Block::Heading { align, spans, .. } => {
                insert_spans(buffer, &mut iter, spans);
                let line_start = buffer.iter_at_offset(line_start_offset);
                let align_tag = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => table.lookup("align:center"),
                    TextAlign::Right => table.lookup("align:right"),
                    TextAlign::Justify => table.lookup("align:justify"),
                };
                if let Some(tag) = align_tag {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::BulletItem { spans } => {
                insert_marker(buffer, &mut iter, "• ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::NumberedItem { spans } => {
                insert_marker(buffer, &mut iter, "1. ", spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::ChecklistItem { checked, spans } => {
                insert_marker(buffer, &mut iter, if *checked { "☑ " } else { "☐ " }, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Quote { spans } => {
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Code { code, .. } => {
                buffer.insert(&mut iter, code);
            }
            Block::Divider | Block::Image { .. } => {}
        }
    }
    buffer.end_user_action();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_index_roundtrip() {
        assert_eq!(index_to_alpha(1, false), "a");
        assert_eq!(index_to_alpha(26, false), "z");
        assert_eq!(index_to_alpha(27, false), "aa");
        assert_eq!(index_to_alpha(1, true), "A");
        assert_eq!(index_to_alpha(27, true), "AA");

        assert_eq!(alpha_to_index("a", false), Some(1));
        assert_eq!(alpha_to_index("aa", false), Some(27));
        assert_eq!(alpha_to_index("B", true), Some(2));
        assert_eq!(alpha_to_index("a", true), None);
    }

    #[test]
    fn any_list_prefix_strips_stacked_prefixes() {
        assert_eq!(any_list_prefix_char_len("• 1. ☐ Item"), 7);
        assert_eq!(any_list_prefix_char_len("a. B. ☑ Done"), 8);
        assert_eq!(any_list_prefix_char_len("Plain text"), 0);
    }

    #[gtk4::test]
    fn divider_insert_and_delete() {
        let table = TextTagTable::new();
        init_tag_table(&table);
        let buf = TextBuffer::new(Some(&table));

        insert_divider(&buf);
        assert!(is_divider_line(&buf, 0));

        assert!(delete_divider_line(&buf, 0));
        assert!(!is_divider_line(&buf, 0));
    }

    #[gtk4::test]
    fn heading_tags_set_and_clear() {
        let table = TextTagTable::new();
        init_tag_table(&table);
        let buf = TextBuffer::new(Some(&table));
        buf.set_text("Sample heading");

        set_heading_tag(&buf, Some("block:h1"));
        assert_eq!(current_heading_tag(&buf), Some("block:h1"));

        set_heading_tag(&buf, Some("block:h2"));
        assert_eq!(current_heading_tag(&buf), Some("block:h2"));

        set_heading_tag(&buf, None);
        assert_eq!(current_heading_tag(&buf), None);
    }

    #[gtk4::test]
    fn autolink_detects_urls_and_ignores_trailing_punctuation() {
        let table = TextTagTable::new();
        init_tag_table(&table);
        let buf = TextBuffer::new(Some(&table));
        buf.set_text("See https://example.com, and http://rust-lang.org.");

        autolink_buffer(&buf);

        let iter_https = buf.iter_at_offset(5);
        assert_eq!(
            link_at_iter(&iter_https).as_deref(),
            Some("https://example.com")
        );

        let iter_http = buf.iter_at_offset(30);
        assert_eq!(
            link_at_iter(&iter_http).as_deref(),
            Some("http://rust-lang.org")
        );
    }

    #[gtk4::test]
    fn blocks_roundtrip_headings_quote_code_divider() {
        let table = TextTagTable::new();
        init_tag_table(&table);
        let buf = TextBuffer::new(Some(&table));

        let original = vec![
            Block::Heading {
                level: 1,
                align: TextAlign::Left,
                spans: vec![Span { text: "Title".to_string(), ..Default::default() }],
            },
            Block::Quote {
                spans: vec![Span { text: "A quote".to_string(), ..Default::default() }],
            },
            Block::Code {
                language: None,
                code: "let x = 1;".to_string(),
            },
            Block::Divider,
        ];

        load_blocks_into_buffer(&buf, &original);
        let saved = save_buffer_to_blocks(&buf);
        assert_eq!(saved.len(), 4);
        assert!(matches!(saved[0], Block::Heading { level: 1, .. }));
        assert!(matches!(saved[1], Block::Quote { .. }));
        assert!(matches!(saved[2], Block::Code { .. }));
        assert!(matches!(saved[3], Block::Divider));
    }
}
