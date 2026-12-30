use crate::shortcuts::format_captured_shortcut;
use adw::prelude::*;
use gtk4::prelude::*;
use libadwaita as adw;
use std::cell::RefCell;
use std::rc::Rc;

use crate::shortcuts::ShortcutScope;

pub(super) type ShortcutEntry = (&'static str, String, Rc<RefCell<String>>, ShortcutScope);
pub(super) type OpenShortcutModalFn =
    Rc<dyn Fn(String, Rc<RefCell<String>>, gtk4::Button, Rc<dyn Fn()>)>;

/// Localized strings used by the shortcut capture modal.
pub(super) struct ShortcutModalLabels {
    pub title_prefix: String,
    pub desc: String,
    pub waiting_keys: String,
    pub hint: String,
    pub cancel: String,
    pub confirm: String,
    pub conflict_tpl: String,
}

/// Recursively hides per-row reset buttons under `root`.
pub(super) fn hide_all_shortcut_reload_buttons(root: &gtk4::Widget) {
    if root.widget_name() == "shortcut-reload-btn" {
        root.set_visible(false);
        root.set_sensitive(false);
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        hide_all_shortcut_reload_buttons(&w);
        child = w.next_sibling();
    }
}

/// Returns a callback that opens the key-capture modal with conflict detection.
pub(super) fn build_shortcut_modal_opener(
    window: &adw::ApplicationWindow,
    all_shortcuts: Rc<Vec<ShortcutEntry>>,
    labels: ShortcutModalLabels,
) -> OpenShortcutModalFn {
    let modal_title_prefix = labels.title_prefix;
    let modal_desc = labels.desc;
    let waiting_keys_label = labels.waiting_keys;
    let modal_hint = labels.hint;
    let cancel_label = labels.cancel;
    let confirm_label = labels.confirm;
    let conflict_tpl = labels.conflict_tpl;
    let parent_win = window.clone();

    Rc::new(
        move |action_label: String,
              value_rc: Rc<RefCell<String>>,
              btn_ref: gtk4::Button,
              save_fn: Rc<dyn Fn()>| {
            let dlg = adw::Window::builder()
                .title(format!("{modal_title_prefix} - {action_label}"))
                .transient_for(&parent_win)
                .modal(true)
                .default_width(420)
                .resizable(false)
                .build();

            let dlg_toolbar = adw::ToolbarView::new();
            let dlg_header = adw::HeaderBar::builder()
                .show_start_title_buttons(false)
                .show_end_title_buttons(false)
                .build();
            let cancel_btn = gtk4::Button::builder().label(&cancel_label).build();
            let confirm_btn = gtk4::Button::builder()
                .label(&confirm_label)
                .css_classes(["suggested-action"])
                .sensitive(false)
                .build();
            dlg_header.pack_start(&cancel_btn);
            dlg_header.pack_end(&confirm_btn);
            dlg_toolbar.add_top_bar(&dlg_header);

            let content = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .spacing(16)
                .margin_top(20)
                .margin_bottom(24)
                .margin_start(24)
                .margin_end(24)
                .build();

            let desc = gtk4::Label::builder()
                .label(&modal_desc)
                .wrap(true)
                .xalign(0.0)
                .css_classes(["dim-label"])
                .build();

            let current = value_rc.borrow().clone();
            let preview_label = gtk4::Label::builder()
                .label(if current.trim().is_empty() {
                    waiting_keys_label.as_str()
                } else {
                    &current
                })
                .css_classes(["title-2"])
                .halign(gtk4::Align::Center)
                .valign(gtk4::Align::Center)
                .margin_top(18)
                .margin_bottom(18)
                .margin_start(16)
                .margin_end(16)
                .build();

            let preview_box = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Vertical)
                .css_classes(["card"])
                .halign(gtk4::Align::Fill)
                .build();
            preview_box.append(&preview_label);

            let hint = gtk4::Label::builder()
                .label(&modal_hint)
                .wrap(true)
                .xalign(0.0)
                .css_classes(["caption", "dim-label"])
                .build();

            content.append(&desc);
            content.append(&preview_box);
            let conflict_label = gtk4::Label::builder()
                .wrap(true)
                .xalign(0.0)
                .css_classes(["caption", "error"])
                .visible(false)
                .build();
            content.append(&conflict_label);
            content.append(&hint);
            dlg_toolbar.set_content(Some(&content));
            dlg.set_content(Some(&dlg_toolbar));

            let captured: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

            let key_ctrl = gtk4::EventControllerKey::new();
            key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
            {
                let d = dlg.clone();
                let cap = Rc::clone(&captured);
                let lbl = preview_label.clone();
                let all_shortcuts = all_shortcuts.clone();
                let ok_btn = confirm_btn.clone();
                let conflict_tpl = conflict_tpl.clone();
                let conflict_lbl = conflict_label.clone();
                key_ctrl.connect_key_pressed(move |_, key, _, mods| {
                    if key == gtk4::gdk::Key::Escape {
                        d.close();
                        return gtk4::glib::Propagation::Stop;
                    }
                    if let Some(formatted) = format_captured_shortcut(key, mods) {
                        let entries_owned: Vec<(&str, String, ShortcutScope)> = all_shortcuts
                            .iter()
                            .map(|(id, _, rc, scope)| (*id, rc.borrow().clone(), *scope))
                            .collect();
                        let entries_ref: Vec<(&str, &str, ShortcutScope)> = entries_owned
                            .iter()
                            .map(|(id, expr, scope)| (*id, expr.as_str(), *scope))
                            .collect();
                        let (current_id, current_scope) = all_shortcuts
                            .iter()
                            .find(|(_, label, _, _)| label == &action_label)
                            .map(|(id, _, _, scope)| (*id, *scope))
                            .unwrap_or(("", ShortcutScope::Editor));
                        let conflict_name = crate::shortcuts::find_shortcut_conflict_in_scope(
                            &entries_ref,
                            current_id,
                            current_scope,
                            &formatted,
                        )
                        .and_then(|cid| {
                            all_shortcuts
                                .iter()
                                .find(|(id, _, _, _)| *id == cid)
                                .map(|(_, label, _, _)| label.clone())
                        });
                        lbl.set_label(&formatted);
                        if let Some(other_fn) = conflict_name {
                            *cap.borrow_mut() = None;
                            ok_btn.set_sensitive(false);
                            conflict_lbl.set_label(
                                &conflict_tpl
                                    .replace("{shortcut}", &formatted)
                                    .replace("{action}", &other_fn),
                            );
                            conflict_lbl.set_visible(true);
                        } else {
                            *cap.borrow_mut() = Some(formatted);
                            ok_btn.set_sensitive(true);
                            conflict_lbl.set_visible(false);
                        }
                    }
                    gtk4::glib::Propagation::Stop
                });
            }
            dlg.add_controller(key_ctrl);

            {
                let d = dlg.clone();
                cancel_btn.connect_clicked(move |_| d.close());
            }
            {
                let d = dlg.clone();
                let cap = Rc::clone(&captured);
                let val = Rc::clone(&value_rc);
                let b = btn_ref.clone();
                let save = Rc::clone(&save_fn);
                confirm_btn.connect_clicked(move |_| {
                    if let Some(new_sc) = cap.borrow().clone() {
                        *val.borrow_mut() = new_sc.clone();
                        if new_sc.is_empty() {
                            b.remove_css_class("suggested-action");
                        } else {
                            b.add_css_class("suggested-action");
                        }
                        b.set_label(&new_sc);
                        save();
                    }
                    d.close();
                });
            }

            dlg.present();
        },
    )
}
