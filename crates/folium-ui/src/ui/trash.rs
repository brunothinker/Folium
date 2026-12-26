use gtk4::prelude::*;
use libadwaita as adw;

use crate::buffer_adapter;
use crate::i18n::I18n;

pub struct TrashView {
    pub toolbar: adw::NavigationSplitView,
    pub search_entry: gtk4::SearchEntry,
    pub sort_btn: gtk4::MenuButton,
    pub list: gtk4::ListBox,
    pub restore_all_btn: gtk4::Button,
    pub empty_btn: gtk4::Button,
    pub close_btn: gtk4::Button,
    pub settings_btn: gtk4::Button,
    pub preview_stack: gtk4::Stack,
    pub preview_title: gtk4::Label,
    pub preview_meta: gtk4::Label,
    pub preview_buffer: gtk4::TextBuffer,
    pub preview_restore_btn: gtk4::Button,
    pub preview_delete_btn: gtk4::Button,
}

pub fn build_trash_view(i18n: &I18n) -> TrashView {
    // Sidebar (left page) — same structure, background, and full-height border as the main sidebar
    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::builder()
        .show_title(false)
        .show_end_title_buttons(false)
        .build();

    let header_title = gtk4::Label::builder()
        .label(i18n.t("trash.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
        .build();
    sidebar_header.pack_start(&header_title);
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_actions = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_top(4)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();

    let close_btn_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk4::Align::Center)
        .build();
    close_btn_box.append(
        &gtk4::Image::builder()
            .icon_name("pan-start-symbolic")
            .pixel_size(14)
            .build(),
    );
    close_btn_box.append(&gtk4::Label::new(Some(i18n.t("trash.close"))));
    let close_btn = gtk4::Button::builder()
        .child(&close_btn_box)
        .valign(gtk4::Align::Center)
        .build();
    sidebar_header.pack_end(&close_btn);

    let restore_all_btn = gtk4::Button::builder()
        .label(i18n.t("trash.restore_all_btn"))
        .hexpand(true)
        .build();

    let empty_btn = gtk4::Button::builder()
        .label(i18n.t("trash.empty_btn"))
        .hexpand(true)
        .css_classes(["destructive-action"])
        .build();

    sidebar_actions.set_homogeneous(true);
    sidebar_actions.append(&restore_all_btn);
    sidebar_actions.append(&empty_btn);

    let search_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_start(12)
        .margin_end(12)
        .margin_top(2)
        .margin_bottom(8)
        .build();

    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("trash.search_placeholder"))
        .hexpand(true)
        .build();

    let sort_btn = gtk4::MenuButton::builder()
        .icon_name("view-sort-descending-symbolic")
        .tooltip_text(i18n.t("sidebar.sort"))
        .css_classes(["flat"])
        .build();

    search_row.append(&search_entry);
    search_row.append(&sort_btn);

    let list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::Single)
        .valign(gtk4::Align::Start)
        .css_classes(["navigation-sidebar", "trash-list"])
        .margin_top(4)
        .margin_bottom(12)
        .margin_start(6)
        .margin_end(6)
        .build();

    let list_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&list)
        .vexpand(true)
        .hexpand(false)
        .build();

    let settings_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .build();
    settings_btn_content.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    settings_btn_content.append(&gtk4::Label::new(Some(i18n.t("settings.title"))));
    let settings_btn = gtk4::Button::builder()
        .child(&settings_btn_content)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .css_classes(["flat"])
        .margin_start(8)
        .margin_end(8)
        .margin_top(6)
        .margin_bottom(6)
        .build();

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .build();
    sidebar_footer.append(&settings_btn);

    let sidebar_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_box.append(&search_row);
    sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_box.append(&sidebar_actions);
    sidebar_box.append(&list_scroll);
    sidebar_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_box.append(&sidebar_footer);

    sidebar_toolbar.set_content(Some(&sidebar_box));

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("trash.title"))
        .child(&sidebar_toolbar)
        .build();

    // Content (right page) — read-only preview with its own HeaderBar
    let content_toolbar = adw::ToolbarView::new();
    let content_header = adw::HeaderBar::builder()
        .show_title(false)
        .show_start_title_buttons(false)
        .build();
    content_toolbar.add_top_bar(&content_header);

    let preview_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .hexpand(true)
        .vexpand(true)
        .build();

    let empty_preview = adw::StatusPage::builder()
        .icon_name("user-trash-symbolic")
        .title(i18n.t("trash.preview_empty_title"))
        .description(i18n.t("trash.preview_empty_desc"))
        .build();
    preview_stack.add_named(&empty_preview, Some("empty"));

    let preview_title = gtk4::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .css_classes(["title-3"])
        .build();

    let preview_meta = gtk4::Label::builder()
        .xalign(0.0)
        .css_classes(["caption", "dim-label"])
        .build();

    let title_col = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .build();
    title_col.append(&preview_title);
    title_col.append(&preview_meta);

    let preview_restore_btn = gtk4::Button::builder()
        .label(i18n.t("trash.restore"))
        .css_classes(["suggested-action"])
        .valign(gtk4::Align::Center)
        .build();

    let preview_delete_btn = gtk4::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(i18n.t("trash.delete_perm"))
        .css_classes(["flat", "destructive-action", "circular"])
        .valign(gtk4::Align::Center)
        .build();

    let preview_header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(16)
        .margin_bottom(12)
        .margin_start(24)
        .margin_end(20)
        .build();
    preview_header.append(&title_col);
    preview_header.append(&preview_restore_btn);
    preview_header.append(&preview_delete_btn);

    let preview_buffer = gtk4::TextBuffer::new(None);
    buffer_adapter::init_tag_table(&preview_buffer.tag_table());
    let preview_text_view = gtk4::TextView::builder()
        .buffer(&preview_buffer)
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .top_margin(84)
        .bottom_margin(84)
        .left_margin(84)
        .right_margin(84)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["folium-page-view"])
        .build();

    let preview_card = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .halign(gtk4::Align::Center)
        .width_request(1191)
        .css_classes(["folium-page"])
        .margin_top(28)
        .margin_bottom(32)
        .margin_start(32)
        .margin_end(32)
        .vexpand(true)
        .hexpand(true)
        .build();
    preview_card.append(&preview_header);
    preview_card.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    preview_card.append(&preview_text_view);

    let preview_scroll = gtk4::ScrolledWindow::builder()
        .child(&preview_card)
        .vexpand(true)
        .hexpand(true)
        .overlay_scrolling(false)
        .vscrollbar_policy(gtk4::PolicyType::Always)
        .build();

    preview_stack.add_named(&preview_scroll, Some("preview"));
    preview_stack.set_visible_child_name("empty");

    content_toolbar.set_content(Some(&preview_stack));

    let content_page = adw::NavigationPage::builder()
        .title(i18n.t("trash.title"))
        .child(&content_toolbar)
        .build();

    let split_view = adw::NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .min_sidebar_width(360.0)
        .max_sidebar_width(360.0)
        .vexpand(true)
        .hexpand(true)
        .build();

    TrashView {
        toolbar: split_view,
        search_entry,
        sort_btn,
        list,
        restore_all_btn,
        empty_btn,
        close_btn,
        settings_btn,
        preview_stack,
        preview_title,
        preview_meta,
        preview_buffer,
        preview_restore_btn,
        preview_delete_btn,
    }
}
