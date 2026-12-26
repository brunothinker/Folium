use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::buffer_adapter;
use crate::i18n::I18n;

type RebuildFn = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Builds the foreground and background color menu buttons with recent colors and a custom picker.
pub fn build_color_controls(
    window: &adw::ApplicationWindow,
    buffer: &gtk4::TextBuffer,
    text_view: &gtk4::TextView,
    record_snapshot: &Rc<dyn Fn()>,
    i18n: &Rc<I18n>,
) -> (gtk4::MenuButton, gtk4::MenuButton) {
    let make_color_swatch = |hex: &str| {
        let safe = hex.trim_start_matches('#');
        let class_name = format!("color-swatch-{safe}");
        let btn = gtk4::Button::builder()
            .width_request(24)
            .height_request(24)
            .tooltip_text(hex)
            .css_classes(["color-swatch", &class_name])
            .build();
        let css = gtk4::CssProvider::new();
        css.load_from_data(&format!(
            ".{class_name} {{ background-color: {hex}; background-image: none; }}"
        ));
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        btn
    };

    let default_colors: &[&str] = &[
        "#99c1f1", "#8ff0a4", "#f9f06b", "#ffbe6f", "#f66151", "#dc8add", "#cdab8f", "#ffffff",
        "#77767b", "#62a0ea", "#57e389", "#f8e45c", "#ffa348", "#ed333b", "#c061cb", "#b5835a",
        "#f6f5f4", "#5e5c64", "#3584e4", "#33d17a", "#f6d32d", "#ff7800", "#e01b24", "#9141ac",
        "#986a44", "#deddda", "#3d3846", "#1c71d8", "#2ec27e", "#f5c211", "#e66100", "#c01c28",
        "#813d9c", "#865e3c", "#c0bfbc", "#241f31", "#1a5fb4", "#26a269", "#e5a50a", "#c64600",
        "#a51d2d", "#613583", "#63452c", "#9a9996", "#000000",
    ];

    let recent_colors: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    let push_recent = Rc::new({
        let recent_colors = Rc::clone(&recent_colors);
        move |hex: &str| {
            let mut list = recent_colors.borrow_mut();
            list.retain(|c| !c.eq_ignore_ascii_case(hex));
            list.insert(0, hex.to_string());
            list.truncate(9);
        }
    });

    let i18n_dialog = Rc::clone(i18n);
    let open_custom_color_window = {
        let rec_custom = Rc::clone(record_snapshot);
        let window_parent = window.clone();
        let push_recent = Rc::clone(&push_recent);
        move |is_fg: bool, buf: gtk4::TextBuffer, tv: gtk4::TextView, rebuild_ref: RebuildFn| {
            let dlg = adw::Window::builder()
                .title(i18n_dialog.t("color.choose_title"))
                .transient_for(&window_parent)
                .modal(true)
                .default_width(480)
                .default_height(380)
                .resizable(true)
                .build();

            let toolbar = adw::ToolbarView::new();
            let header = adw::HeaderBar::builder()
                .show_end_title_buttons(false)
                .build();
            let cancel_btn = gtk4::Button::builder()
                .label(i18n_dialog.t("color.cancel"))
                .build();
            let select_btn = gtk4::Button::builder()
                .label(i18n_dialog.t("color.select"))
                .css_classes(["suggested-action"])
                .build();
            header.pack_start(&cancel_btn);
            header.pack_end(&select_btn);
            toolbar.add_top_bar(&header);

            #[allow(deprecated)]
            let chooser = gtk4::ColorChooserWidget::builder()
                .use_alpha(false)
                .show_editor(true)
                .hexpand(true)
                .vexpand(true)
                .margin_top(16)
                .margin_bottom(16)
                .margin_start(16)
                .margin_end(16)
                .build();
            #[allow(deprecated)]
            chooser.set_rgba(&gtk4::gdk::RGBA::new(0.21, 0.52, 0.89, 1.0));
            toolbar.set_content(Some(&chooser));
            dlg.set_content(Some(&toolbar));

            {
                let d = dlg.clone();
                let t = tv.clone();
                cancel_btn.connect_clicked(move |_| {
                    d.close();
                    t.grab_focus();
                });
            }
            {
                let d = dlg.clone();
                let ch = chooser.clone();
                let pr = Rc::clone(&push_recent);
                let rec_c = Rc::clone(&rec_custom);
                select_btn.connect_clicked(move |_| {
                    #[allow(deprecated)]
                    let rgba = ch.rgba();
                    let r = (rgba.red() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let g = (rgba.green() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let bl = (rgba.blue() * 255.0).round().clamp(0.0, 255.0) as u8;
                    let hex = format!("#{r:02x}{g:02x}{bl:02x}");

                    pr(&hex);
                    if is_fg {
                        buffer_adapter::apply_foreground(&buf, &hex);
                    } else {
                        buffer_adapter::apply_background(&buf, &hex);
                    }
                    rec_c();
                    if let Some(ref f) = *rebuild_ref.borrow() {
                        f();
                    }
                    d.close();
                    tv.grab_focus();
                });
            }

            dlg.present();
        }
    };
    let open_custom_color_window = Rc::new(open_custom_color_window);

    let fg_pop = gtk4::Popover::new();
    let bg_pop = gtk4::Popover::new();

    let rebuild_color_popovers: RebuildFn = Rc::new(RefCell::new(None));
    let rebuild_impl: Rc<dyn Fn()> = {
        let fg_pop = fg_pop.clone();
        let bg_pop = bg_pop.clone();
        let buf_fg = buffer.clone();
        let buf_bg = buffer.clone();
        let tv_fg = text_view.clone();
        let tv_bg = text_view.clone();
        let recent_colors = Rc::clone(&recent_colors);
        let push_recent = Rc::clone(&push_recent);
        let open_custom = Rc::clone(&open_custom_color_window);
        let rebuild_self = Rc::clone(&rebuild_color_popovers);
        let rec_rb = Rc::clone(record_snapshot);
        let lbl_recent = i18n.t("color.recent").to_string();
        let lbl_remove_fg = i18n.t("color.remove_fg").to_string();
        let lbl_remove_bg = i18n.t("color.remove_bg").to_string();
        let lbl_custom = i18n.t("color.custom").to_string();

        Rc::new(move || {
            let recents = recent_colors.borrow().clone();

            let build_palette =
                |is_fg: bool, pop: &gtk4::Popover, buf: &gtk4::TextBuffer, tv: &gtk4::TextView| {
                    let container = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Vertical)
                        .spacing(6)
                        .margin_top(8)
                        .margin_bottom(8)
                        .margin_start(8)
                        .margin_end(8)
                        .build();

                    if !recents.is_empty() {
                        container.append(
                            &gtk4::Label::builder()
                                .label(lbl_recent.as_str())
                                .xalign(0.0)
                                .css_classes(["caption", "dim-label"])
                                .build(),
                        );
                        let recent_grid = gtk4::Grid::builder()
                            .row_spacing(4)
                            .column_spacing(4)
                            .build();
                        for (i, hex) in recents.iter().enumerate() {
                            let swatch = make_color_swatch(hex);
                            let b = buf.clone();
                            let t = tv.clone();
                            let p = pop.clone();
                            let hex_owned = hex.clone();
                            let pr = Rc::clone(&push_recent);
                            let rf = Rc::clone(&rebuild_self);
                            swatch.connect_clicked(move |_| {
                                pr(&hex_owned);
                                if is_fg {
                                    buffer_adapter::apply_foreground(&b, &hex_owned);
                                } else {
                                    buffer_adapter::apply_background(&b, &hex_owned);
                                }
                                p.popdown();
                                if let Some(ref f) = *rf.borrow() {
                                    f();
                                }
                                t.grab_focus();
                            });
                            recent_grid.attach(&swatch, (i % 9) as i32, (i / 9) as i32, 1, 1);
                        }
                        container.append(&recent_grid);
                        container.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
                    }

                    let grid = gtk4::Grid::builder()
                        .row_spacing(4)
                        .column_spacing(4)
                        .build();

                    for (i, hex) in default_colors.iter().enumerate() {
                        let swatch = make_color_swatch(hex);
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let hex_owned = (*hex).to_string();
                        let pr = Rc::clone(&push_recent);
                        let rf = Rc::clone(&rebuild_self);
                        swatch.connect_clicked(move |_| {
                            pr(&hex_owned);
                            if is_fg {
                                buffer_adapter::apply_foreground(&b, &hex_owned);
                            } else {
                                buffer_adapter::apply_background(&b, &hex_owned);
                            }
                            p.popdown();
                            if let Some(ref f) = *rf.borrow() {
                                f();
                            }
                            t.grab_focus();
                        });
                        grid.attach(&swatch, (i % 9) as i32, (i / 9) as i32, 1, 1);
                    }
                    container.append(&grid);

                    let actions = gtk4::Box::builder()
                        .orientation(gtk4::Orientation::Horizontal)
                        .spacing(6)
                        .margin_top(2)
                        .build();

                    let clear_btn = gtk4::Button::builder()
                        .label(if is_fg {
                            lbl_remove_fg.as_str()
                        } else {
                            lbl_remove_bg.as_str()
                        })
                        .css_classes(["flat"])
                        .hexpand(true)
                        .build();
                    {
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let rec_c = Rc::clone(&rec_rb);
                        clear_btn.connect_clicked(move |_| {
                            buffer_adapter::clear_color(&b, if is_fg { "fg:" } else { "bg:" });
                            rec_c();
                            p.popdown();
                            t.grab_focus();
                        });
                    }

                    let add_btn = gtk4::Button::builder()
                        .label(lbl_custom.as_str())
                        .css_classes(["flat"])
                        .build();
                    {
                        let b = buf.clone();
                        let t = tv.clone();
                        let p = pop.clone();
                        let oc = Rc::clone(&open_custom);
                        let rf = Rc::clone(&rebuild_self);
                        add_btn.connect_clicked(move |_| {
                            p.popdown();
                            oc(is_fg, b.clone(), t.clone(), Rc::clone(&rf));
                        });
                    }

                    actions.append(&clear_btn);
                    actions.append(&add_btn);
                    container.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
                    container.append(&actions);

                    pop.set_child(Some(&container));
                };

            build_palette(true, &fg_pop, &buf_fg, &tv_fg);
            build_palette(false, &bg_pop, &buf_bg, &tv_bg);
        })
    };
    *rebuild_color_popovers.borrow_mut() = Some(Rc::clone(&rebuild_impl));
    rebuild_impl();

    // Static color indicator bars (like Google Docs: "A" with bar underneath).
    let make_color_bar = |initial_hex: &str, class_name: &str| {
        let bar = gtk4::Box::builder()
            .width_request(16)
            .height_request(3)
            .halign(gtk4::Align::Center)
            .css_classes([class_name])
            .build();
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(&format!(
            ".{class_name} {{ background-color: {initial_hex}; border-radius: 1px; }}"
        ));
        if let Some(display) = gtk4::gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
            );
        }
        bar
    };

    let fg_bar = make_color_bar("currentColor", "folium-fg-indicator");
    let fg_child = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(1)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .build();
    fg_child.append(
        &gtk4::Label::builder()
            .use_markup(true)
            .label("<b>A</b>")
            .build(),
    );
    fg_child.append(&fg_bar);

    let btn_fg = gtk4::MenuButton::builder()
        .child(&fg_child)
        .tooltip_text(i18n.t("toolbar.fg_color"))
        .css_classes(["flat", "circular"])
        .popover(&fg_pop)
        .build();

    let bg_bar = make_color_bar("transparent", "folium-bg-indicator");
    let bg_child = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(1)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .build();
    bg_child.append(&gtk4::Image::from_icon_name("document-edit-symbolic"));
    bg_child.append(&bg_bar);

    let btn_bg = gtk4::MenuButton::builder()
        .child(&bg_child)
        .tooltip_text(i18n.t("toolbar.bg_color"))
        .css_classes(["flat", "circular"])
        .popover(&bg_pop)
        .build();

    (btn_fg, btn_bg)
}
