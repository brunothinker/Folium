use std::cell::RefCell;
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
        let state_t = Rc::clone(&state);
        let save_btn_t = editor.save_btn.clone();
        let title_entry_t = editor.title_entry.clone();
        let buffer_t = editor.buffer.clone();
        let stack_t = stack.clone();
        let content_stack_t = content_stack.clone();
        let refresh_t = Rc::clone(&refresh_lists_impl);
        let rebuild_ref = Rc::clone(&rebuild_tabs);

        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(child) = tabs_bar.first_child() {
                tabs_bar.remove(&child);
            }
            let (open_list, active_id) = {
                let st = state_t.borrow();
                (
                    st.open_notes.clone(),
                    st.active_note.as_ref().map(|n| n.id.clone()),
                )
            };
            let tab_count = open_list.len();
            for (idx, (nid, ntitle)) in open_list.into_iter().enumerate() {
                let is_active = active_id.as_deref() == Some(nid.as_str());
                let tab_box = gtk4::Box::builder()
                    .orientation(gtk4::Orientation::Horizontal)
                    .spacing(0)
                    .css_classes(if is_active {
                        vec!["folium-tab", "folium-tab-active"]
                    } else {
                        vec!["folium-tab"]
                    })
                    .build();

                let label = if ntitle.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    ntitle
                };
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

                {
                    let nid_o = nid.clone();
                    let st_o = Rc::clone(&state_t);
                    let sb_o = save_btn_t.clone();
                    let te_o = title_entry_t.clone();
                    let buf_o = buffer_t.clone();
                    let stk_o = stack_t.clone();
                    let cstk_o = content_stack_t.clone();
                    let ref_o = Rc::clone(&refresh_t);
                    let reb_o = Rc::clone(&rebuild_ref);
                    open_btn.connect_clicked(move |_| {
                        let already_active = {
                            let st = st_o.borrow();
                            st.active_note.as_ref().map(|n| n.id.as_str()) == Some(nid_o.as_str())
                        };
                        if already_active {
                            return;
                        }
                        sb_o.emit_clicked();
                        let loaded = {
                            let st = st_o.borrow();
                            st.vault.as_ref().and_then(|v| v.load_note(&nid_o).ok())
                        };
                        if let Some(note) = loaded {
                            {
                                let mut st = st_o.borrow_mut();
                                st.active_note = Some(note.clone());
                            }
                            te_o.set_text(&note.title);
                            crate::buffer_adapter::load_blocks_into_buffer(&buf_o, &note.blocks);
                            stk_o.set_visible_child_name("editor");
                            cstk_o.set_visible_child_name("editor");
                            ref_o();
                            if let Some(ref rf) = *reb_o.borrow() {
                                rf();
                            }
                        }
                    });
                }

                {
                    let nid_c = nid.clone();
                    let st_c = Rc::clone(&state_t);
                    let sb_c = save_btn_t.clone();
                    let te_c = title_entry_t.clone();
                    let buf_c = buffer_t.clone();
                    let cstk_c = content_stack_t.clone();
                    let ref_c = Rc::clone(&refresh_t);
                    let reb_c = Rc::clone(&rebuild_ref);
                    close_btn.connect_clicked(move |_| {
                        let was_active = {
                            let st = st_c.borrow();
                            st.active_note.as_ref().map(|n| n.id.as_str()) == Some(nid_c.as_str())
                        };
                        if was_active {
                            sb_c.emit_clicked();
                        }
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
                                let loaded = {
                                    let st = st_c.borrow();
                                    st.vault.as_ref().and_then(|v| v.load_note(&next).ok())
                                };
                                if let Some(note) = loaded {
                                    st_c.borrow_mut().active_note = Some(note.clone());
                                    te_c.set_text(&note.title);
                                    crate::buffer_adapter::load_blocks_into_buffer(
                                        &buf_c,
                                        &note.blocks,
                                    );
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
                    });
                }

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
