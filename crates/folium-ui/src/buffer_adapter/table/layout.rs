use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Grid, TextView};

use folium_core::TextAlign;

pub(super) fn preserve_scroll_value(
    widget: &impl IsA<gtk4::Widget>,
) -> Option<(gtk4::ScrolledWindow, f64)> {
    let mut cur = widget.parent();
    while let Some(w) = cur {
        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
            return Some((sw.clone(), sw.vadjustment().value()));
        }
        cur = w.parent();
    }
    None
}

pub(super) fn restore_scroll_value(saved: Option<(gtk4::ScrolledWindow, f64)>) {
    if let Some((sw, val)) = saved {
        gtk4::glib::idle_add_local_once(move || {
            let vadj = sw.vadjustment();
            let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
            vadj.set_value(val.clamp(0.0, max_v));
        });
    }
}

/// Widest line of the cell in pixels, as GTK lays it out (size, bold, font and zoom).
fn content_width(tv: &TextView) -> i32 {
    let buf = tv.buffer();
    let mut widest = 0;
    for line in 0..buf.line_count() {
        let Some(start) = buf.iter_at_line(line) else {
            continue;
        };
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let width = tv.iter_location(&end).x() - tv.iter_location(&start).x();
        widest = widest.max(width.abs());
    }
    widest
}

pub(super) fn fit_cell_width(tv: &TextView) {
    // Measure unwrapped width first; otherwise WordChar wraps at the current width
    // and prevents the cell from ever growing past 96px.
    tv.set_wrap_mode(gtk4::WrapMode::None);
    let padding = tv.left_margin() + tv.right_margin() + 4;
    let desired = (content_width(tv) + padding).max(96);

    // Clamp the cell width so the table never overflows the A4 page margin (`inner_width`).
    let mut max_cell_w = desired;
    if let Some(grid) = tv.parent().and_then(|p| p.downcast::<Grid>().ok()) {
        let mut my_col = 0;
        let mut col_widths: std::collections::BTreeMap<i32, i32> =
            std::collections::BTreeMap::new();
        let mut child = grid.first_child();
        while let Some(w) = child {
            child = w.next_sibling();
            if let Ok(cell_tv) = w.downcast::<TextView>() {
                let (col, _, _, _) = grid.query_child(&cell_tv);
                if &cell_tv == tv {
                    my_col = col;
                } else {
                    let cw = cell_tv.width_request().max(96);
                    col_widths
                        .entry(col)
                        .and_modify(|v| *v = (*v).max(cw))
                        .or_insert(cw);
                }
            }
        }
        // Find the table wrapper box whose `width_request` holds `inner_width`.
        let mut cur = grid.parent();
        while let Some(node) = cur {
            if let Ok(b) = node.clone().downcast::<GtkBox>()
                && b.width_request() >= 240
            {
                // Reserve space for the 3-dot button, grid borders, column spacing, and hyphenation overhang.
                let grid_overhead = (col_widths.len() as i32) + 4;
                let menu_reserve = 52 + grid_overhead;
                let page_budget = (b.width_request() - menu_reserve).max(96);
                let other_cols: i32 = col_widths
                    .iter()
                    .filter(|(c, _)| **c != my_col)
                    .map(|(_, w)| *w)
                    .sum();
                max_cell_w = (page_budget - other_cols).max(96);
                break;
            }
            cur = node.parent();
        }
    }

    if desired > max_cell_w {
        tv.set_width_request(max_cell_w);
        tv.set_wrap_mode(gtk4::WrapMode::WordChar);
    } else {
        tv.set_width_request(desired);
        tv.set_wrap_mode(gtk4::WrapMode::None);
    }
}

/// Fits the cell width to its text. Waits for the second frame: tag signals fire
/// before the tag is applied, and a zoom font change is only restyled on the next frame.
pub(super) fn schedule_fit_width(tv: &TextView) {
    let frames = std::cell::Cell::new(0);
    tv.add_tick_callback(move |tv, _| {
        frames.set(frames.get() + 1);
        if frames.get() < 2 {
            return gtk4::glib::ControlFlow::Continue;
        }
        fit_cell_width(tv);
        gtk4::glib::ControlFlow::Break
    });
}

thread_local! {
    static RELAYOUT_PENDING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Returns `true` while one or more tables are settling their initial layout frames.
pub fn is_relayouting() -> bool {
    RELAYOUT_PENDING.with(|c| c.get() > 0)
}

/// Coordinates initial table sizing, main TextView relayout, and visibility reveal
/// in a single FrameClock callback so the table and caret settle without racing.
pub(super) fn schedule_table_fit_and_reveal(outer: &GtkBox, grid: &Grid, main_tv: &TextView) {
    RELAYOUT_PENDING.with(|c| c.set(c.get() + 1));
    outer.set_opacity(0.0);
    let frames = std::cell::Cell::new(0);
    let grid_c = grid.clone();
    let tv_relayout = main_tv.clone();
    outer.add_tick_callback(move |w, _| {
        let f = frames.get() + 1;
        frames.set(f);
        if f < 2 {
            return gtk4::glib::ControlFlow::Continue;
        }
        if f == 2 {
            let mut child = grid_c.first_child();
            while let Some(node) = child {
                child = node.next_sibling();
                if let Ok(cell_tv) = node.downcast::<TextView>() {
                    fit_cell_width(&cell_tv);
                }
            }
            return gtk4::glib::ControlFlow::Continue;
        }
        if f == 3 {
            // Run the line-height invalidation one frame AFTER fit_cell_width so GtkTextView
            // sees the final table height when recalculating caret Y below the anchor.
            let p = tv_relayout.pixels_below_lines();
            tv_relayout.set_pixels_below_lines(p + 1);
            tv_relayout.set_pixels_below_lines(p);
            tv_relayout.queue_resize();
            return gtk4::glib::ControlFlow::Continue;
        }
        RELAYOUT_PENDING.with(|c| c.set(c.get().saturating_sub(1)));
        tv_relayout.reset_cursor_blink();
        tv_relayout.queue_draw();
        w.set_opacity(1.0);
        gtk4::glib::ControlFlow::Break
    });
}

pub(super) fn apply_table_alignment(
    wrapper: &GtkBox,
    grid: &Grid,
    align: TextAlign,
    inner_width: i32,
) {
    let width = inner_width.max(240);
    let set_cells_expand = |expand: bool| {
        let mut child = grid.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if widget.is::<TextView>() {
                widget.set_hexpand(expand);
            }
        }
    };
    wrapper.set_width_request(width);
    wrapper.set_halign(Align::Fill);
    wrapper.set_hexpand(true);
    let inner = wrapper.first_child();
    if let Some(ref box_inner) = inner {
        box_inner.set_hexpand(true);
    }
    match align {
        TextAlign::Left => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Start);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Center => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Center);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Right => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::End);
            }
            grid.set_hexpand(false);
            grid.set_halign(Align::Start);
            set_cells_expand(false);
        }
        TextAlign::Justify => {
            if let Some(ref box_inner) = inner {
                box_inner.set_halign(Align::Fill);
            }
            grid.set_hexpand(true);
            grid.set_halign(Align::Fill);
            set_cells_expand(true);
        }
    }
}
