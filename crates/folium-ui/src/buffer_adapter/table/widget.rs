use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use folium_core::{Block, TableCell, TextAlign};
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Grid, Orientation, TextBuffer, TextView};

use super::cell::{make_cell_view, rebuild_grid, wire_cell_nav};
use super::css::ensure_table_css;
use super::layout::{
    apply_table_alignment, fit_cell_width, schedule_fit_width, schedule_table_fit_and_reveal,
};
use super::ops::extract_selected_or_full;
use super::{
    ACTIVE_CELL_BUFFER, ACTIVE_CELL_VIEW, LIVE_TABLES, LiveTable, PENDING_TABLES, anchor_key,
    is_table_anchor, notify_table_changed, tr,
};

/// Attaches interactive table widgets to any `block:table` anchors in `text_view`.
pub fn sync_table_widgets(text_view: &TextView, inner_width: i32) {
    ensure_table_css();
    let buffer = text_view.buffer();
    let tag_table = buffer.tag_table();
    let mut iter = buffer.start_iter();
    loop {
        if let Some(anchor) = iter.child_anchor()
            && is_table_anchor(&iter, &buffer)
        {
            let key = anchor_key(&anchor);
            if anchor.widgets().is_empty() {
                let block = PENDING_TABLES
                    .with(|p| p.borrow_mut().remove(&key))
                    .unwrap_or_else(|| Block::Table {
                        align: TextAlign::Left,
                        has_header: false,
                        rows: vec![
                            vec![TableCell::default(); 3],
                            vec![TableCell::default(); 3],
                            vec![TableCell::default(); 3],
                        ],
                    });
                let (init_align, has_header, init_rows) = match block {
                    Block::Table {
                        align,
                        has_header,
                        rows,
                    } => (align, has_header, rows),
                    _ => continue,
                };

                let outer = GtkBox::builder()
                    .orientation(Orientation::Horizontal)
                    .spacing(4)
                    .margin_top(0)
                    .margin_bottom(0)
                    .build();

                let grid = Grid::builder()
                    .column_spacing(1)
                    .row_spacing(1)
                    .column_homogeneous(false)
                    .row_homogeneous(false)
                    .overflow(gtk4::Overflow::Hidden)
                    .css_classes(["folium-table-grid"])
                    .build();

                let mut live_cells: Vec<Vec<TextBuffer>> = Vec::new();
                for (r, row) in init_rows.iter().enumerate() {
                    let mut buf_row = Vec::new();
                    for (c, cell) in row.iter().enumerate() {
                        let (cbuf, ctv) = make_cell_view(&tag_table, cell);
                        grid.attach(&ctv, c as i32, r as i32, 1, 1);
                        buf_row.push(cbuf);
                    }
                    live_cells.push(buf_row);
                }

                let align_rc = Rc::new(RefCell::new(init_align));
                let cells_rc = Rc::new(RefCell::new(live_cells));
                let iw_rc = Rc::new(RefCell::new(inner_width));

                // Floating 3-dots menu button using native PopoverMenu with stacked submenus
                let menu_model = gtk4::gio::Menu::new();
                let add_sub = gtk4::gio::Menu::new();
                add_sub.append(Some(&tr("table.row")), Some("tbl.add_row"));
                add_sub.append(Some(&tr("table.col")), Some("tbl.add_col"));
                menu_model.append_submenu(Some(&tr("table.add")), &add_sub);

                let rem_sub = gtk4::gio::Menu::new();
                rem_sub.append(Some(&tr("table.row")), Some("tbl.rem_row"));
                rem_sub.append(Some(&tr("table.col")), Some("tbl.rem_col"));
                menu_model.append_submenu(Some(&tr("table.remove")), &rem_sub);

                let align_sub = gtk4::gio::Menu::new();
                align_sub.append(Some(&tr("toolbar.align_left")), Some("tbl.align_left"));
                align_sub.append(Some(&tr("toolbar.align_center")), Some("tbl.align_center"));
                align_sub.append(Some(&tr("toolbar.align_right")), Some("tbl.align_right"));
                align_sub.append(
                    Some(&tr("toolbar.align_justify")),
                    Some("tbl.align_justify"),
                );
                menu_model.append_submenu(Some(&tr("toolbar.align")), &align_sub);
                let clip_sec = gtk4::gio::Menu::new();
                let copy_item = gtk4::gio::MenuItem::new(Some(&tr("table.copy")), Some("tbl.copy"));
                copy_item.set_attribute_value("accel", Some(&"<Control>c".to_variant()));
                clip_sec.append_item(&copy_item);
                let cut_item = gtk4::gio::MenuItem::new(Some(&tr("table.cut")), Some("tbl.cut"));
                cut_item.set_attribute_value("accel", Some(&"<Control>x".to_variant()));
                clip_sec.append_item(&cut_item);
                menu_model.append_section(None, &clip_sec);

                let del_sec = gtk4::gio::Menu::new();
                let del_item =
                    gtk4::gio::MenuItem::new(Some(&tr("table.delete")), Some("tbl.delete"));
                del_item.set_attribute_value("accel", Some(&"Delete".to_variant()));
                del_sec.append_item(&del_item);
                menu_model.append_section(None, &del_sec);

                let menu_pop = gtk4::PopoverMenu::from_model(Some(&menu_model));
                menu_pop.set_autohide(true);
                menu_pop.set_has_arrow(false);
                menu_pop.set_cascade_popdown(false);
                menu_pop.set_offset(0, 2);
                menu_pop.add_css_class("folium-menu");
                menu_pop.set_position(gtk4::PositionType::Bottom);

                let menu_btn = gtk4::Button::builder()
                    .icon_name("view-more-symbolic")
                    .css_classes(["flat", "circular", "folium-table-menu"])
                    .valign(Align::Start)
                    .focus_on_click(false)
                    .can_focus(false)
                    .build();
                menu_pop.set_parent(text_view);
                {
                    let pop_c = menu_pop.clone();
                    let tv_c = text_view.clone();
                    let btn_c = menu_btn.clone();
                    menu_btn.connect_clicked(move |_| {
                        if pop_c.is_visible() {
                            pop_c.popdown();
                        } else {
                            if let Some(bounds) = btn_c.compute_bounds(&tv_c) {
                                let rect = gtk4::gdk::Rectangle::new(
                                    bounds.x() as i32,
                                    bounds.y() as i32,
                                    bounds.width() as i32,
                                    bounds.height() as i32,
                                );
                                pop_c.set_pointing_to(Some(&rect));
                            }
                            pop_c.popup();
                        }
                    });
                }

                let inner = GtkBox::builder()
                    .orientation(Orientation::Horizontal)
                    .spacing(0)
                    .build();
                inner.append(&grid);
                outer.append(&inner);

                // Mount the 3-dot menu button on the editor Overlay so it floats in the
                // right A4 margin without shrinking or altering the table's internal layout.
                if let Some(overlay) = text_view
                    .parent()
                    .and_then(|p| p.downcast::<gtk4::Overlay>().ok())
                {
                    menu_btn.set_halign(Align::Start);
                    menu_btn.set_valign(Align::Start);
                    overlay.add_overlay(&menu_btn);
                    overlay.set_clip_overlay(&menu_btn, false);

                    // Remove the floating button when the table is destroyed or unmapped,
                    // preventing duplicate/orphaned menus in the editor Overlay.
                    {
                        let ov_weak = overlay.downgrade();
                        let btn_weak = menu_btn.downgrade();
                        outer.connect_unmap(move |_| {
                            if let Some(btn) = btn_weak.upgrade() {
                                btn.set_visible(false);
                            }
                        });
                        let ov_weak_d = ov_weak.clone();
                        let btn_weak_d = menu_btn.downgrade();
                        outer.connect_destroy(move |_| {
                            if let (Some(ov), Some(btn)) =
                                (ov_weak_d.upgrade(), btn_weak_d.upgrade())
                            {
                                ov.remove_overlay(&btn);
                            }
                        });
                    }

                    let ov_weak = overlay.downgrade();
                    let grid_weak = grid.downgrade();
                    let btn_weak = menu_btn.downgrade();
                    outer.add_tick_callback(move |_, _| {
                        let (Some(ov), Some(g), Some(btn)) =
                            (ov_weak.upgrade(), grid_weak.upgrade(), btn_weak.upgrade())
                        else {
                            return gtk4::glib::ControlFlow::Break;
                        };
                        if !g.is_mapped() {
                            btn.set_visible(false);
                            return gtk4::glib::ControlFlow::Continue;
                        }
                        if let Some(bounds) = g.compute_bounds(&ov) {
                            let x = (bounds.x() + bounds.width() + 6.0).round().max(0.0) as i32;
                            let y = bounds.y().round().max(0.0) as i32;
                            if btn.margin_start() != x {
                                btn.set_margin_start(x);
                            }
                            if btn.margin_top() != y {
                                btn.set_margin_top(y);
                            }
                            if !btn.is_visible() {
                                btn.set_visible(true);
                            }
                        }
                        gtk4::glib::ControlFlow::Continue
                    });
                }

                let live = LiveTable {
                    selected_cells: Rc::new(RefCell::new(HashSet::new())),
                    anchor_cell: Rc::new(RefCell::new(None)),
                    align: Rc::clone(&align_rc),
                    has_header,
                    cells: Rc::clone(&cells_rc),
                    wrapper: outer.clone(),
                    grid: grid.clone(),
                    inner_width: Rc::clone(&iw_rc),
                };
                apply_table_alignment(&outer, &grid, init_align, inner_width);

                let actions = gtk4::gio::SimpleActionGroup::new();

                for (act_name, target_align) in [
                    ("align_left", TextAlign::Left),
                    ("align_center", TextAlign::Center),
                    ("align_right", TextAlign::Right),
                    ("align_justify", TextAlign::Justify),
                ] {
                    let act = gtk4::gio::SimpleAction::new(act_name, None);
                    let l_clone = live.clone();
                    act.connect_activate(move |_, _| {
                        *l_clone.align.borrow_mut() = target_align;
                        apply_table_alignment(
                            &l_clone.wrapper,
                            &l_clone.grid,
                            target_align,
                            *l_clone.inner_width.borrow(),
                        );
                        notify_table_changed();
                    });
                    actions.add_action(&act);
                }

                let add_row_act = gtk4::gio::SimpleAction::new("add_row", None);
                {
                    let l_clone = live.clone();
                    let tt = tag_table.clone();
                    add_row_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            let cols = rows.first().map(|r| r.len()).unwrap_or(1);
                            let new_row = (0..cols).map(|_| TextBuffer::new(Some(&tt))).collect();
                            rows.push(new_row);
                        }
                        rebuild_grid(&l_clone);
                        notify_table_changed();
                    });
                }
                actions.add_action(&add_row_act);

                let rem_row_act = gtk4::gio::SimpleAction::new("rem_row", None);
                {
                    let l_clone = live.clone();
                    rem_row_act.connect_activate(move |_, _| {
                        let removed = {
                            let mut rows = l_clone.cells.borrow_mut();
                            if rows.len() > 1 {
                                rows.pop();
                                true
                            } else {
                                false
                            }
                        };
                        if removed {
                            rebuild_grid(&l_clone);
                            notify_table_changed();
                        }
                    });
                }
                actions.add_action(&rem_row_act);

                let add_col_act = gtk4::gio::SimpleAction::new("add_col", None);
                {
                    let l_clone = live.clone();
                    let tt = tag_table.clone();
                    add_col_act.connect_activate(move |_, _| {
                        {
                            let mut rows = l_clone.cells.borrow_mut();
                            for r in rows.iter_mut() {
                                r.push(TextBuffer::new(Some(&tt)));
                            }
                        }
                        rebuild_grid(&l_clone);
                        notify_table_changed();
                    });
                }
                actions.add_action(&add_col_act);

                let rem_col_act = gtk4::gio::SimpleAction::new("rem_col", None);
                {
                    let l_clone = live.clone();
                    rem_col_act.connect_activate(move |_, _| {
                        let removed = {
                            let mut rows = l_clone.cells.borrow_mut();
                            let mut did_remove = false;
                            for r in rows.iter_mut() {
                                if r.len() > 1 {
                                    r.pop();
                                    did_remove = true;
                                }
                            }
                            did_remove
                        };
                        if removed {
                            rebuild_grid(&l_clone);
                            notify_table_changed();
                        }
                    });
                }
                actions.add_action(&rem_col_act);

                let copy_act = gtk4::gio::SimpleAction::new("copy", None);
                {
                    let l_clone = live.clone();
                    copy_act.connect_activate(move |_, _| {
                        let (plain, block) = extract_selected_or_full(&l_clone);
                        crate::buffer_adapter::set_shared_rich_clipboard(
                            plain.clone(),
                            vec![block],
                        );
                        if let Some(display) = gtk4::gdk::Display::default() {
                            display.clipboard().set_text(&plain);
                        }
                    });
                }
                actions.add_action(&copy_act);

                let cut_act = gtk4::gio::SimpleAction::new("cut", None);
                {
                    let l_clone = live.clone();
                    let buf_c = buffer.clone();
                    let anchor_c = anchor.clone();
                    cut_act.connect_activate(move |_, _| {
                        let (plain, block) = extract_selected_or_full(&l_clone);
                        crate::buffer_adapter::set_shared_rich_clipboard(
                            plain.clone(),
                            vec![block],
                        );
                        if let Some(display) = gtk4::gdk::Display::default() {
                            display.clipboard().set_text(&plain);
                        }
                        let is_empty_sel = l_clone.selected_cells.borrow().is_empty();
                        if is_empty_sel {
                            ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = None);
                            ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
                            let mut start = buf_c.iter_at_child_anchor(&anchor_c);
                            let mut end = start;
                            end.forward_char();
                            buf_c.delete(&mut start, &mut end);
                        } else {
                            let sel = l_clone.selected_cells.borrow();
                            let rows_buf = l_clone.cells.borrow();
                            for &(r, c) in sel.iter() {
                                if let Some(cell_buf) = rows_buf.get(r).and_then(|row| row.get(c)) {
                                    cell_buf.set_text("");
                                }
                            }
                        }
                    });
                }
                actions.add_action(&cut_act);

                let del_act = gtk4::gio::SimpleAction::new("delete", None);
                {
                    let buf_c = buffer.clone();
                    let anchor_c = anchor.clone();
                    del_act.connect_activate(move |_, _| {
                        ACTIVE_CELL_BUFFER.with(|b| *b.borrow_mut() = None);
                        ACTIVE_CELL_VIEW.with(|v| *v.borrow_mut() = None);
                        let mut start = buf_c.iter_at_child_anchor(&anchor_c);
                        let mut end = start;
                        end.forward_char();
                        buf_c.delete(&mut start, &mut end);
                    });
                }
                actions.add_action(&del_act);

                outer.insert_action_group("tbl", Some(&actions));
                menu_pop.insert_action_group("tbl", Some(&actions));

                LIVE_TABLES.with(|m| {
                    m.borrow_mut().insert(key, live.clone());
                });

                {
                    let cells = live.cells.borrow();
                    for (r, row) in cells.iter().enumerate() {
                        for (c, _buf) in row.iter().enumerate() {
                            if let Some(child) = live.grid.child_at(c as i32, r as i32)
                                && let Ok(tv) = child.downcast::<TextView>()
                            {
                                wire_cell_nav(&tv, &live, r, c);
                            }
                        }
                    }
                }
                // Pre-fit cells before attaching so GtkTextView computes the anchor
                // height accurately on the very first frame (avoids caret jump on first undo).
                {
                    let mut child = grid.first_child();
                    while let Some(node) = child {
                        child = node.next_sibling();
                        if let Ok(cell_tv) = node.downcast::<TextView>() {
                            fit_cell_width(&cell_tv);
                        }
                    }
                }
                text_view.add_child_at_anchor(&outer, &anchor);
                let p = text_view.pixels_below_lines();
                text_view.set_pixels_below_lines(p + 1);
                text_view.set_pixels_below_lines(p);
                text_view.queue_resize();
                schedule_table_fit_and_reveal(&outer, &grid, text_view);
            } else if let Some(live) = LIVE_TABLES.with(|m| m.borrow().get(&key).cloned()) {
                *live.inner_width.borrow_mut() = inner_width;
                apply_table_alignment(&live.wrapper, &live.grid, *live.align.borrow(), inner_width);
                // Zoom changes tag sizes without emitting any buffer signal.
                let mut child = live.grid.first_child();
                while let Some(widget) = child {
                    child = widget.next_sibling();
                    if let Ok(tv) = widget.downcast::<TextView>() {
                        schedule_fit_width(&tv);
                    }
                }
            }
        }
        if !iter.forward_char() {
            break;
        }
    }
}
