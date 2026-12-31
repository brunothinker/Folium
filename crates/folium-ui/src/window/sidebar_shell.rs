use std::cell::RefCell;
use std::rc::Rc;

use folium_core::SidebarSize;
use gtk4::prelude::*;
use libadwaita as adw;

use crate::i18n::I18n;
use crate::state::AppState;
use crate::ui::sidebar::apply_nav_split_width;

pub(super) struct SidebarShell {
    pub split_view: adw::NavigationSplitView,
    pub sidebar_list: gtk4::ListBox,
    pub sidebar_empty_zone: gtk4::Box,
    pub sidebar_scroll: gtk4::ScrolledWindow,
    pub sidebar_search_entry: gtk4::SearchEntry,
    pub sidebar_new_note_btn: gtk4::Button,
    pub sidebar_new_folder_btn: gtk4::Button,
    pub sort_popover: gtk4::Popover,
    pub sidebar_trash_btn: gtk4::Button,
    pub sidebar_settings_btn: gtk4::Button,
    pub footer_row: gtk4::Box,
    pub rail_footer_row: gtk4::Box,
    pub top_bars_size_group: gtk4::SizeGroup,
    pub sidebar_page: adw::NavigationPage,
    pub apply_sidebar_size: Rc<dyn Fn(SidebarSize)>,
    pub toggle_sidebar: Rc<dyn Fn()>,
}

