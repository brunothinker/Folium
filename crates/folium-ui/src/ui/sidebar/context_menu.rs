use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use super::ops::{create_folder_from_ctx, create_note_from_ctx, move_items_into, paste_items_into};
use crate::state::AppState;

pub(super) fn make_ctx_item(label: &str, shortcut: &str) -> gtk4::Button {
    let row_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(32)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .hexpand(true)
        .build();

    let lbl = gtk4::Label::builder()
        .label(label)
        .xalign(0.0)
        .hexpand(true)
        .build();

    let sc = gtk4::Label::builder()
        .label(shortcut)
        .xalign(1.0)
        .css_classes(["dim-label"])
        .build();

    row_box.append(&lbl);
    row_box.append(&sc);

    let classes: &[&str] = &["flat"];

    gtk4::Button::builder()
        .child(&row_box)
        .css_classes(classes)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .build()
}

pub fn install_empty_area_context_menu(
    target: &impl IsA<gtk4::Widget>,
    state: &Rc<RefCell<AppState>>,
    refresh: &Rc<dyn Fn()>,
) {
    let popover = gtk4::Popover::builder()
        .has_arrow(false)
        .halign(gtk4::Align::Start)
        .css_classes(["folium-menu"])
        .build();
    popover.set_parent(target);

    let box_menu = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();

    let (lbl_new_note, lbl_new_folder, sc_new_note, sc_new_folder, lbl_paste) = {
        let st = state.borrow();
        (
            st.i18n.t("home.new_note").to_string(),
            st.i18n.t("home.new_folder").to_string(),
            st.config.shortcuts.new_note.clone(),
            st.config.shortcuts.new_folder.clone(),
            st.i18n.t("ctx.paste").to_string(),
        )
    };
    let btn_new_note = make_ctx_item(&lbl_new_note, &sc_new_note);
    let btn_new_folder = make_ctx_item(&lbl_new_folder, &sc_new_folder);
    let btn_paste = make_ctx_item(&lbl_paste, "Ctrl+V");

    {
        let st_nn = Rc::clone(state);
        let rf_nn = Rc::clone(refresh);
        let pop_nn = popover.clone();
        btn_new_note.connect_clicked(move |_| {
            pop_nn.popdown();
            let target_folder = st_nn.borrow().current_folder.clone();
            if create_note_from_ctx(&st_nn, target_folder) {
                rf_nn();
            }
        });
    }
    {
        let st_nf = Rc::clone(state);
        let rf_nf = Rc::clone(refresh);
        let pop_nf = popover.clone();
        btn_new_folder.connect_clicked(move |_| {
            pop_nf.popdown();
            let target_folder = st_nf.borrow().current_folder.clone();
            if create_folder_from_ctx(&st_nf, target_folder) {
                rf_nf();
            }
        });
    }
    {
        let st_ps = Rc::clone(state);
        let rf_ps = Rc::clone(refresh);
        let pop_ps = popover.clone();
        btn_paste.connect_clicked(move |_| {
            pop_ps.popdown();
            let (items, is_cut, target_folder) = {
                let st = st_ps.borrow();
                (
                    st.clipboard_items.clone(),
                    st.clipboard_is_cut,
                    st.current_folder.clone(),
                )
            };
            let ok = if is_cut {
                let moved = move_items_into(&st_ps, &items, target_folder);
                if moved {
                    let mut st = st_ps.borrow_mut();
                    st.clipboard_items.clear();
                    st.clipboard_is_cut = false;
                }
                moved
            } else {
                paste_items_into(&st_ps, &items, target_folder)
            };
            if ok {
                rf_ps();
            }
        });
    }

    box_menu.append(&btn_new_note);
    box_menu.append(&btn_new_folder);
    box_menu.append(
        &gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .margin_top(2)
            .margin_bottom(2)
            .build(),
    );
    box_menu.append(&btn_paste);
    popover.set_child(Some(&box_menu));

    let right_click = gtk4::GestureClick::builder().button(3).build();
    let st_rc = Rc::clone(state);
    let pop_rc = popover.clone();
    right_click.connect_pressed(move |_, _, x, y| {
        if st_rc.borrow().hovered_item.is_some() {
            return;
        }
        let rect = gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        pop_rc.set_pointing_to(Some(&rect));
        pop_rc.popup();
    });
    target.add_controller(right_click);
}
