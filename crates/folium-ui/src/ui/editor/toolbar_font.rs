use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;

use super::SyncUiSlot;

pub(super) fn build_font_family_button(
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    i18n: &Rc<I18n>,
    active_format: &Rc<RefCell<buffer_adapter::ActiveFormat>>,
    format_override: &Rc<RefCell<bool>>,
    sync_font_family_ui_slot: &SyncUiSlot,
    record_snapshot: &Rc<dyn Fn()>,
) -> gtk4::MenuButton {
    // Font family dropdown (Sans/Serif/Monospace + system fonts via Pango).
    {
        let font_pop = gtk4::Popover::new();
        let font_list = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();

        let btn_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .margin_start(8)
            .margin_end(4)
            .build();
        let font_label = gtk4::Label::builder()
            .label("Sans")
            .width_chars(10)
            .max_width_chars(10)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build();
        btn_box.append(&font_label);
        btn_box.append(&gtk4::Image::from_icon_name("pan-down-symbolic"));

        let btn = gtk4::MenuButton::builder()
            .child(&btn_box)
            .tooltip_text(i18n.t("toolbar.font_family"))
            .css_classes(["flat"])
            .popover(&font_pop)
            .build();

        let mut families: Vec<String> = vec![
            "Sans".to_string(),
            "Serif".to_string(),
            "Monospace".to_string(),
        ];
        let mut system_families: Vec<String> = text_view
            .pango_context()
            .list_families()
            .into_iter()
            .map(|f| f.name().to_string())
            .filter(|n| !families.iter().any(|base| base.eq_ignore_ascii_case(n)))
            .collect();
        system_families.sort_by_key(|a| a.to_lowercase());
        families.extend(system_families);

        for family in families {
            let lbl = gtk4::Label::builder().label(&family).xalign(0.0).build();
            let item = gtk4::Button::builder()
                .child(&lbl)
                .css_classes(["flat"])
                .halign(gtk4::Align::Fill)
                .build();
            let buf = buffer.clone();
            let tv = text_view.clone();
            let pop = font_pop.clone();
            let fl_sync = font_label.clone();
            let af_sync = Rc::clone(active_format);
            *sync_font_family_ui_slot.borrow_mut() = Some(Rc::new(move || {
                let fam = af_sync
                    .borrow()
                    .font_family
                    .clone()
                    .unwrap_or_else(|| "Sans".to_string());
                fl_sync.set_label(&fam);
            }));

            let fl = font_label.clone();
            let rec = Rc::clone(record_snapshot);
            let af = Rc::clone(active_format);
            let ov = Rc::clone(format_override);
            let fam = family.clone();
            item.connect_clicked(move |_| {
                let saved_scroll = {
                    let mut p = tv.parent();
                    let mut found = None;
                    while let Some(w) = p {
                        if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                            found = Some(sw.vadjustment().value());
                            break;
                        }
                        p = w.parent();
                    }
                    found
                };
                af.borrow_mut().font_family = Some(fam.clone());
                *ov.borrow_mut() = true;
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_family(tb, &fam);
                }
                fl.set_label(&fam);
                rec();
                pop.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
                if let Some(val) = saved_scroll {
                    let tv_s = tv.clone();
                    gtk4::glib::idle_add_local_once(move || {
                        let mut p = tv_s.parent();
                        while let Some(w) = p {
                            if let Ok(sw) = w.clone().downcast::<gtk4::ScrolledWindow>() {
                                let vadj = sw.vadjustment();
                                let max_v = (vadj.upper() - vadj.page_size()).max(0.0);
                                vadj.set_value(val.clamp(0.0, max_v));
                                break;
                            }
                            p = w.parent();
                        }
                    });
                }
            });
            font_list.append(&item);
        }

        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .min_content_width(180)
            .max_content_height(320)
            .propagate_natural_height(true)
            .child(&font_list)
            .build();
        font_pop.set_child(Some(&scroll));
        btn
    }
}

pub(super) struct FontSizeControls {
    pub btn_dec: gtk4::Button,
    pub size_btn: gtk4::MenuButton,
    pub btn_inc: gtk4::Button,
}

pub(super) struct FontSizeDeps<'a> {
    pub buffer: &'a gtk4::TextBuffer,
    pub text_view: &'a gtk4::TextView,
    pub i18n: &'a Rc<I18n>,
    pub current_font_size: &'a Rc<RefCell<f64>>,
    pub active_format: &'a Rc<RefCell<buffer_adapter::ActiveFormat>>,
    pub format_override: &'a Rc<RefCell<bool>>,
    pub sync_font_size_ui_slot: &'a SyncUiSlot,
    pub record_snapshot: &'a Rc<dyn Fn()>,
}

fn format_font_size(val: f64) -> String {
    if val.fract().abs() < 0.001 {
        format!("{:.0}", val)
    } else {
        format!("{:.1}", val)
    }
}

