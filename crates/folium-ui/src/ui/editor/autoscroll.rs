use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;

/// Enables edge auto-scrolling and continuous selection extension while dragging text
/// inside the editor's `ScrolledWindow`.
///
/// Uses a `Capture`-phase `EventControllerMotion` + `GestureClick` (instead of relying on
/// `GestureDrag`) so that GTK4's native `TextView` claiming the drag sequence does not
/// cancel auto-scrolling.
pub fn install_selection_autoscroll(
    scroll: &gtk4::ScrolledWindow,
    text_view: &gtk4::TextView,
    buffer: &gtk4::TextBuffer,
) {
    let pressing = Rc::new(Cell::new(false));
    let dragging = Rc::new(Cell::new(false));
    let press_x = Rc::new(Cell::new(0.0_f64));
    let press_y = Rc::new(Cell::new(0.0_f64));
    let pointer_x = Rc::new(Cell::new(0.0_f64));
    let pointer_y = Rc::new(Cell::new(0.0_f64));
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));

    // Track pointer position continuously in Capture phase relative to `scroll`.
    // When dragging quickly across the visible area, GTK4's TextView can skip
    // repainting intermediate lines; queue a redraw only on fast vertical jumps.
    let last_drag_y = Rc::new(Cell::new(0.0_f64));
    let motion = gtk4::EventControllerMotion::new();
    motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let px = Rc::clone(&pointer_x);
        let py = Rc::clone(&pointer_y);
        let pressing_m = Rc::clone(&pressing);
        let dragging_m = Rc::clone(&dragging);
        let press_x_m = Rc::clone(&press_x);
        let press_y_m = Rc::clone(&press_y);
        let last_y_m = Rc::clone(&last_drag_y);
        let tv_wm = text_view.downgrade();
        motion.connect_motion(move |_, x, y| {
            px.set(x);
            py.set(y);
            if pressing_m.get() && !dragging_m.get() {
                let dx = (x - press_x_m.get()).abs();
                let dy = (y - press_y_m.get()).abs();
                if dx > 6.0 || dy > 6.0 {
                    dragging_m.set(true);
                }
            }
            if pressing_m.get()
                && (y - last_y_m.get()).abs() > 12.0
                && let Some(tv) = tv_wm.upgrade()
            {
                tv.queue_draw();
            }
            last_y_m.set(y);
        });
    }
    scroll.add_controller(motion);

    // Track physical left mouse button press/release without claiming the sequence.
    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);

    {
        let pressing_p = Rc::clone(&pressing);
        let dragging_p = Rc::clone(&dragging);
        let press_x_p = Rc::clone(&press_x);
        let press_y_p = Rc::clone(&press_y);
        let timer_p = Rc::clone(&timer);
        let scroll_w = scroll.downgrade();
        let tv_w = text_view.downgrade();
        let buf_w = buffer.downgrade();
        let px_p = Rc::clone(&pointer_x);
        let py_p = Rc::clone(&pointer_y);

        click.connect_pressed(move |_, _n_press, x, y| {
            // Ignore presses directly on the vertical scrollbar strip.
            if let Some(sw) = scroll_w.upgrade() {
                let w = sw.width() as f64;
                if w > 0.0 && x >= w - 16.0 {
                    return;
                }
            }

            pressing_p.set(true);
            dragging_p.set(false);
            press_x_p.set(x);
            press_y_p.set(y);
            px_p.set(x);
            py_p.set(y);

            if timer_p.borrow().is_some() {
                return;
            }

            let dragging_t = Rc::clone(&dragging_p);
            let scroll_wt = scroll_w.clone();
            let tv_wt = tv_w.clone();
            let buf_wt = buf_w.clone();
            let px_t = Rc::clone(&px_p);
            let py_t = Rc::clone(&py_p);
            let timer_t = Rc::clone(&timer_p);

            let id = glib::timeout_add_local(Duration::from_millis(16), move || {
                if !dragging_t.get() {
                    return glib::ControlFlow::Continue;
                }

                let Some(scroll_t) = scroll_wt.upgrade() else {
                    timer_t.borrow_mut().take();
                    return glib::ControlFlow::Break;
                };

                let h = scroll_t.height() as f64;
                if h <= 0.0 {
                    return glib::ControlFlow::Continue;
                }
                let y = py_t.get();
                let edge = 48.0;

                let delta = if y < edge {
                    let factor = ((edge - y) / edge).clamp(0.2, 2.5);
                    -16.0 * factor
                } else if y > h - edge {
                    let factor = ((y - (h - edge)) / edge).clamp(0.2, 2.5);
                    16.0 * factor
                } else {
                    return glib::ControlFlow::Continue;
                };

                let vadj = scroll_t.vadjustment();
                let max_val = (vadj.upper() - vadj.page_size()).max(vadj.lower());
                let next_val = (vadj.value() + delta).clamp(vadj.lower(), max_val);
                if (next_val - vadj.value()).abs() > 0.1 {
                    vadj.set_value(next_val);
                    scroll_t.queue_draw();

                    // Extend selection on the next idle tick after the adjustment settles,
                    // falling back to line_at_y when the pointer lands between lines.
                    let clamped_y = y.clamp(4.0, (h - 4.0).max(4.0));
                    let x = px_t.get();
                    let sw_i = scroll_wt.clone();
                    let tv_i = tv_wt.clone();
                    let buf_i = buf_wt.clone();
                    let drag_i = Rc::clone(&dragging_t);
                    glib::idle_add_local_once(move || {
                        if !drag_i.get() {
                            return;
                        }
                        let (Some(sw), Some(tv), Some(buf)) =
                            (sw_i.upgrade(), tv_i.upgrade(), buf_i.upgrade())
                        else {
                            return;
                        };
                        if let Some(pt) = sw.compute_point(
                            &tv,
                            &gtk4::graphene::Point::new(x as f32, clamped_y as f32),
                        ) {
                            let (bx, by) = tv.window_to_buffer_coords(
                                gtk4::TextWindowType::Widget,
                                pt.x() as i32,
                                pt.y() as i32,
                            );
                            let iter = tv
                                .iter_at_location(bx, by)
                                .unwrap_or_else(|| tv.line_at_y(by).0);
                            let mark = buf.get_insert();
                            buf.move_mark(&mark, &iter);
                            tv.queue_draw();
                            sw.queue_draw();
                        }
                    });
                }

                glib::ControlFlow::Continue
            });
            *timer_p.borrow_mut() = Some(id);
        });
    }

    let stop_scroll: Rc<dyn Fn()> = {
        let pressing_s = Rc::clone(&pressing);
        let dragging_s = Rc::clone(&dragging);
        let timer_s = Rc::clone(&timer);
        Rc::new(move || {
            pressing_s.set(false);
            dragging_s.set(false);
            if let Some(id) = timer_s.borrow_mut().take() {
                id.remove();
            }
        })
    };

    {
        let stop = Rc::clone(&stop_scroll);
        click.connect_released(move |_, _, _, _| stop());
    }
    {
        let stop = Rc::clone(&stop_scroll);
        click.connect_cancel(move |_, _| stop());
    }

    scroll.add_controller(click);
}
