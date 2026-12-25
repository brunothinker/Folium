use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::I18n;

pub struct TrashView {
    pub toolbar: adw::ToolbarView,
    pub list: gtk4::ListBox,
    pub empty_btn: gtk4::Button,
    pub close_btn: gtk4::Button,
}

pub fn build_trash_view(i18n: &I18n) -> TrashView {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(false).build();
    toolbar.add_top_bar(&header);

    let card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .css_classes(["card"])
        .spacing(0)
        .margin_top(36)
        .margin_bottom(24)
        .margin_start(32)
        .margin_end(32)
        .valign(gtk4::Align::Start)
        .build();

    let card_header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(12)
        .build();

    let card_title = gtk4::Label::builder()
        .label(i18n.t("trash.title"))
        .css_classes(["title-4"])
        .xalign(0.0)
        .hexpand(true)
        .build();

    let empty_btn = gtk4::Button::builder()
        .label(i18n.t("trash.empty_btn"))
        .css_classes(["destructive-action"])
        .build();

    let close_btn = gtk4::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text(i18n.t("trash.close"))
        .css_classes(["flat", "circular"])
        .build();

    card_header.append(&card_title);
    card_header.append(&empty_btn);
    card_header.append(&close_btn);

    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["boxed-list"])
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();

    card.append(&card_header);
    card.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    card.append(&list);

    let clamp = adw::Clamp::builder()
        .maximum_size(680)
        .child(&card)
        .build();
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&clamp)
        .vexpand(true)
        .build();
    toolbar.set_content(Some(&scroll));

    TrashView {
        toolbar,
        list,
        empty_btn,
        close_btn,
    }
}
