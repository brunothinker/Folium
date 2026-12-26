pub fn install_editor_css() {
    let page_css = gtk4::CssProvider::new();
    page_css.load_from_data(
        "
        .folium-page {
            background-color: alpha(@view_bg_color, 0.92);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: 12px;
            box-shadow: 0 6px 24px alpha(black, 0.25);
        }
        .folium-page-view, .folium-page-view text {
            background-color: transparent;
        }
        .color-swatch {
            min-width: 24px;
            min-height: 24px;
            padding: 0;
            border-radius: 6px;
            border: 1px solid alpha(@window_fg_color, 0.22);
        }
        .color-swatch:hover {
            border: 1px solid @window_fg_color;
        }
        .toolbar-active {
            background-color: alpha(@accent_bg_color, 0.28);
            color: @accent_color;
        }
        colorchooser {
            min-width: 340px;
            min-height: 280px;
        }
        colorchooser .color-editor,
        colorchooser colorswatch {
            min-height: 22px;
        }
        .sidebar-compact .folium-sidebar .navigation-sidebar,
        .sidebar-compact .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-compact .navigation-sidebar {
            padding: 0;
        }
        .folium-sidebar .navigation-sidebar row,
        .folium-sidebar .navigation-sidebar row:hover,
        .folium-sidebar .navigation-sidebar row:selected,
        .folium-sidebar .navigation-sidebar row:active,
        .active-note-row,
        .active-note-row:hover {
            border-radius: 6px;
        }
        .active-note-row {
            background-color: rgba(255, 255, 255, 0.1);
            color: inherit;
        }
        .active-note-row label,
        .active-note-row image {
            color: inherit;
        }
        .sidebar-compact .navigation-sidebar row,
        .sidebar-compact listbox row {
            min-height: 22px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 1px;
            padding-bottom: 1px;
            font-size: 0.90em;
        }
        .sidebar-compact .navigation-sidebar row > box,
        .sidebar-compact .navigation-sidebar row box.header,
        .sidebar-compact listbox row > box,
        .sidebar-compact listbox row box.header {
            min-height: 22px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row image,
        .sidebar-compact listbox row image {
            -gtk-icon-size: 13px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row label,
        .sidebar-compact listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-compact .navigation-sidebar row button,
        .sidebar-compact listbox row button {
            min-width: 20px;
            min-height: 20px;
            padding: 0;
            margin: 0;
        }
        .sidebar-compact .sidebar-actions {
            margin-top: 2px;
            margin-bottom: 2px;
        }
        .sidebar-compact .sidebar-actions button,
        .sidebar-compact .sidebar-actions menubutton > button,
        .sidebar-compact .sidebar-trash-btn,
        .sidebar-compact .sidebar-settings-btn {
            min-width: 24px;
            min-height: 24px;
            padding: 1px 4px;
            margin: 0;
        }
        .sidebar-compact .sidebar-actions image,
        .sidebar-compact .sidebar-trash-btn image,
        .sidebar-compact .sidebar-settings-btn image {
            -gtk-icon-size: 14px;
        }
        .sidebar-compact .sidebar-actions entry {
            min-height: 24px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 0.90em;
        }
        .sidebar-medium .folium-sidebar .navigation-sidebar,
        .sidebar-medium .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-medium .navigation-sidebar {
            padding: 0;
        }
        .sidebar-medium .navigation-sidebar row,
        .sidebar-medium listbox row {
            min-height: 26px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 2px;
            padding-bottom: 2px;
            font-size: 1.00em;
        }
        .sidebar-medium .navigation-sidebar row > box,
        .sidebar-medium .navigation-sidebar row box.header,
        .sidebar-medium listbox row > box,
        .sidebar-medium listbox row box.header {
            min-height: 26px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row image,
        .sidebar-medium listbox row image {
            -gtk-icon-size: 15px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row label,
        .sidebar-medium listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-medium .navigation-sidebar row button,
        .sidebar-medium listbox row button {
            min-width: 22px;
            min-height: 22px;
            padding: 0;
            margin: 0;
        }
        .sidebar-medium .sidebar-actions {
            margin-top: 2px;
            margin-bottom: 2px;
        }
        .sidebar-medium .sidebar-actions button,
        .sidebar-medium .sidebar-actions menubutton > button,
        .sidebar-medium .sidebar-trash-btn,
        .sidebar-medium .sidebar-settings-btn {
            min-width: 26px;
            min-height: 26px;
            padding: 2px 5px;
            margin: 0;
        }
        .sidebar-medium .sidebar-actions image,
        .sidebar-medium .sidebar-trash-btn image,
        .sidebar-medium .sidebar-settings-btn image {
            -gtk-icon-size: 15px;
        }
        .sidebar-medium .sidebar-actions entry {
            min-height: 26px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 1.00em;
        }
        .sidebar-large .folium-sidebar .navigation-sidebar,
        .sidebar-large .folium-sidebar listbox {
            padding: 0;
        }
        .sidebar-large .navigation-sidebar {
            padding: 0;
        }
        .sidebar-large .navigation-sidebar row,
        .sidebar-large listbox row {
            min-height: 30px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 3px;
            padding-bottom: 3px;
            font-size: 1.12em;
        }
        .sidebar-large .navigation-sidebar row > box,
        .sidebar-large .navigation-sidebar row box.header,
        .sidebar-large listbox row > box,
        .sidebar-large listbox row box.header {
            min-height: 30px;
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row image,
        .sidebar-large listbox row image {
            -gtk-icon-size: 17px;
            margin-top: 0;
            margin-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row label,
        .sidebar-large listbox row label {
            margin-top: 0;
            margin-bottom: 0;
            padding-top: 0;
            padding-bottom: 0;
        }
        .sidebar-large .navigation-sidebar row button,
        .sidebar-large listbox row button {
            min-width: 26px;
            min-height: 26px;
            padding: 0;
            margin: 0;
        }

        /* Trash row action buttons: always keep comfortable click targets in all densities */
        .sidebar-compact .folium-sidebar listbox row button,
        .sidebar-medium .folium-sidebar listbox row button,
        .sidebar-large .folium-sidebar listbox row button,
        .folium-sidebar.sidebar-compact listbox row button,
        .folium-sidebar.sidebar-medium listbox row button,
        .folium-sidebar.sidebar-large listbox row button,
        .folium-sidebar listbox row button.flat,
        .folium-sidebar listbox row button.destructive-action {
            min-height: 30px;
            min-width: 30px;
            padding: 4px 10px;
            border-radius: 6px;
        }
        .sidebar-large .sidebar-actions {
            margin-top: 3px;
            margin-bottom: 3px;
        }
        .sidebar-large .sidebar-actions button,
        .sidebar-large .sidebar-actions menubutton > button,
        .sidebar-large .sidebar-trash-btn,
        .sidebar-large .sidebar-settings-btn {
            min-width: 30px;
            min-height: 30px;
            padding: 3px 6px;
            margin: 0;
        }
        .sidebar-large .sidebar-actions image,
        .sidebar-large .sidebar-trash-btn image,
        .sidebar-large .sidebar-settings-btn image {
            -gtk-icon-size: 17px;
        }
        .sidebar-large .sidebar-actions entry {
            min-height: 30px;
            padding-top: 0;
            padding-bottom: 0;
            font-size: 1.12em;
        }
        


",
    );
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &page_css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