pub(super) fn build_font_size_controls(deps: FontSizeDeps<'_>) -> FontSizeControls {
    let buffer = deps.buffer;
    let text_view = deps.text_view;
    let i18n = deps.i18n;
    let current_font_size = deps.current_font_size;
    let active_format = deps.active_format;
    let format_override = deps.format_override;
    let sync_font_size_ui_slot = deps.sync_font_size_ui_slot;
    let record_snapshot = deps.record_snapshot;

    let make_tb_btn = |icon_name: &str, tooltip_key: &str| {
        gtk4::Button::builder()
            .icon_name(icon_name)
            .tooltip_text(i18n.t(tooltip_key))
            .css_classes(["flat"])
            .build()
    };

    let btn_font_dec = make_tb_btn("value-decrease-symbolic", "toolbar.font_dec");
    let btn_font_inc = make_tb_btn("value-increase-symbolic", "toolbar.font_inc");

    let font_size_label = gtk4::Label::builder()
        .label("12")
        .width_chars(3)
        .css_classes(["numeric"])
        .build();
    {
        let lbl = font_size_label.clone();
        let sz = Rc::clone(current_font_size);
        *sync_font_size_ui_slot.borrow_mut() = Some(Rc::new(move || {
            let val = *sz.borrow();
            let text = if val.fract().abs() < 0.001 {
                format!("{}", val.round() as i32)
            } else {
                format!("{val:.1}")
            };
            lbl.set_label(&text);
        }));
    }
    let font_size_pop = gtk4::Popover::new();
    let font_size_btn = gtk4::MenuButton::builder()
        .child(&font_size_label)
        .tooltip_text(i18n.t("toolbar.font_size"))
        .css_classes(["flat"])
        .popover(&font_size_pop)
        .build();

    let size_list_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(16)
        .build();

    let original_font_size = Rc::new(RefCell::new(12.0f64));
    let committed_size = Rc::new(RefCell::new(false));
    {
        let sz = Rc::clone(current_font_size);
        let orig = Rc::clone(&original_font_size);
        let comm = Rc::clone(&committed_size);
        font_size_pop.connect_show(move |_| {
            *orig.borrow_mut() = *sz.borrow();
            *comm.borrow_mut() = false;
        });
    }
    {
        let sz = Rc::clone(current_font_size);
        let orig = Rc::clone(&original_font_size);
        let comm = Rc::clone(&committed_size);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        font_size_pop.connect_closed(move |_| {
            if !*comm.borrow() {
                let prev = *orig.borrow();
                *sz.borrow_mut() = prev;
                lbl.set_label(&format_font_size(prev));
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_size(tb, prev);
                }
            }
        });
    }

    let preset_sizes: &[f64] = &[
        8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 48.0, 60.0,
        72.0, 96.0, 120.0, 144.0,
    ];
    for &pts in preset_sizes {
        let item = gtk4::Button::builder()
            .label(format_font_size(pts))
            .css_classes(["flat"])
            .build();

        let motion = gtk4::EventControllerMotion::new();
        {
            let buf = buffer.clone();
            let lbl = font_size_label.clone();
            motion.connect_enter(move |_, _, _| {
                lbl.set_label(&format_font_size(pts));
                for tb in &buffer_adapter::table::target_buffers(&buf) {
                    buffer_adapter::apply_font_size(tb, pts);
                }
            });
        }
        item.add_controller(motion);

        let sz = Rc::clone(current_font_size);
        let af = Rc::clone(active_format);
        let ov = Rc::clone(format_override);
        let comm = Rc::clone(&committed_size);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let pop = font_size_pop.clone();
        let rec = Rc::clone(record_snapshot);
        item.connect_clicked(move |_| {
            *comm.borrow_mut() = true;
            *sz.borrow_mut() = pts;
            af.borrow_mut().font_size = pts;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(pts));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, pts);
            }
            rec();
            let p = pop.clone();
            let t = tv.clone();
            gtk4::glib::idle_add_local_once(move || {
                p.popdown();
                t.grab_focus();
            });
        });
        size_list_box.append(&item);
    }

    let size_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .min_content_width(92)
        .max_content_height(340)
        .propagate_natural_height(true)
        .child(&size_list_box)
        .build();
    font_size_pop.set_child(Some(&size_scroll));

    {
        let sz = Rc::clone(current_font_size);
        let af = Rc::clone(active_format);
        let ov = Rc::clone(format_override);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(record_snapshot);
        btn_font_dec.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v - 1.0).max(8.0);
            let next_sz = *v;
            drop(v);
            af.borrow_mut().font_size = next_sz;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(next_sz));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, next_sz);
            }
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }
    {
        let sz = Rc::clone(current_font_size);
        let af = Rc::clone(active_format);
        let ov = Rc::clone(format_override);
        let lbl = font_size_label.clone();
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(record_snapshot);
        btn_font_inc.connect_clicked(move |_| {
            let mut v = sz.borrow_mut();
            *v = (*v + 1.0).min(144.0);
            let next_sz = *v;
            drop(v);
            af.borrow_mut().font_size = next_sz;
            *ov.borrow_mut() = true;
            lbl.set_label(&format_font_size(next_sz));
            for tb in &buffer_adapter::table::target_buffers(&buf) {
                buffer_adapter::apply_font_size(tb, next_sz);
            }
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }

    FontSizeControls {
        btn_dec: btn_font_dec,
        size_btn: font_size_btn,
        btn_inc: btn_font_inc,
    }
}
