use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter, TextTag, TextTagTable};

use super::format::remove_tags_with_prefix;
use super::table;

pub(super) fn ensure_link_tag(table: &TextTagTable, url: &str) -> TextTag {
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
        remove_tags_with_prefix(buffer, &line_start, &line_end, "link:");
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

/// Returns true if the given line has the `block:divider` tag.
pub fn is_divider_line(buffer: &TextBuffer, line: i32) -> bool {
    let Some(iter) = buffer.iter_at_line(line) else {
        return false;
    };
    let tt = buffer.tag_table();
    let is_div = tt.lookup("block:divider").is_some_and(|t| iter.has_tag(&t));
    let is_tbl = tt.lookup("block:table").is_some_and(|t| iter.has_tag(&t));
    is_div || is_tbl
}

/// Returns true if the given line has the `block:table` tag.
pub fn is_table_line(buffer: &TextBuffer, line: i32) -> bool {
    let Some(iter) = buffer.iter_at_line(line) else {
        return false;
    };
    buffer
        .tag_table()
        .lookup("block:table")
        .is_some_and(|t| iter.has_tag(&t))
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
    if let Some(tt) = buffer.tag_table().lookup("block:table") {
        buffer.remove_tag(&tt, &start, &end);
    }
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    buffer.end_user_action();
    true
}

/// Inserts a divider block at the current cursor position using a `TextChildAnchor`.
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
    let _anchor = buffer.create_child_anchor(&mut iter);
    let start = buffer.iter_at_offset(start_off);
    buffer.apply_tag(&tag, &start, &iter);
    buffer.insert(&mut iter, "\n");
    buffer.end_user_action();
}

/// Attaches a `gtk4::Separator` to every divider anchor in `buffer` that lacks one,
/// and sizes all divider separators to `inner_width` (between left and right margins).
pub fn sync_divider_widgets(text_view: &gtk4::TextView, inner_width: i32) {
    let buffer = text_view.buffer();
    let width = inner_width.max(1);
    let mut iter = buffer.start_iter();
    loop {
        if let Some(anchor) = iter.child_anchor() {
            if table::is_table_anchor(&iter, &buffer)
                || super::code_block::is_code_anchor(&iter, &buffer)
            {
                if !iter.forward_char() {
                    break;
                }
                continue;
            }
            let existing = anchor.widgets();
            if existing.is_empty() {
                let sep = gtk4::Separator::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .width_request(width)
                    .valign(gtk4::Align::Center)
                    .margin_top(6)
                    .margin_bottom(6)
                    .can_focus(false)
                    .build();
                text_view.add_child_at_anchor(&sep, &anchor);
            } else {
                for w in existing {
                    w.set_width_request(width);
                }
            }
        }
        if !iter.forward_char() {
            break;
        }
    }
    table::sync_table_widgets(text_view, inner_width);
    super::code_block::sync_code_widgets(text_view, inner_width);
}
