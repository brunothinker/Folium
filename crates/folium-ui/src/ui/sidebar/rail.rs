use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;

use crate::i18n::I18n;

pub struct CollapsedRail {
    pub root: gtk4::Box,
    pub trash_row: gtk4::Box,
    pub footer_row: gtk4::Box,
}

fn load_logo_image(size: i32) -> gtk4::Image {
    let bytes = include_bytes!("../../../../../resources/icons/folium_icon.png");
    let gbytes = glib::Bytes::from_static(bytes);
    if let Ok(texture) = gdk::Texture::from_bytes(&gbytes) {
        let img = gtk4::Image::from_paintable(Some(&texture));
        img.set_pixel_size(size);
        img
    } else {
        gtk4::Image::builder()
            .icon_name("text-editor-symbolic")
            .pixel_size(size)
            .build()
    }
}

/// Builds the narrow collapsed sidebar rail: logo/expand at top (46px),
/// trash inside a toolbar-matched row with a bottom separator, and settings in the footer.
pub fn build_collapsed_rail(
    i18n: &I18n,
    expand_tooltip: &str,
    on_expand: Rc<dyn Fn()>,
    on_trash: Rc<dyn Fn()>,
    on_settings: Rc<dyn Fn()>,
) -> CollapsedRail {
    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["folium-sidebar", "folium-sidebar-rail"])
        .build();

    let top_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Fill)
        .valign(gtk4::Align::Start)
        .vexpand(false)
        .css_classes(["folium-rail-top"])
        .build();

    let icon_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .transition_duration(120)
        .build();
    let logo_img = load_logo_image(24);
    let expand_icon = gtk4::Image::builder()
        .icon_name("sidebar-show-symbolic")
        .pixel_size(18)
        .build();
    icon_stack.add_named(&logo_img, Some("logo"));
    icon_stack.add_named(&expand_icon, Some("expand"));
    icon_stack.set_visible_child_name("logo");

    let expand_btn = gtk4::Button::builder()
        .child(&icon_stack)
        .tooltip_text(expand_tooltip)
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .vexpand(true)
        .css_classes(["flat", "folium-rail-btn"])
        .build();

    let motion = gtk4::EventControllerMotion::new();
    let stack_enter = icon_stack.clone();
    motion.connect_enter(move |_, _, _| {
        stack_enter.set_visible_child_name("expand");
    });
    let stack_leave = icon_stack.clone();
    motion.connect_leave(move |_| {
        stack_leave.set_visible_child_name("logo");
    });
    expand_btn.add_controller(motion);

    let on_expand_c = Rc::clone(&on_expand);
    expand_btn.connect_clicked(move |_| on_expand_c());

    top_box.append(&expand_btn);
    root.append(&top_box);

    let trash_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    let trash_btn = gtk4::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(i18n.t("sidebar.trash"))
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .css_classes(["flat", "sidebar-trash-btn", "folium-rail-btn"])
        .build();
    let on_trash_c = Rc::clone(&on_trash);
    trash_btn.connect_clicked(move |_| on_trash_c());
    trash_row.append(&trash_btn);
    root.append(&trash_row);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let spacer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    root.append(&spacer);

    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    let footer_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .halign(gtk4::Align::Center)
        .valign(gtk4::Align::Center)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    let settings_btn = gtk4::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text(i18n.t("settings.title"))
        .valign(gtk4::Align::Center)
        .css_classes(["flat", "sidebar-settings-btn"])
        .build();
    let on_settings_c = Rc::clone(&on_settings);
    settings_btn.connect_clicked(move |_| on_settings_c());
    footer_row.append(&settings_btn);
    root.append(&footer_row);

    CollapsedRail {
        root,
        trash_row,
        footer_row,
    }
}