pub(super) fn build_sidebar_shell(
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    i18n: &I18n,
) -> SidebarShell {
    // Collapsible sidebar.
    let split_view = adw::NavigationSplitView::builder()
        .sidebar_width_unit(adw::LengthUnit::Px)
        .build();
    apply_nav_split_width(&split_view, state.borrow().config.sidebar_width);

    let sidebar_list = gtk4::ListBox::builder()
        .selection_mode(gtk4::SelectionMode::None)
        .valign(gtk4::Align::Start)
        .css_classes(["navigation-sidebar"])
        .build();
    let sidebar_empty_zone = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .height_request(48)
        .build();
    let sidebar_inner_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .vexpand(true)
        .build();
    sidebar_inner_box.append(&sidebar_list);
    sidebar_inner_box.append(&sidebar_empty_zone);

    let sidebar_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&sidebar_inner_box)
        .vexpand(true)
        .build();

    let sidebar_toolbar = adw::ToolbarView::new();
    let sidebar_header = adw::HeaderBar::builder().show_title(false).build();
    let sidebar_vault_name_label = gtk4::Label::builder()
        .label(i18n.t("app.title"))
        .css_classes(["title-3"])
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .margin_start(14)
        .build();
    let collapse_tip = format!(
        "{} ({})",
        i18n.t("sidebar.collapse"),
        state.borrow().config.shortcuts.toggle_sidebar
    );
    let sidebar_collapse_btn = gtk4::Button::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(&collapse_tip)
        .css_classes(["flat"])
        .build();
    sidebar_header.pack_start(&sidebar_vault_name_label);
    sidebar_header.pack_end(&sidebar_collapse_btn);
    sidebar_toolbar.add_top_bar(&sidebar_header);

    let sidebar_actions_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(8)
        .css_classes(["sidebar-actions"])
        .build();
    let sidebar_search_entry = gtk4::SearchEntry::builder()
        .placeholder_text(i18n.t("sidebar.search_placeholder"))
        .hexpand(true)
        .build();
    let sidebar_new_note_btn = gtk4::Button::builder()
        .icon_name("document-new-symbolic")
        .tooltip_text(i18n.t("home.new_note"))
        .css_classes(["flat"])
        .build();
    let sidebar_new_folder_btn = gtk4::Button::builder()
        .icon_name("folder-new-symbolic")
        .tooltip_text(i18n.t("home.new_folder"))
        .css_classes(["flat"])
        .build();
    let sort_popover = gtk4::Popover::new();
    let sidebar_sort_btn = gtk4::MenuButton::builder()
        .icon_name("view-sort-descending-symbolic")
        .tooltip_text(i18n.t("sidebar.sort"))
        .css_classes(["flat"])
        .popover(&sort_popover)
        .build();

    sidebar_actions_row.append(&sidebar_search_entry);
    sidebar_actions_row.append(&sidebar_sort_btn);
    sidebar_actions_row.append(&sidebar_new_note_btn);
    sidebar_actions_row.append(&sidebar_new_folder_btn);

    let top_bars_size_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Vertical);
    top_bars_size_group.add_widget(&sidebar_actions_row);

    let sidebar_footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_footer.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let trash_btn_content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    trash_btn_content.append(&gtk4::Image::from_icon_name("user-trash-symbolic"));
    trash_btn_content.append(
        &gtk4::Label::builder()
            .label(i18n.t("sidebar.trash"))
            .xalign(0.0)
            .build(),
    );
    let sidebar_trash_btn = gtk4::Button::builder()
        .child(&trash_btn_content)
        .tooltip_text(i18n.t("sidebar.trash"))
        .css_classes(["flat", "sidebar-trash-btn"])
        .hexpand(true)
        .halign(gtk4::Align::Fill)
        .build();

    let sidebar_settings_btn_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .build();
    sidebar_settings_btn_box.append(&gtk4::Image::from_icon_name("emblem-system-symbolic"));
    sidebar_settings_btn_box.append(&gtk4::Label::new(Some(i18n.t("settings.title"))));
    let sidebar_settings_btn = gtk4::Button::builder()
        .child(&sidebar_settings_btn_box)
        .halign(gtk4::Align::Fill)
        .hexpand(true)
        .tooltip_text(i18n.t("settings.title"))
        .css_classes(["flat", "sidebar-settings-btn"])
        .build();

    let footer_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .build();

    footer_row.append(&sidebar_settings_btn);
    sidebar_footer.append(&footer_row);

    let sidebar_content_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    sidebar_content_box.append(&sidebar_actions_row);
    sidebar_content_box.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    sidebar_trash_btn.set_margin_start(8);
    sidebar_trash_btn.set_margin_end(8);
    sidebar_trash_btn.set_margin_top(6);
    sidebar_trash_btn.set_margin_bottom(2);
    sidebar_trash_btn.set_halign(gtk4::Align::Fill);
    sidebar_trash_btn.set_hexpand(true);
    sidebar_content_box.append(&sidebar_trash_btn);
    sidebar_content_box.append(&sidebar_scroll);
    sidebar_content_box.add_css_class("folium-sidebar");
    {
        let motion = gtk4::EventControllerMotion::new();
        let st_enter = Rc::clone(state);
        motion.connect_enter(move |_, _, _| {
            st_enter.borrow_mut().pointer_in_sidebar = true;
        });
        let st_leave = Rc::clone(state);
        motion.connect_leave(move |_| {
            st_leave.borrow_mut().pointer_in_sidebar = false;
        });
        sidebar_content_box.add_controller(motion);
    }
    sidebar_content_box.append(&sidebar_footer);
    sidebar_toolbar.set_content(Some(&sidebar_content_box));

    let apply_sidebar_size: Rc<dyn Fn(SidebarSize)> = {
        let target = window.clone();
        Rc::new(move |size: SidebarSize| {
            target.remove_css_class("sidebar-compact");
            target.remove_css_class("sidebar-medium");
            target.remove_css_class("sidebar-large");
            let cls = match size {
                SidebarSize::Compact => "sidebar-compact",
                SidebarSize::Medium => "sidebar-medium",
                SidebarSize::Large => "sidebar-large",
            };
            target.add_css_class(cls);
        })
    };
    apply_sidebar_size(state.borrow().config.sidebar_size);

    let sidebar_mode_stack = gtk4::Stack::builder()
        .transition_type(gtk4::StackTransitionType::None)
        .hhomogeneous(false)
        .build();
    sidebar_mode_stack.add_named(&sidebar_toolbar, Some("expanded"));

    let apply_collapsed: Rc<dyn Fn(bool)> = {
        let split_c = split_view.clone();
        let stack_c = sidebar_mode_stack.clone();
        let expanded_c = sidebar_toolbar.clone();
        let st_c = Rc::clone(state);
        Rc::new(move |collapsed: bool| {
            if collapsed {
                expanded_c.set_visible(false);
                split_c.set_min_sidebar_width(48.0);
                split_c.set_max_sidebar_width(48.0);
                split_c.set_sidebar_width_fraction(0.0);
                stack_c.set_visible_child_name("collapsed");
            } else {
                expanded_c.set_visible(true);
                let w = st_c.borrow().config.sidebar_width;
                apply_nav_split_width(&split_c, w);
                stack_c.set_visible_child_name("expanded");
            }
        })
    };

    let is_collapsed = Rc::new(RefCell::new(false));
    let toggle_sidebar: Rc<dyn Fn()> = {
        let collapsed_c = Rc::clone(&is_collapsed);
        let apply_c = Rc::clone(&apply_collapsed);
        Rc::new(move || {
            let next = {
                let mut c = collapsed_c.borrow_mut();
                *c = !*c;
                *c
            };
            apply_c(next);
        })
    };

    let expand_tip = format!(
        "{} ({})",
        i18n.t("sidebar.expand"),
        state.borrow().config.shortcuts.toggle_sidebar
    );
    let rail_trash_target = sidebar_trash_btn.clone();
    let rail_settings_target = sidebar_settings_btn.clone();
    let rail = crate::ui::sidebar::rail::build_collapsed_rail(
        i18n,
        &expand_tip,
        Rc::clone(&toggle_sidebar),
        Rc::new(move || rail_trash_target.emit_clicked()),
        Rc::new(move || rail_settings_target.emit_clicked()),
    );
    top_bars_size_group.add_widget(&rail.trash_row);

    let rail_footer_row = rail.footer_row.clone();
    sidebar_mode_stack.add_named(&rail.root, Some("collapsed"));

    let toggle_from_btn = Rc::clone(&toggle_sidebar);
    sidebar_collapse_btn.connect_clicked(move |_| toggle_from_btn());

    apply_collapsed(false);

    let sidebar_page = adw::NavigationPage::builder()
        .title(i18n.t("editor.sidebar_title"))
        .child(&sidebar_mode_stack)
        .build();

    SidebarShell {
        split_view,
        sidebar_list,
        sidebar_empty_zone,
        sidebar_scroll,
        sidebar_search_entry,
        sidebar_new_note_btn,
        sidebar_new_folder_btn,
        sort_popover,
        sidebar_trash_btn,
        sidebar_settings_btn,
        footer_row,
        rail_footer_row,
        top_bars_size_group,
        sidebar_page,
        apply_sidebar_size,
        toggle_sidebar,
    }
}
