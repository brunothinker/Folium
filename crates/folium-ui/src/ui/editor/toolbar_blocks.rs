use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;
use folium_core::models::TextAlign;

use super::SyncUiSlot;

pub(super) struct BlocksDeps<'a> {
    pub toolbar_slot: &'a gtk4::Box,
    pub buffer: &'a gtk4::TextBuffer,
    pub text_view: &'a gtk4::TextView,
    pub i18n: &'a Rc<I18n>,
    pub pending_align: &'a Rc<RefCell<Option<TextAlign>>>,
    pub sync_align_ui_slot: &'a SyncUiSlot,
    pub record_snapshot: &'a Rc<dyn Fn()>,
}

pub(super) fn build_block_controls(deps: BlocksDeps<'_>) {
    let toolbar_slot = deps.toolbar_slot;
    let buffer = deps.buffer;
    let text_view = deps.text_view;
    let i18n = deps.i18n;
    let pending_align = deps.pending_align;
    let sync_align_ui_slot = deps.sync_align_ui_slot;
    let record_snapshot = deps.record_snapshot;

    let make_tb_btn = |icon_name: &str, tooltip_key: &str| {
        gtk4::Button::builder()
            .icon_name(icon_name)
            .tooltip_text(i18n.t(tooltip_key))
            .css_classes(["flat"])
            .build()
    };
    let make_sep = || {
        gtk4::Separator::builder()
            .orientation(gtk4::Orientation::Vertical)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(4)
            .margin_end(4)
            .build()
    };

    // Alignment dropdown (single MenuButton with icon + label items).
    {
        let align_pop = gtk4::Popover::new();
        let align_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let align_btn = gtk4::MenuButton::builder()
            .icon_name("format-justify-left-symbolic")
            .tooltip_text(i18n.t("toolbar.align"))
            .css_classes(["flat", "circular"])
            .popover(&align_pop)
            .build();
        {
            let buf_al = buffer.clone();
            let btn_al = align_btn.clone();
            let pa_sync = Rc::clone(pending_align);
            *sync_align_ui_slot.borrow_mut() = Some(Rc::new(move || {
                let align = pa_sync.borrow().unwrap_or_else(|| {
                    let target = buffer_adapter::table::active_buffer_or(&buf_al);
                    buffer_adapter::current_line_alignment(&target)
                });
                let icon = match align {
                    TextAlign::Left => "format-justify-left-symbolic",
                    TextAlign::Center => "format-justify-center-symbolic",
                    TextAlign::Right => "format-justify-right-symbolic",
                    TextAlign::Justify => "format-justify-fill-symbolic",
                };
                btn_al.set_icon_name(icon);
            }));
        }

        for (icon, label_key, align) in [
            (
                "format-justify-left-symbolic",
                "toolbar.align_left",
                TextAlign::Left,
            ),
            (
                "format-justify-center-symbolic",
                "toolbar.align_center",
                TextAlign::Center,
            ),
            (
                "format-justify-right-symbolic",
                "toolbar.align_right",
                TextAlign::Right,
            ),
            (
                "format-justify-fill-symbolic",
                "toolbar.align_justify",
                TextAlign::Justify,
            ),
        ] {
            let row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(8)
                .build();
            row.append(&gtk4::Image::from_icon_name(icon));
            row.append(&gtk4::Label::new(Some(i18n.t(label_key))));

            let item = gtk4::Button::builder()
                .child(&row)
                .css_classes(["flat"])
                .build();

            let buf = buffer.clone();
            let tv = text_view.clone();
            let rec = Rc::clone(record_snapshot);
            let pop = align_pop.clone();
            let menu_btn = align_btn.clone();
            let pa_click = Rc::clone(pending_align);
            item.connect_clicked(move |_| {
                *pa_click.borrow_mut() = if align != TextAlign::Left {
                    Some(align)
                } else {
                    None
                };
                for (tb, whole) in buffer_adapter::table::target_buffers_or(&buf) {
                    if whole {
                        tb.select_range(&tb.start_iter(), &tb.end_iter());
                    }
                    buffer_adapter::apply_alignment(&tb, align);
                }
                menu_btn.set_icon_name(icon);
                rec();
                pop.popdown();
                if !buffer_adapter::table::has_selected_cells() {
                    buffer_adapter::table::grab_active_or_main_focus(&tv);
                }
            });
            align_box.append(&item);
        }
        align_pop.set_child(Some(&align_box));
        toolbar_slot.append(&align_btn);
    }

    // Lists dropdown (single MenuButton with icon/glyph + label items).
    {
        let list_pop = gtk4::Popover::new();
        let list_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(2)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let list_btn = gtk4::MenuButton::builder()
            .icon_name("view-list-bullet-symbolic")
            .tooltip_text(i18n.t("toolbar.lists"))
            .css_classes(["flat", "circular"])
            .popover(&list_pop)
            .build();

        let make_list_row = |icon_opt: Option<&str>, glyph_opt: Option<&str>, label_key: &str| {
            let row = gtk4::Box::builder()
                .orientation(gtk4::Orientation::Horizontal)
                .spacing(8)
                .build();
            if let Some(icon) = icon_opt {
                row.append(&gtk4::Image::from_icon_name(icon));
            } else if let Some(glyph) = glyph_opt {
                row.append(
                    &gtk4::Label::builder()
                        .label(glyph)
                        .width_chars(2)
                        .css_classes(["numeric"])
                        .build(),
                );
            }
            row.append(&gtk4::Label::new(Some(i18n.t(label_key))));
            gtk4::Button::builder()
                .child(&row)
                .css_classes(["flat"])
                .build()
        };

        let items: [(Option<&str>, Option<&str>, &str, u8); 5] = [
            (
                Some("view-list-bullet-symbolic"),
                None,
                "toolbar.list_bullet",
                0,
            ),
            (
                Some("view-list-ordered-symbolic"),
                None,
                "toolbar.list_numbered",
                1,
            ),
            (None, Some("a."), "toolbar.list_alpha", 2),
            (None, Some("A."), "toolbar.list_alpha_upper", 3),
            (
                Some("checkbox-checked-symbolic"),
                None,
                "toolbar.list_check",
                4,
            ),
        ];

        for (icon_opt, glyph_opt, label_key, kind) in items {
            let item = make_list_row(icon_opt, glyph_opt, label_key);
            let buf = buffer.clone();
            let tv = text_view.clone();
            let pop = list_pop.clone();
            item.connect_clicked(move |_| {
                match kind {
                    0 => buffer_adapter::toggle_list_prefix(&buf, "• "),
                    1 => buffer_adapter::toggle_numbered_list(&buf),
                    2 => buffer_adapter::toggle_alpha_list(&buf),
                    3 => buffer_adapter::toggle_alpha_list_upper(&buf),
                    _ => buffer_adapter::toggle_list_prefix(&buf, "☐ "),
                }
                pop.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            });
            list_box.append(&item);
        }
        list_pop.set_child(Some(&list_box));
        toolbar_slot.append(&list_btn);

        let table_btn = gtk4::MenuButton::builder()
            .icon_name("view-grid-symbolic")
            .tooltip_text(i18n.t("toolbar.table"))
            .has_frame(false)
            .build();
        table_btn.add_css_class("flat");
        let table_pop = gtk4::Popover::new();
        let pop_box = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();

        let rows_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();
        let rows_lbl = gtk4::Label::builder()
            .label(i18n.t("table.rows"))
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .build();
        let rows_spin = gtk4::SpinButton::with_range(1.0, 50.0, 1.0);
        rows_spin.set_value(3.0);
        rows_row.append(&rows_lbl);
        rows_row.append(&rows_spin);

        let cols_row = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(8)
            .build();
        let cols_lbl = gtk4::Label::builder()
            .label(i18n.t("table.cols"))
            .halign(gtk4::Align::Start)
            .hexpand(true)
            .build();
        let cols_spin = gtk4::SpinButton::with_range(1.0, 20.0, 1.0);
        cols_spin.set_value(3.0);
        cols_row.append(&cols_lbl);
        cols_row.append(&cols_spin);

        let insert_tbl_btn = gtk4::Button::builder()
            .label(i18n.t("table.insert"))
            .build();
        insert_tbl_btn.add_css_class("suggested-action");

        pop_box.append(&rows_row);
        pop_box.append(&cols_row);
        pop_box.append(&insert_tbl_btn);
        table_pop.set_child(Some(&pop_box));
        table_btn.set_popover(Some(&table_pop));

        {
            let buf = buffer.clone();
            let tv = text_view.clone();
            let rec = Rc::clone(record_snapshot);
            let pop_c = table_pop.clone();
            let rs = rows_spin.clone();
            let cs = cols_spin.clone();
            insert_tbl_btn.connect_clicked(move |_| {
                let r = rs.value_as_int().max(1) as usize;
                let c = cs.value_as_int().max(1) as usize;
                buffer_adapter::table::insert_table(&buf, r, c, false);
                let inner = (tv.allocated_width() - tv.left_margin() - tv.right_margin()).max(1);
                buffer_adapter::sync_divider_widgets(&tv, inner);
                rec();
                pop_c.popdown();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            });
        }
        toolbar_slot.append(&table_btn);

        buffer_adapter::code_block::set_labels(i18n.t("code.placeholder"), i18n.t("code.copy"));
        let code_btn = make_tb_btn("utilities-terminal-symbolic", "toolbar.code");
        {
            let buf = buffer.clone();
            let tv = text_view.clone();
            let rec = Rc::clone(record_snapshot);
            code_btn.connect_clicked(move |_| {
                buffer_adapter::code_block::insert_code_block(&buf, None, "");
                let inner = (tv.allocated_width() - tv.left_margin() - tv.right_margin()).max(1);
                buffer_adapter::code_block::sync_code_widgets(&tv, inner);
                rec();
                buffer_adapter::table::grab_active_or_main_focus(&tv);
            });
        }
        toolbar_slot.append(&code_btn);

        {
            let key_ctrl_list = gtk4::EventControllerKey::new();
            let buf_list = buffer.clone();
            key_ctrl_list.connect_key_pressed(move |_, key, _, mods| {
                let shift = mods.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
                if matches!(key, gtk4::gdk::Key::Tab | gtk4::gdk::Key::ISO_Left_Tab)
                    && buffer_adapter::indent_list_block(
                        &buf_list,
                        shift || key == gtk4::gdk::Key::ISO_Left_Tab,
                    )
                {
                    return gtk4::glib::Propagation::Stop;
                }
                if !shift
                    && matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter)
                    && buffer_adapter::handle_list_enter(&buf_list)
                {
                    return gtk4::glib::Propagation::Stop;
                }
                gtk4::glib::Propagation::Proceed
            });
            text_view.add_controller(key_ctrl_list);
        }
    }
    toolbar_slot.append(&make_sep());

    let btn_divider = make_tb_btn("list-remove-symbolic", "toolbar.divider");
    {
        let buf = buffer.clone();
        let tv = text_view.clone();
        let rec = Rc::clone(record_snapshot);
        btn_divider.connect_clicked(move |_| {
            buffer_adapter::insert_divider(&buf);
            let inner = (tv.width() - tv.left_margin() - tv.right_margin()).max(1);
            buffer_adapter::sync_divider_widgets(&tv, inner);
            rec();
            buffer_adapter::table::grab_active_or_main_focus(&tv);
        });
    }
    toolbar_slot.append(&btn_divider);
}
