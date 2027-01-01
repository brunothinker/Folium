use folium_core::{Block, Span, TextAlign};
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextIter, TextTag};

use super::format::{ensure_bg_tag, ensure_fg_tag, ensure_size_tag};
use super::links_dividers::ensure_link_tag;
use super::lists::sync_list_tab_indent_on_line;
use super::{IS_LOADING_BUFFER, table};

fn block_line_count(block: &Block) -> i32 {
    match block {
        Block::Code { code, .. } => code.lines().count().max(1) as i32,
        Block::Image { .. } => 0,
        _ => 1,
    }
}

/// Incrementally patches `buffer` from `current` to `target` without destroying unchanged
/// table widgets. Falls back to `load_blocks_into_buffer` for structural table changes.
pub fn patch_buffer_blocks(buffer: &TextBuffer, current: &[Block], target: &[Block]) {
    let mut prefix = 0usize;
    while prefix < current.len() && prefix < target.len() && current[prefix] == target[prefix] {
        prefix += 1;
    }
    if prefix == current.len() && current.len() == target.len() {
        return;
    }

    let mut suffix = 0usize;
    while suffix < current.len() - prefix
        && suffix < target.len() - prefix
        && current[current.len() - 1 - suffix] == target[target.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_mid = &current[prefix..current.len() - suffix];
    let new_mid = &target[prefix..target.len() - suffix];

    // Fast path 1: single table edited in place with identical dimensions.
    if old_mid.len() == 1
        && new_mid.len() == 1
        && matches!(old_mid[0], Block::Table { .. })
        && matches!(new_mid[0], Block::Table { .. })
    {
        let start_line: i32 = current[..prefix].iter().map(block_line_count).sum();
        if let Some(iter) = buffer.iter_at_line(start_line)
            && let Some(anchor) = iter.child_anchor()
            && table::patch_table_cells_in_place(&anchor, &old_mid[0], &new_mid[0])
        {
            return;
        }
    }

    // Fast path 2: no tables touched in the changed range; replace only the changed text lines.
    let touches_table = old_mid
        .iter()
        .chain(new_mid.iter())
        .any(|b| matches!(b, Block::Table { .. }));
    if !touches_table && !old_mid.is_empty() && !new_mid.is_empty() {
        let start_line: i32 = current[..prefix].iter().map(block_line_count).sum();
        let old_lines: i32 = old_mid.iter().map(block_line_count).sum();
        let end_line = start_line + old_lines;

        IS_LOADING_BUFFER.with(|c| c.set(true));
        if let Some(mut s) = buffer.iter_at_line(start_line) {
            let mut e = buffer
                .iter_at_line(end_line)
                .unwrap_or_else(|| buffer.end_iter());
            let had_trailing_nl =
                e.offset() < buffer.end_iter().offset() || (end_line < buffer.line_count());
            if had_trailing_nl {
                e.backward_char();
            }
            buffer.delete(&mut s, &mut e);

            let table = buffer.tag_table();
            let mut iter = s;
            let mut num_index = 1usize;
            for (idx, block) in new_mid.iter().enumerate() {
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
                    Block::BulletItem { spans } => {
                        insert_marker(buffer, &mut iter, "• ", spans);
                        insert_spans(buffer, &mut iter, spans);
                    }
                    Block::NumberedItem { spans } => {
                        let marker = format!("{num_index}. ");
                        num_index += 1;
                        insert_marker(buffer, &mut iter, &marker, spans);
                        insert_spans(buffer, &mut iter, spans);
                    }
                    Block::ChecklistItem { checked, spans } => {
                        let marker = if *checked { "☑ " } else { "☐ " };
                        insert_marker(buffer, &mut iter, marker, spans);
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
                    _ => {}
                }
            }
            for line in start_line..start_line + new_mid.iter().map(block_line_count).sum::<i32>() {
                sync_list_tab_indent_on_line(buffer, line);
            }
            IS_LOADING_BUFFER.with(|c| c.set(false));
            return;
        }
        IS_LOADING_BUFFER.with(|c| c.set(false));
    }

    // Fallback: structural change (inserted/deleted/resized table).
    load_blocks_into_buffer(buffer, target);
}

/// Loads `Block` entries into the `TextBuffer`, preserving inline styles and alignment.
pub fn load_blocks_into_buffer(buffer: &TextBuffer, blocks: &[Block]) {
    IS_LOADING_BUFFER.with(|c| c.set(true));
    table::clear_active_table_state();
    let start_pos = buffer.start_iter();
    buffer.place_cursor(&start_pos);
    let mut s = buffer.start_iter();
    let mut e = buffer.end_iter();
    buffer.delete(&mut s, &mut e);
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
            // Headings from older notes become bold text with an equivalent size.
            Block::Heading {
                level,
                align,
                spans,
            } => {
                let size = match level {
                    1 => 24,
                    2 => 19,
                    _ => 15,
                };
                let mut spans = spans.clone();
                for span in &mut spans {
                    span.bold = true;
                    span.font_size.get_or_insert(size);
                }
                insert_spans(buffer, &mut iter, &spans);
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
            Block::Code { .. } => {
                super::code_block::ensure_tag(buffer);
                let start_off = iter.offset();
                let anchor = buffer.create_child_anchor(&mut iter);
                if let Some(tag) = buffer.tag_table().lookup(super::code_block::CODE_TAG) {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                super::code_block::register_code_block(&anchor, block.clone());
            }
            Block::Divider => {
                let _anchor = buffer.create_child_anchor(&mut iter);
                let line_start = buffer.iter_at_offset(line_start_offset);
                if let Some(tag) = table.lookup("block:divider") {
                    buffer.apply_tag(&tag, &line_start, &iter);
                }
            }
            Block::Table { .. } => {
                let start_off = iter.offset();
                let anchor = buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:table") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                table::register_table_block(&anchor, block.clone());
            }
            Block::Image { .. } => {}
        }
    }
    for line in 0..buffer.line_count() {
        sync_list_tab_indent_on_line(buffer, line);
    }
    IS_LOADING_BUFFER.with(|c| c.set(false));
}

/// Inserts a list marker using the style of the item's first text span.
pub(super) fn insert_marker(
    buffer: &TextBuffer,
    iter: &mut TextIter,
    marker: &str,
    spans: &[Span],
) {
    let mut span = spans
        .iter()
        .find(|s| !s.text.is_empty())
        .cloned()
        .unwrap_or_default();
    span.text = marker.to_string();
    insert_spans(buffer, iter, &[span]);
}

pub(super) fn insert_spans(buffer: &TextBuffer, iter: &mut TextIter, spans: &[Span]) {
    let table = buffer.tag_table();
    for span in spans {
        let start_offset = iter.offset();
        buffer.insert(iter, &span.text);
        let start = buffer.iter_at_offset(start_offset);

        if span.bold
            && let Some(tag) = table.lookup("bold")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.italic
            && let Some(tag) = table.lookup("italic")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.underline
            && let Some(tag) = table.lookup("underline")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if span.strikethrough
            && let Some(tag) = table.lookup("strikethrough")
        {
            buffer.apply_tag(&tag, &start, iter);
        }
        if let Some(ref family) = span.font_family {
            let name = format!("font:{family}");
            let tag = if let Some(existing) = table.lookup(&name) {
                existing
            } else {
                let created = gtk4::TextTag::builder().name(&name).family(family).build();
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

pub(super) fn span_style_from_iter(iter: &TextIter) -> Span {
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

pub(super) fn align_from_iter(iter: &TextIter) -> TextAlign {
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

pub(super) fn block_tag_from_iter(iter: &TextIter) -> Option<&'static str> {
    for tag in iter.tags() {
        let Some(name) = tag.name() else {
            continue;
        };
        match name.as_str() {
            "block:quote" => return Some("block:quote"),
            "block:divider" => return Some("block:divider"),
            "block:table" => return Some("block:table"),
            super::code_block::CODE_TAG => return Some(super::code_block::CODE_TAG),
            _ => {}
        }
    }
    None
}

/// Serializes the `TextBuffer` into `Vec<Block>`, returning `Err(line)` if a
/// `block:table` line fails to resolve to a live or pending table block.
pub fn try_save_buffer_to_blocks(buffer: &TextBuffer) -> Result<Vec<Block>, i32> {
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
        if block_tag == Some(super::code_block::CODE_TAG) {
            if let Some(line_iter) = buffer.iter_at_line(line)
                && let Some(anchor) = line_iter.child_anchor()
                && let Some(cb) = super::code_block::save_code_at_anchor(&anchor)
            {
                blocks.push(cb);
                continue;
            }
            continue;
        }
        if block_tag == Some("block:table") {
            if let Some(line_iter) = buffer.iter_at_line(line)
                && let Some(anchor) = line_iter.child_anchor()
                && let Some(tb) = table::save_table_at_anchor(&anchor)
            {
                blocks.push(tb);
                continue;
            }
            return Err(line);
        }
        if block_tag == Some("block:code") {
            let line_text = buffer.text(&cur, &line_end, true).to_string();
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
                if !next.forward_to_tag_toggle(None::<&TextTag>)
                    || next.offset() > line_end.offset()
                {
                    next = line_end;
                }
                let text = buffer.text(&cur, &next, true).to_string();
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
                            && prev.font_size == seg.font_size
                            && prev.font_family == seg.font_family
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
            Some("block:quote") => blocks.push(Block::Quote { spans }),
            _ => {
                // Detect list prefixes on the first span.
                let first_text = spans.first().map(|s| s.text.as_str()).unwrap_or("");
                // Only a number that continues the sequence is a list item: the number
                // itself is not stored and is regenerated from 1 on load.
                let position = blocks
                    .iter()
                    .rev()
                    .take_while(|b| matches!(b, Block::NumberedItem { .. }))
                    .count();
                let marker = format!("{}. ", position + 1);
                if let Some(stripped) = first_text.strip_prefix("• ") {
                    spans[0].text = stripped.to_string();
                    blocks.push(Block::BulletItem { spans });
                } else if let Some(stripped) = first_text.strip_prefix(&marker) {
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

    Ok(blocks)
}

/// Serializes the `TextBuffer` into `Vec<Block>` using tag-toggle line sweeps.
/// Logs an error if a `block:table` anchor cannot be resolved.
pub fn save_buffer_to_blocks(buffer: &TextBuffer) -> Vec<Block> {
    match try_save_buffer_to_blocks(buffer) {
        Ok(blocks) => blocks,
        Err(line) => {
            eprintln!("Failed to resolve block:table anchor at line {line}");
            Vec::new()
        }
    }
}
