use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;

pub(super) fn attach_rename_stack(prefix_box: &gtk4::Box, text: &str) -> gtk4::Stack {
    let stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::None)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .css_classes(["folium-rename-stack"])
        .build();

    let label = gtk4::Label::builder()
        .label(text)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .valign(gtk4::Align::Center)
        .css_classes(["title"])
        .build();

    let edit_slot = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .css_classes(["folium-inline-rename-slot"])
        .build();

    stack.add_named(&label, Some("view"));
    stack.add_named(&edit_slot, Some("edit"));
    stack.set_visible_child_name("view");

    // Appending the stack inside prefix_box keeps tree guides and the icon
    // anchored in place instead of replacing the ActionRow child.
    prefix_box.set_hexpand(true);
    prefix_box.append(&stack);
    stack
}

fn find_rename_stack(widget: &gtk4::Widget) -> Option<gtk4::Stack> {
    if widget.has_css_class("folium-rename-stack") {
        return widget.clone().downcast::<gtk4::Stack>().ok();
    }
    let mut child = widget.first_child();
    while let Some(c) = child {
        if let Some(found) = find_rename_stack(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

pub fn start_inline_rename(
    row: &adw::ActionRow,
    current_name: &str,
    _icon_name: &str,
    on_commit: impl Fn(String) + 'static,
    on_cancel: impl Fn() + 'static,
) {
    let Some(stack) = find_rename_stack(row.upcast_ref::<gtk4::Widget>()) else {
        on_cancel();
        return;
    };
    let Some(edit_slot) = stack
        .child_by_name("edit")
        .and_then(|w| w.downcast::<gtk4::Box>().ok())
    else {
        on_cancel();
        return;
    };

    while let Some(child) = edit_slot.first_child() {
        edit_slot.remove(&child);
    }

    let entry = gtk4::Entry::builder()
        .text(current_name)
        .width_chars(1)
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Center)
        .margin_top(0)
        .margin_bottom(0)
        .margin_start(0)
        .margin_end(0)
        .build();
    entry.add_css_class("folium-inline-rename");
    entry.select_region(0, -1);

    let committed = Rc::new(RefCell::new(false));
    let on_commit = Rc::new(on_commit);
    let on_cancel = Rc::new(on_cancel);

    let finish_view = {
        let stack_c = stack.clone();
        let slot_c = edit_slot.clone();
        move || {
            stack_c.set_visible_child_name("view");
            while let Some(child) = slot_c.first_child() {
                slot_c.remove(&child);
            }
        }
    };

    {
        let committed_c = Rc::clone(&committed);
        let on_commit_c = Rc::clone(&on_commit);
        let on_cancel_c = Rc::clone(&on_cancel);
        let finish_c = finish_view.clone();
        entry.connect_activate(move |e| {
            if *committed_c.borrow() {
                return;
            }
            *committed_c.borrow_mut() = true;
            let text = e.text().trim().to_string();
            if let Some(root) = e.root().and_then(|r| r.downcast::<gtk4::Window>().ok()) {
                gtk4::prelude::GtkWindowExt::set_focus(&root, None::<&gtk4::Widget>);
            }
            finish_c();
            if !text.is_empty() {
                on_commit_c(text);
            } else {
                on_cancel_c();
            }
        });
    }

    {
        let key_ctrl = gtk4::EventControllerKey::new();
        let committed_c = Rc::clone(&committed);
        let on_cancel_c = Rc::clone(&on_cancel);
        let finish_c = finish_view.clone();
        key_ctrl.connect_key_pressed(move |e_ctrl, key, _, _| {
            if key == gtk4::gdk::Key::Escape && !*committed_c.borrow() {
                *committed_c.borrow_mut() = true;
                if let Some(w) = e_ctrl
                    .widget()
                    .and_then(|w| w.root())
                    .and_then(|r| r.downcast::<gtk4::Window>().ok())
                {
                    gtk4::prelude::GtkWindowExt::set_focus(&w, None::<&gtk4::Widget>);
                }
                finish_c();
                on_cancel_c();
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        entry.add_controller(key_ctrl);
    }

    {
        let focus_ctrl = gtk4::EventControllerFocus::new();
        let has_entered = Rc::new(RefCell::new(false));
        {
            let entered = Rc::clone(&has_entered);
            focus_ctrl.connect_enter(move |_| {
                *entered.borrow_mut() = true;
            });
        }
        let committed_c = Rc::clone(&committed);
        let on_cancel_c = Rc::clone(&on_cancel);
        let entered_l = Rc::clone(&has_entered);
        let entry_l = entry.clone();
        let finish_c = finish_view;
        focus_ctrl.connect_leave(move |_| {
            if *entered_l.borrow() && !*committed_c.borrow() {
                let committed_idle = Rc::clone(&committed_c);
                let cancel = Rc::clone(&on_cancel_c);
                let entry_idle = entry_l.clone();
                let finish_idle = finish_c.clone();
                gtk4::glib::idle_add_local_once(move || {
                    if entry_idle.has_focus() || *committed_idle.borrow() {
                        return;
                    }
                    *committed_idle.borrow_mut() = true;
                    finish_idle();
                    cancel();
                });
            }
        });
        entry.add_controller(focus_ctrl);
    }

    edit_slot.append(&entry);
    stack.set_visible_child_name("edit");
    entry.grab_focus();

    let entry_focus = entry.clone();
    gtk4::glib::idle_add_local_once(move || {
        if !entry_focus.has_focus() {
            entry_focus.grab_focus();
        }
        entry_focus.select_region(0, -1);
    });
}
