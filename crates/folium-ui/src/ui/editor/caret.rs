use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;

use crate::buffer_adapter;

/// Scrolls the enclosing `ScrolledWindow` so the caret stays visible with a small margin.
fn scroll_caret_into_view(tv: &gtk4::TextView, buf: &gtk4::TextBuffer) {
    let mut parent = tv.parent();
    let mut scrolled: Option<gtk4::ScrolledWindow> = None;
    while let Some(w) = parent {
        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
            scrolled = Some(sw);
            break;
        }
        parent = w.parent();
    }
    let Some(sw) = scrolled else {
        tv.scroll_mark_onscreen(&buf.get_insert());
        return;
    };

    let (strong, _weak) = tv.cursor_locations(None);
    let (_wx, wy) =
        tv.buffer_to_window_coords(gtk4::TextWindowType::Widget, strong.x(), strong.y());
    let caret_h = (strong.height() as f64).max(16.0);

    let vadj = sw.vadjustment();
    let view_top = vadj.value();
    let page_size = vadj.page_size();
    let view_bottom = view_top + page_size;
    let margin = 24.0;

    if let Some(pt) = tv.compute_point(&sw, &gtk4::graphene::Point::new(0.0, wy as f32)) {
        let caret_top_in_content = view_top + pt.y() as f64;
        let caret_bottom_in_content = caret_top_in_content + caret_h;

        if caret_bottom_in_content + margin > view_bottom {
            let max_val = (vadj.upper() - page_size).max(0.0);
            let target = (caret_bottom_in_content + margin - page_size).clamp(0.0, max_val);
            vadj.set_value(target);
        } else if caret_top_in_content - margin < view_top {
            let target = (caret_top_in_content - margin).max(0.0);
            vadj.set_value(target);
        }
    }
}

