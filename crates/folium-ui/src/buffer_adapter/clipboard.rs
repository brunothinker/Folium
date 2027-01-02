use folium_core::{Block, Span, TextAlign};
use gtk4::prelude::*;
use gtk4::{TextBuffer, TextTag};

use super::serialize::{
    align_from_iter, block_tag_from_iter, insert_marker, insert_spans, span_style_from_iter,
};
use super::table;

thread_local! {
    static SHARED_RICH_CLIPBOARD: std::cell::RefCell<Option<(String, Vec<Block>)>> =
        const { std::cell::RefCell::new(None) };
}

pub fn set_shared_rich_clipboard(plain: String, blocks: Vec<Block>) {
    SHARED_RICH_CLIPBOARD.with(|c| *c.borrow_mut() = Some((plain, blocks)));
}

pub fn get_shared_rich_clipboard(expected_plain: &str) -> Option<Vec<Block>> {
    SHARED_RICH_CLIPBOARD.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(p, _)| p == expected_plain)
            .map(|(_, b)| b.clone())
    })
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
        let btag = block_tag_from_iter(&line_start);
        if btag == Some("block:table") {
            if let Some(anchor) = line_start.child_anchor()
                && let Some(tb) = table::save_table_at_anchor(&anchor)
            {
                blocks.push(tb);
            }
            line += 1;
            continue;
        }
        if btag == Some(super::code_block::CODE_TAG) {
            if let Some(anchor) = line_start.child_anchor()
                && let Some(cb) = super::code_block::save_code_at_anchor(&anchor)
            {
                blocks.push(cb);
            }
            line += 1;
            continue;
        }
        if btag == Some("block:divider") {
            blocks.push(Block::Divider);
            line += 1;
            continue;
        }
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }

        let seg_start = if line == start.line() {
            start
        } else {
            line_start
        };
        let seg_end = if line == end_line { end } else { line_end };

        let align = align_from_iter(&line_start);
        let mut spans: Vec<Span> = Vec::new();
        let mut cur = seg_start;

        while cur.offset() < seg_end.offset() {
            let mut next = cur;
            if !next.forward_to_tag_toggle(None::<&TextTag>) || next.offset() > seg_end.offset() {
                next = seg_end;
            }
            let text = buffer.text(&cur, &next, true).to_string();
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
    insert_blocks_at_cursor_with_spacing(buffer, blocks, false);
}

/// Inserts rich `Block`s at the current cursor position, optionally adding blank lines
/// between distinct blocks (used for external Markdown pastes).
pub fn insert_blocks_at_cursor_with_spacing(
    buffer: &TextBuffer,
    blocks: &[Block],
    blank_lines_between_blocks: bool,
) {
    if blocks.is_empty() {
        return;
    }
    let table = buffer.tag_table();
    buffer.begin_user_action();
    if let Some((mut s, mut e)) = buffer.selection_bounds() {
        buffer.delete(&mut s, &mut e);
    }

    let mut iter = buffer.iter_at_offset(buffer.cursor_position());
    let mut numbered_idx: usize = 0;
    for (idx, block) in blocks.iter().enumerate() {
        if !matches!(block, Block::NumberedItem { .. }) {
            numbered_idx = 0;
        }
        if idx > 0 {
            let prev = &blocks[idx - 1];
            let same_list = matches!(
                (prev, block),
                (Block::BulletItem { .. }, Block::BulletItem { .. })
                    | (Block::NumberedItem { .. }, Block::NumberedItem { .. })
                    | (Block::ChecklistItem { .. }, Block::ChecklistItem { .. })
            );
            let is_divider_edge = matches!(prev, Block::Divider) || matches!(block, Block::Divider);
            if !blank_lines_between_blocks || same_list || is_divider_edge {
                buffer.insert(&mut iter, "\n");
            } else {
                buffer.insert(&mut iter, "\n\n");
            }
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
                numbered_idx += 1;
                let prefix = format!("{numbered_idx}. ");
                insert_marker(buffer, &mut iter, &prefix, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::ChecklistItem { checked, spans } => {
                insert_marker(buffer, &mut iter, if *checked { "☑ " } else { "☐ " }, spans);
                insert_spans(buffer, &mut iter, spans);
            }
            Block::Quote { spans } => {
                insert_spans(buffer, &mut iter, spans);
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
            Block::Table { .. } => {
                let start_off = iter.offset();
                let anchor = buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:table") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
                table::register_table_block(&anchor, block.clone());
            }
            Block::Divider => {
                let start_off = iter.offset();
                buffer.create_child_anchor(&mut iter);
                if let Some(tag) = table.lookup("block:divider") {
                    let start = buffer.iter_at_offset(start_off);
                    buffer.apply_tag(&tag, &start, &iter);
                }
            }
            Block::Image { .. } => {}
        }
    }
    buffer.end_user_action();
}
