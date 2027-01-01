use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;

use crate::buffer_adapter;
use crate::i18n::I18n;
use crate::state::{AppState, now_unix};
use crate::ui::editor::EditorView;

#[allow(clippy::too_many_arguments)]
pub(super) fn wire_tabs_title_and_save(
    state: &Rc<RefCell<AppState>>,
    editor: &EditorView,
    stack: &gtk4::Stack,
    content_stack: &gtk4::Stack,
    refresh_lists_impl: &Rc<dyn Fn()>,
    i18n: &Rc<I18n>,
    window: &adw::ApplicationWindow,
) {
    let state = Rc::clone(state);
    let stack = stack.clone();
    let content_stack = content_stack.clone();
    let refresh_lists_impl = Rc::clone(refresh_lists_impl);
    let i18n = Rc::clone(i18n);
    let window = window.clone();
    let editor_title_entry = editor.title_entry.clone();
    let editor_buffer = editor.buffer.clone();
    let refresh = Rc::clone(&refresh_lists_impl);
    let window_s = window.clone();

    // Rebuild the HeaderBar open-note tabs whenever notes are opened, switched, renamed, or closed.
    let rebuild_tabs: crate::state::RefreshCallback = Rc::new(RefCell::new(None));
    {
        let tabs_bar = editor.tabs_bar.clone();
        let cards_root = editor.cards_rail.root.clone();
        let cards_list = editor.cards_rail.list_box.clone();
        let cards_active_stats = editor.cards_rail.active_stats.clone();
        let i18n_t = Rc::clone(&i18n);
        let state_t = Rc::clone(&state);

        type NoteStatsCache = Rc<RefCell<std::collections::HashMap<String, (usize, usize, i64)>>>;
        let stats_cache: NoteStatsCache = Rc::new(RefCell::new(std::collections::HashMap::new()));

        let switch_to_note: Rc<dyn Fn(String)> = {
            let st_sw = Rc::clone(&state);
            let sb_sw = editor.save_btn.clone();
            let te_sw = editor.title_entry.clone();
            let buf_sw = editor.buffer.clone();
            let stk_sw = stack.clone();
            let cstk_sw = content_stack.clone();
            let ref_sw = Rc::clone(&refresh_lists_impl);
            let reb_sw = Rc::clone(&rebuild_tabs);
            let cache_sw = Rc::clone(&stats_cache);
            Rc::new(move |nid: String| {
                let already_active = st_sw.borrow().active_note.as_ref().map(|n| n.id.as_str())
                    == Some(nid.as_str());
                if already_active {
                    return;
                }
                let prev_id = st_sw.borrow().active_note.as_ref().map(|n| n.id.clone());
                sb_sw.emit_clicked();
                if let Some(pid) = prev_id {
                    cache_sw.borrow_mut().remove(&pid);
                }
                let loaded = st_sw
                    .borrow()
                    .vault
                    .as_ref()
                    .and_then(|v| v.load_note(&nid).ok());
                if let Some(note) = loaded {
                    st_sw.borrow_mut().active_note = Some(note.clone());
                    te_sw.set_text(&note.title);
                    crate::buffer_adapter::load_blocks_into_buffer(&buf_sw, &note.blocks);
                    stk_sw.set_visible_child_name("editor");
                    cstk_sw.set_visible_child_name("editor");
                    ref_sw();
                    if let Some(ref rf) = *reb_sw.borrow() {
                        rf();
                    }
                }
            })
        };

        let close_note: Rc<dyn Fn(String)> = {
            let st_c = Rc::clone(&state);
            let sb_c = editor.save_btn.clone();
            let te_c = editor.title_entry.clone();
            let buf_c = editor.buffer.clone();
            let cstk_c = content_stack.clone();
            let ref_c = Rc::clone(&refresh_lists_impl);
            let reb_c = Rc::clone(&rebuild_tabs);
            let cache_c = Rc::clone(&stats_cache);
            Rc::new(move |nid_c: String| {
                let was_active = st_c.borrow().active_note.as_ref().map(|n| n.id.as_str())
                    == Some(nid_c.as_str());
                if was_active {
                    sb_c.emit_clicked();
                }
                cache_c.borrow_mut().remove(&nid_c);
                let next_id = {
                    let mut st = st_c.borrow_mut();
                    st.open_notes.retain(|(id, _)| id != &nid_c);
                    if was_active {
                        st.active_note = None;
                        st.open_notes.last().map(|(id, _)| id.clone())
                    } else {
                        None
                    }
                };
                if was_active {
                    if let Some(next) = next_id {
                        let loaded = st_c
                            .borrow()
                            .vault
                            .as_ref()
                            .and_then(|v| v.load_note(&next).ok());
                        if let Some(note) = loaded {
                            st_c.borrow_mut().active_note = Some(note.clone());
                            te_c.set_text(&note.title);
                            crate::buffer_adapter::load_blocks_into_buffer(&buf_c, &note.blocks);
                        }
                    } else {
                        te_c.set_text("");
                        buf_c.set_text("");
                        cstk_c.set_visible_child_name("welcome");
                    }
                    ref_c();
                }
                if let Some(ref rf) = *reb_c.borrow() {
                    rf();
                }
            })
        };

        *editor.cards_switch_cb.borrow_mut() = Some(Rc::clone(&switch_to_note));

        let switch_t = Rc::clone(&switch_to_note);
        let close_t = Rc::clone(&close_note);
        let cache_t = Rc::clone(&stats_cache);

        // Single vertical-only GestureDrag on cards_list so reordering children never shifts offset_y
        {
            let drag = gtk4::GestureDrag::new();
            let drag_card: Rc<RefCell<Option<gtk4::Widget>>> = Rc::new(RefCell::new(None));
            let drag_start_y: Rc<Cell<f64>> = Rc::new(Cell::new(0.0));
            let drag_cur_idx: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
            let drag_active: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            let drag_moved: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            let list_ref = editor.cards_rail.list_box.clone();
            let st_drag = Rc::clone(&state);
            let reb_drag = Rc::clone(&rebuild_tabs);

            {
                let d_card = Rc::clone(&drag_card);
                let d_sy = Rc::clone(&drag_start_y);
                let d_idx = Rc::clone(&drag_cur_idx);
                let d_active = Rc::clone(&drag_active);
                let d_moved = Rc::clone(&drag_moved);
                let list_b = list_ref.clone();
                drag.connect_drag_begin(move |_, start_x, start_y| {
                    d_sy.set(start_y);
                    d_active.set(false);
                    d_moved.set(false);
                    d_card.borrow_mut().take();
                    d_idx.set(None);

                    let mut idx = 0usize;
                    let mut child = list_b.first_child();
                    while let Some(w) = child {
                        let next = w.next_sibling();
                        if let Some(bounds) = w.compute_bounds(&list_b)
                            && bounds.contains_point(&gtk4::graphene::Point::new(
                                start_x as f32,
                                start_y as f32,
                            ))
                        {
                            *d_card.borrow_mut() = Some(w);
                            d_idx.set(Some(idx));
                            break;
                        }
                        idx += 1;
                        child = next;
                    }
                });
            }

            {
                let d_card = Rc::clone(&drag_card);
                let d_sy = Rc::clone(&drag_start_y);
                let d_idx = Rc::clone(&drag_cur_idx);
                let d_active = Rc::clone(&drag_active);
                let d_moved = Rc::clone(&drag_moved);
                let list_u = list_ref.clone();
                let st_u = Rc::clone(&st_drag);
                drag.connect_drag_update(move |_, _, offset_y| {
                    let Some(card_u) = d_card.borrow().clone() else {
                        return;
                    };
                    let Some(cur) = d_idx.get() else {
                        return;
                    };

                    if !d_active.get() {
                        if offset_y.abs() <= 6.0 {
                            return;
                        }
                        d_active.set(true);
                        card_u.add_css_class("folium-note-card-dragging");
                        list_u.add_css_class("folium-note-cards-rail-dragging");
                    }

                    let cur_y = (d_sy.get() + offset_y) as f32;

                    // Compute target slot from the vertical midpoints of all children in cards_list
                    let mut target = 0usize;
                    let mut child = list_u.first_child();
                    while let Some(w) = child {
                        let next = w.next_sibling();
                        if w != card_u
                            && let Some(bounds) = w.compute_bounds(&list_u)
                        {
                            let mid_y = bounds.y() + bounds.height() * 0.5;
                            if cur_y > mid_y {
                                target += 1;
                            }
                        }
                        child = next;
                    }

                    let len = st_u.borrow().open_notes.len();
                    let target = target.min(len.saturating_sub(1));
                    if target == cur {
                        return;
                    }

                    d_moved.set(true);
                    {
                        let mut st = st_u.borrow_mut();
                        let item = st.open_notes.remove(cur);
                        st.open_notes.insert(target, item);
                    }
                    if target == 0 {
                        list_u.reorder_child_after(&card_u, gtk4::Widget::NONE);
                    } else {
                        let mut sibling = list_u.first_child();
                        let mut seen = 0usize;
                        let want = target.saturating_sub(1);
                        while let Some(ref s) = sibling {
                            if s != &card_u {
                                if seen == want {
                                    break;
                                }
                                seen += 1;
                            }
                            sibling = s.next_sibling();
                        }
                        list_u.reorder_child_after(&card_u, sibling.as_ref());
                    }
                    d_idx.set(Some(target));
                });
            }

            {
                let d_card = Rc::clone(&drag_card);
                let d_idx = Rc::clone(&drag_cur_idx);
                let d_active = Rc::clone(&drag_active);
                let d_moved = Rc::clone(&drag_moved);
                let list_e = list_ref.clone();
                let reb_e = Rc::clone(&reb_drag);
                drag.connect_drag_end(move |_, _, _| {
                    if let Some(card_e) = d_card.borrow_mut().take()
                        && d_active.get()
                    {
                        card_e.remove_css_class("folium-note-card-dragging");
                    }
                    if d_active.get() {
                        list_e.remove_css_class("folium-note-cards-rail-dragging");
                    }
                    d_active.set(false);
                    d_idx.set(None);
                    if d_moved.get()
                        && let Some(ref rf) = *reb_e.borrow()
                    {
                        rf();
                    }
                });
            }

            list_ref.add_controller(drag);
        }

        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = tabs_bar.first_child() {
                tabs_bar.remove(&child);
            }
            while let Some(child) = cards_list.first_child() {
                cards_list.remove(&child);
            }
            *cards_active_stats.borrow_mut() = None;
            let (open_list, active_id, tabs_mode) = {
                let st = state_t.borrow();
                (
                    st.open_notes.clone(),
                    st.active_note.as_ref().map(|n| n.id.clone()),
                    st.config.tabs_mode,
                )
            };
            let is_cards = tabs_mode == folium_core::TabsMode::Cards;
            cards_root.set_visible(is_cards);
            if let Some(scroll) = tabs_bar.parent() {
                scroll.set_visible(!is_cards);
            }
            let tab_count = open_list.len();
            for (idx, (nid, ntitle)) in open_list.into_iter().enumerate() {
                let is_active = active_id.as_deref() == Some(nid.as_str());
                let label = if ntitle.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    ntitle
                };

                if is_cards {
                    let (words, chars, rel_time) = {
                        let st = state_t.borrow();
                        let entry = if is_active {
                            st.active_note.as_ref().map(|note| {
                                let (w, c) = crate::ui::editor::cards::note_stats(note);
                                let e = (w, c, note.updated_at);
                                cache_t.borrow_mut().insert(nid.clone(), e);
                                e
                            })
                        } else if let Some(&cached) = cache_t.borrow().get(&nid) {
                            Some(cached)
                        } else {
                            st.vault
                                .as_ref()
                                .and_then(|v| v.load_note(&nid).ok())
                                .map(|note| {
                                    let (w, c) = crate::ui::editor::cards::note_stats(&note);
                                    let e = (w, c, note.updated_at);
                                    cache_t.borrow_mut().insert(nid.clone(), e);
                                    e
                                })
                        };
                        if let Some((w, c, updated_at)) = entry {
                            let rt = crate::ui::editor::cards::format_relative_time(
                                updated_at,
                                now_unix(),
                                &i18n_t,
                            );
                            (w, c, rt)
                        } else {
                            (0, 0, i18n_t.t("cards.just_now").to_string())
                        }
                    };

                    let nid_open = nid.clone();
                    let sw_open = Rc::clone(&switch_t);
                    let nid_close = nid.clone();
                    let cl_close = Rc::clone(&close_t);
                    let card = crate::ui::editor::cards::build_card_widget_with_slot(
                        crate::ui::editor::cards::CardProps {
                            note_id: &nid,
                            active_stats: &cards_active_stats,
                            title: &label,
                            words,
                            chars,
                            rel_time: &rel_time,
                            is_active,
                            i18n: &i18n_t,
                        },
                        move || sw_open(nid_open.clone()),
                        move || cl_close(nid_close.clone()),
                    );

                    cards_list.append(&card);
                } else {
                    let tab_box = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Horizontal)
                        .spacing(0)
                        .css_classes(if is_active {
                            vec!["folium-tab", "folium-tab-active"]
                        } else {
                            vec!["folium-tab"]
                        })
                        .build();
                    let open_btn = gtk4::Button::builder()
                        .label(&label)
                        .hexpand(true)
                        .halign(gtk4::Align::Fill)
                        .css_classes(["flat", "folium-tab-open"])
                        .build();
                    if let Some(lbl) = open_btn
                        .child()
                        .and_then(|w| w.downcast::<gtk4::Label>().ok())
                    {
                        lbl.set_xalign(0.0);
                    }
                    let close_btn = gtk4::Button::builder()
                        .icon_name("window-close-symbolic")
                        .css_classes(["flat", "folium-tab-close"])
                        .build();

                    let nid_o = nid.clone();
                    let sw_o = Rc::clone(&switch_t);
                    open_btn.connect_clicked(move |_| sw_o(nid_o.clone()));

                    let nid_c = nid.clone();
                    let cl_c = Rc::clone(&close_t);
                    close_btn.connect_clicked(move |_| cl_c(nid_c.clone()));

                    tab_box.append(&open_btn);
                    tab_box.append(&close_btn);
                    tabs_bar.append(&tab_box);
                    if idx + 1 < tab_count {
                        let sep = gtk4::Separator::builder()
                            .orientation(gtk4::Orientation::Vertical)
                            .css_classes(["folium-tab-sep"])
                            .build();
                        tabs_bar.append(&sep);
                    }
                }
            }
        });
        let cb = state.borrow().tabs_cb.clone();

        *cb.borrow_mut() = Some(Rc::clone(&f));

        *rebuild_tabs.borrow_mut() = Some(f);
    }

    // Inline rename parity for editor.title_entry:
    // Enter commits and returns focus to the editor; Esc and focus-leave cancel.
    {
        let title_committed = Rc::new(RefCell::new(false));
        let title_entered = Rc::new(RefCell::new(false));
        let focus_editor_view = {
            let toolbar = editor.toolbar.clone();
            move || {
                fn find_text_view(w: &gtk4::Widget) -> Option<gtk4::TextView> {
                    if let Ok(tv) = w.clone().downcast::<gtk4::TextView>() {
                        return Some(tv);
                    }
                    let mut child = w.first_child();
                    while let Some(c) = child {
                        if let Some(found) = find_text_view(&c) {
                            return Some(found);
                        }
                        child = c.next_sibling();
                    }
                    None
                }
                if let Some(tv) = find_text_view(toolbar.upcast_ref::<gtk4::Widget>()) {
                    tv.grab_focus();
                }
            }
        };

        {
            let state_a = Rc::clone(&state);
            let refresh_a = Rc::clone(&refresh);
            let focus_a = focus_editor_view.clone();
            let committed_a = Rc::clone(&title_committed);
            editor_title_entry.connect_activate(move |entry| {
                *committed_a.borrow_mut() = true;
                let new_title = entry.text().trim().to_string();
                let mut st = state_a.borrow_mut();
                if let Some(mut note) = st.active_note.clone() {
                    if !new_title.is_empty() {
                        note.title = new_title.clone();
                        note.updated_at = now_unix();
                        if let Some(ref vault) = st.vault {
                            let _ = vault.save_note(&note);
                        }
                        if let Some(slot) = st.open_notes.iter_mut().find(|(id, _)| id == &note.id)
                        {
                            slot.1 = new_title.clone();
                        }
                        st.active_note = Some(note);
                        entry.set_text(&new_title);
                    } else {
                        entry.set_text(&note.title);
                    }
                }
                let tabs_cb = st.tabs_cb.borrow().clone();
                drop(st);
                if let Some(cb) = tabs_cb {
                    cb();
                }
                refresh_a();
                focus_a();
            });
        }

        {
            let key_ctrl = gtk4::EventControllerKey::new();
            let state_esc = Rc::clone(&state);
            let focus_esc = focus_editor_view.clone();
            let entry_esc = editor_title_entry.clone();
            let committed_esc = Rc::clone(&title_committed);
            key_ctrl.connect_key_pressed(move |_, key, _, _| {
                if key == gtk4::gdk::Key::Escape {
                    *committed_esc.borrow_mut() = true;
                    if let Some(note) = state_esc.borrow().active_note.as_ref() {
                        entry_esc.set_text(&note.title);
                    }
                    focus_esc();
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            editor_title_entry.add_controller(key_ctrl);
        }

        {
            let focus_ctrl = gtk4::EventControllerFocus::new();
            {
                let entered = Rc::clone(&title_entered);
                let committed = Rc::clone(&title_committed);
                focus_ctrl.connect_enter(move |_| {
                    *entered.borrow_mut() = true;
                    *committed.borrow_mut() = false;
                });
            }
            {
                let entered = Rc::clone(&title_entered);
                let committed = Rc::clone(&title_committed);
                let state_l = Rc::clone(&state);
                let entry_l = editor_title_entry.clone();
                focus_ctrl.connect_leave(move |_| {
                    if *entered.borrow()
                        && !*committed.borrow()
                        && let Some(note) = state_l.borrow().active_note.as_ref()
                    {
                        entry_l.set_text(&note.title);
                    }
                    *entered.borrow_mut() = false;
                });
            }
            editor_title_entry.add_controller(focus_ctrl);
        }
    }

    // Writes the open note only when it differs from the copy on disk.
    let save_active: Rc<dyn Fn()> = {
        let state = Rc::clone(&state);
        Rc::new(move || {
            if buffer_adapter::is_loading_buffer() {
                return;
            }
            let title = editor_title_entry.text().to_string();
            let mut st = state.borrow_mut();
            let AppState {
                vault, active_note, ..
            } = &mut *st;
            let (Some(vault), Some(note)) = (vault.as_ref(), active_note.as_mut()) else {
                return;
            };
            let title = if title.trim().is_empty() {
                i18n.t("editor.untitled_note").to_string()
            } else {
                title
            };
            let blocks = match buffer_adapter::try_save_buffer_to_blocks(&editor_buffer) {
                Ok(blocks) => blocks,
                Err(line) => {
                    eprintln!(
                        "Aborting save for note {}: unresolved block:table anchor at line {line}",
                        note.id
                    );
                    return;
                }
            };
            match vault.update_note_content(&note.id, title, blocks, now_unix()) {
                Ok(updated) => *note = updated,
                Err(err) => eprintln!("Failed to save note: {err}"),
            }
        })
    };
    *state.borrow().save_cb.borrow_mut() = Some(Rc::clone(&save_active));

    editor.save_btn.connect_clicked(move |_| {
        save_active();
        if !gtk4::prelude::GtkWindowExt::focus(&window_s).is_some_and(|w| w.is::<gtk4::Entry>()) {
            refresh();
        }
    });
}
