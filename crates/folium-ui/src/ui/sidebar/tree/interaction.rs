use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;

use crate::state::AppState;

pub(super) fn sync_selection_classes(st: &AppState) {
    for (id, row) in &st.sidebar_folder_rows {
        let key = format!("folder:{id}");
        if st.selected_items.contains(&key) {
            row.add_css_class("active-note-row");
        } else {
            row.remove_css_class("active-note-row");
        }
    }
    for (id, row) in &st.sidebar_note_rows {
        let key = format!("note:{id}");
        if st.selected_items.contains(&key) {
            row.add_css_class("active-note-row");
        } else {
            row.remove_css_class("active-note-row");
        }
    }
}

pub(super) fn attach_multi_select_click(
    row: &adw::ActionRow,
    key: String,
    state: &Rc<RefCell<AppState>>,
) {
    let click = gtk4::GestureClick::builder()
        .button(1)
        .propagation_phase(gtk4::PropagationPhase::Capture)
        .build();
    let st_c = Rc::clone(state);
    let key_for_release = key.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        let mods = gesture.current_event_state();
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);

        let mut st = st_c.borrow_mut();
        if ctrl {
            if !st.selected_items.remove(&key) {
                st.selected_items.insert(key.clone());
            }
            st.selection_anchor = Some(key.clone());
            sync_selection_classes(&st);
            gesture.set_state(gtk4::EventSequenceState::Claimed);
        } else if shift {
            if let Some(anchor) = st.selection_anchor.clone()
                && let (Some(a), Some(b)) = (
                    st.visible_order.iter().position(|k| k == &anchor),
                    st.visible_order.iter().position(|k| k == &key),
                )
            {
                let (start, end) = if a <= b { (a, b) } else { (b, a) };
                st.selected_items.clear();
                for i in start..=end {
                    let k = st.visible_order[i].clone();
                    st.selected_items.insert(k);
                }
            } else {
                st.selected_items.clear();
                st.selected_items.insert(key.clone());
                st.selection_anchor = Some(key.clone());
            }
            sync_selection_classes(&st);
            gesture.set_state(gtk4::EventSequenceState::Claimed);
        } else if !st.selected_items.contains(&key) {
            st.selected_items.clear();
            st.selected_items.insert(key.clone());
            st.selection_anchor = Some(key.clone());
            sync_selection_classes(&st);
        }
    });
    let st_r = Rc::clone(state);
    let key_r = key_for_release;
    click.connect_released(move |gesture, _, _, _| {
        let mods = gesture.current_event_state();
        let ctrl = mods.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
        if !ctrl && !shift {
            let mut st = st_r.borrow_mut();
            if st.selected_items.len() > 1 && st.selected_items.contains(&key_r) {
                st.selected_items.clear();
                st.selected_items.insert(key_r.clone());
                st.selection_anchor = Some(key_r.clone());
                sync_selection_classes(&st);
            }
        }
    });
    row.add_controller(click);
}

pub(super) fn attach_dynamic_drag_icon(
    drag_source: &gtk4::DragSource,
    icon_name: &'static str,
    single_title: String,
    key: String,
    state: &Rc<RefCell<AppState>>,
) {
    let st_c = Rc::clone(state);
    drag_source.connect_drag_begin(move |ds, _| {
        let st = st_c.borrow();
        let is_pt = st.config.language.starts_with("pt");
        let label_text = if st.selected_items.contains(&key) && st.selected_items.len() > 1 {
            let n = st.selected_items.len();
            if is_pt {
                format!("{n} itens")
            } else {
                format!("{n} items")
            }
        } else {
            single_title.clone()
        };
        let drag_icon = gtk4::DragIcon::for_drag(&ds.drag().unwrap());
        let box_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(6)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(8)
            .margin_end(8)
            .css_classes(["card"])
            .build();
        let icon = gtk4::Image::from_icon_name(icon_name);
        let lbl = gtk4::Label::new(Some(&label_text));
        box_row.append(&icon);
        box_row.append(&lbl);
        drag_icon.set_child(Some(&box_row));
    });
}