/// Installs a custom Cairo-drawn caret on top of `overlay`/`text_view` whose height
/// always tracks `current_font_size` and `zoom_pct` immediately, even before typing.
pub fn install_custom_caret(
    overlay: &gtk4::Overlay,
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    current_font_size: &Rc<RefCell<f64>>,
    zoom_pct: &Rc<RefCell<f64>>,
) -> Rc<dyn Fn()> {
    text_view.set_cursor_visible(false);

    let visible = Rc::new(RefCell::new(true));
    let focused = Rc::new(RefCell::new(text_view.has_focus()));

    let area = gtk4::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .can_target(false)
        .can_focus(false)
        .build();
    overlay.add_overlay(&area);
    overlay.set_clip_overlay(&area, false);

    {
        let tv = text_view.clone();
        let buf = buffer.clone();
        let sz = Rc::clone(current_font_size);
        let zp = Rc::clone(zoom_pct);
        let vis = Rc::clone(&visible);
        area.set_draw_func(move |_, cr, _w, _h| {
            if !tv.is_focus() || !*vis.borrow() || buffer_adapter::table::is_relayouting() {
                return;
            }
            // Hide the custom caret on divider lines (they are non-editable and fixed size).
            let cursor_iter = buf.iter_at_offset(buf.cursor_position());
            if buffer_adapter::is_divider_line(&buf, cursor_iter.line()) {
                return;
            }

            let (strong, _weak) = tv.cursor_locations(None);
            let (wx, wy) =
                tv.buffer_to_window_coords(gtk4::TextWindowType::Widget, strong.x(), strong.y());

            let pts = *sz.borrow();
            let scale = super::zoom::render_scale_for_zoom(*zp.borrow());
            let desired_h = (pts * scale * 1.42).max(12.0);
            let native_h = (strong.height() as f64).max(8.0);

            // Anchor to the character's baseline (~80% down the line box) for uniform alignment
            // across 32pt, 32pt->12pt boundary, and 12pt.
            let baseline_y = wy as f64 + native_h * 0.80;
            let caret_h = desired_h;
            let top_y = (baseline_y - caret_h * 0.80).max(0.0);

            if tv.overwrites() {
                // Insert/overwrite mode: measure the exact width of the next character.
                let mut next_iter = cursor_iter;
                let block_w = if !cursor_iter.ends_line() && next_iter.forward_cursor_position() {
                    let next_loc = tv.iter_location(&next_iter);
                    let measured = (next_loc.x() - strong.x()) as f64;
                    if measured >= 3.0 {
                        measured
                    } else {
                        (pts * scale * 0.52).max(6.0)
                    }
                } else {
                    (pts * scale * 0.52).max(6.0)
                };
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.26);
                cr.rectangle(
                    (wx as f64).round(),
                    top_y.round().max(0.0),
                    block_w.round(),
                    caret_h.round(),
                );
                let _ = cr.fill();
            } else {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                cr.rectangle(
                    (wx as f64).round(),
                    top_y.round().max(0.0),
                    1.5,
                    caret_h.round(),
                );
                let _ = cr.fill();
            }
        });
    }

    let reset_blink: Rc<dyn Fn()> = {
        let vis = Rc::clone(&visible);
        let a = area.clone();
        Rc::new(move || {
            *vis.borrow_mut() = true;
            let a_idle = a.clone();
            gtk4::glib::idle_add_local_once(move || {
                a_idle.queue_draw();
            });
        })
    };

    // Blink every 530ms while focused.
    {
        let vis = Rc::clone(&visible);
        let foc = Rc::clone(&focused);
        let a_weak = area.downgrade();
        gtk4::glib::timeout_add_local(Duration::from_millis(530), move || {
            let Some(a) = a_weak.upgrade() else {
                return gtk4::glib::ControlFlow::Break;
            };
            if *foc.borrow() {
                let mut v = vis.borrow_mut();
                *v = !*v;
                drop(v);
                a.queue_draw();
            }
            gtk4::glib::ControlFlow::Continue
        });
    }

    // Track focus so the caret hides when leaving the editor.
    {
        let focus_ctrl = gtk4::EventControllerFocus::new();
        {
            let rb = Rc::clone(&reset_blink);
            let foc = Rc::clone(&focused);
            focus_ctrl.connect_enter(move |_| {
                *foc.borrow_mut() = true;
                rb();
            });
        }
        {
            let a = area.clone();
            let foc = Rc::clone(&focused);
            focus_ctrl.connect_leave(move |_| {
                *foc.borrow_mut() = false;
                a.queue_draw();
            });
        }
        text_view.add_controller(focus_ctrl);
    }

    // Reset blink on cursor movement and text changes.
    {
        let rb = Rc::clone(&reset_blink);
        buffer.connect_cursor_position_notify(move |_| rb());
    }
    {
        let rb = Rc::clone(&reset_blink);
        let tv = text_view.clone();
        buffer.connect_changed(move |buf| {
            if buffer_adapter::is_loading_buffer() {
                return;
            }
            rb();
            let tv_c = tv.clone();
            let buf_c = buf.clone();
            gtk4::glib::idle_add_local_once(move || {
                if !buffer_adapter::is_loading_buffer() {
                    scroll_caret_into_view(&tv_c, &buf_c);
                }
            });
        });
    }

    // Handle arrow key navigation directly on the buffer to avoid GTK4 error_bell
    // when the native cursor is hidden.
    {
        let key_ctrl = gtk4::EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rb = Rc::clone(&reset_blink);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            if !tv.is_focus() {
                return gtk4::glib::Propagation::Proceed;
            }
            if mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                || mods.contains(gtk4::gdk::ModifierType::ALT_MASK)
            {
                return gtk4::glib::Propagation::Proceed;
            }
            let extend = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let mut iter = buf.iter_at_offset(buf.cursor_position());
            let moved = match key {
                gtk4::gdk::Key::Left => iter.backward_char(),
                gtk4::gdk::Key::Right => iter.forward_char(),
                gtk4::gdk::Key::Up => {
                    let cur_x = tv.iter_location(&iter).x();
                    let line = iter.line();
                    if line > 0 {
                        if let Some(prev_line) = buf.iter_at_line(line - 1) {
                            let y = tv.iter_location(&prev_line).y();
                            if let Some(target) = tv.iter_at_location(cur_x, y) {
                                iter = target;
                                true
                            } else {
                                iter = prev_line;
                                true
                            }
                        } else {
                            false
                        }
                    } else {
                        iter.set_offset(0);
                        buf.cursor_position() != 0
                    }
                }
                gtk4::gdk::Key::Down => {
                    let cur_x = tv.iter_location(&iter).x();
                    let line = iter.line();
                    if line + 1 < buf.line_count() {
                        if let Some(next_line) = buf.iter_at_line(line + 1) {
                            let y = tv.iter_location(&next_line).y();
                            if let Some(target) = tv.iter_at_location(cur_x, y) {
                                iter = target;
                                true
                            } else {
                                iter = next_line;
                                true
                            }
                        } else {
                            false
                        }
                    } else {
                        let end = buf.end_iter();
                        let did_move = iter.offset() != end.offset();
                        iter = end;
                        did_move
                    }
                }
                _ => return gtk4::glib::Propagation::Proceed,
            };

            if moved {
                if extend {
                    buf.move_mark_by_name("insert", &iter);
                } else {
                    buf.place_cursor(&iter);
                }
                scroll_caret_into_view(&tv, &buf);
                rb();
            }
            gtk4::glib::Propagation::Stop
        });
        text_view.add_controller(key_ctrl);
    }

    // Prevent GTK4 from snapping the ScrolledWindow back to offset 0 when
    // the TextView first receives focus after scrolling a newly opened note.
    {
        let focus_ctrl = gtk4::EventControllerFocus::new();
        let tv = text_view.clone();
        focus_ctrl.connect_enter(move |_| {
            let mut p = tv.parent();
            let mut saved = None;
            while let Some(w) = p {
                if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                    saved = Some((sw.clone(), sw.vadjustment().value()));
                    break;
                }
                p = w.parent();
            }
            if let Some((sw, val)) = saved {
                gtk4::glib::idle_add_local_once(move || {
                    let vadj = sw.vadjustment();
                    let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                    vadj.set_value(val.clamp(0.0, max_v));
                });
            }
        });
        text_view.add_controller(focus_ctrl);
    }

    reset_blink
}
