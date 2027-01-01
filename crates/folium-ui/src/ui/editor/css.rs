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
        popover.folium-menu > contents,
        .folium-page-view popover.menu > contents {
            min-width: 210px;
            padding: 6px;
            border-radius: 12px;
        }
        popover.folium-menu modelbutton,
        .folium-page-view popover.menu modelbutton,
        popover.folium-menu button.flat {
            min-height: 32px;
            padding: 0 10px;
            border-radius: 6px;
            font-weight: normal;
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
            background-color: rgba(255, 255, 255, 0.1);
            color: inherit;
        }
        menubutton.toolbar-active {
            background-color: transparent;
            color: inherit;
        }
        menubutton.toolbar-active > button {
            background-color: rgba(255, 255, 255, 0.1);
            color: inherit;
            border-radius: 9999px;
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
        

        entry.folium-inline-rename,
        entry.folium-inline-rename:focus,
        entry.folium-inline-rename:focus-within {
            border-top-width: 0;
            border-bottom-width: 0;
            outline-style: none;
            box-shadow: none;
        }
        .sidebar-compact entry.folium-inline-rename,
        .sidebar-compact .folium-sidebar entry.folium-inline-rename {
            min-height: 22px;
            padding: 0 6px;
            margin: 0;
            font-size: 0.90em;
        }
        .sidebar-medium entry.folium-inline-rename,
        .sidebar-medium .folium-sidebar entry.folium-inline-rename {
            min-height: 26px;
            padding: 0 6px;
            margin: 0;
            font-size: 1.00em;
        }
        .sidebar-large entry.folium-inline-rename,
        .sidebar-large .folium-sidebar entry.folium-inline-rename {
            min-height: 30px;
            padding: 0 8px;
            margin: 0;
            font-size: 1.12em;
        }


        .folium-tree-row > box.header > box.title {
            min-width: 0;
            padding: 0;
            margin: 0;
        }
        .folium-tree-row > box.header > box.title > label.title {
            opacity: 0;
            min-width: 0;
            min-height: 0;
            font-size: 0;
        }
        .folium-rename-stack {
            margin: 0;
            padding: 0;
        }
        .folium-rename-stack entry.folium-inline-rename {
            min-height: 0;
            padding: 0 4px;
            margin: 0;
        }
        .folium-title-entry {
            background-color: transparent;
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: 6px;
            box-shadow: none;
            transition: border-color 120ms ease, background-color 120ms ease;
        }
        .folium-title-entry:hover {
            border-color: alpha(@window_fg_color, 0.24);
            background-color: alpha(@window_fg_color, 0.03);
        }
        .folium-title-entry:focus-within {
            border-color: alpha(@window_fg_color, 0.35);
            background-color: alpha(@window_fg_color, 0.05);
        }
        .folium-tabs-header {
            background-color: @sidebar_bg_color;
            box-shadow: inset 0 -1px @borders;
            min-height: 46px;
            padding: 0 0 0 4px;
        }
        .folium-tabs-hscrollbar {
            background-color: transparent;
            border: none;
            min-height: 6px;
            margin: 0 16px 0 0;
            padding: 2px 0;
        }
        .folium-tabs-hscrollbar trough {
            background-color: transparent;
            border-radius: 99px;
            border: none;
            min-height: 4px;
            margin: 0;
            padding: 0;
        }
        .folium-tabs-hscrollbar slider {
            min-height: 4px;
            min-width: 28px;
            border-radius: 99px;
            border: none;
            margin: 0;
            padding: 0;
            background-color: alpha(@window_fg_color, 0.28);
            transition: background-color 120ms ease, min-height 120ms ease;
        }
        .folium-tabs-hscrollbar:hover slider,
        .folium-tabs-hscrollbar slider:hover {
            min-height: 5px;
            background-color: alpha(@window_fg_color, 0.50);
        }
        navigation-split-view > .sidebar-pane,
        overlay-split-view > .sidebar-pane {
            box-shadow: none;
            border-right: 1px solid @borders;
        }
        .folium-rail-top {
            min-height: 46px;
            box-shadow: inset 0 -1px @borders;
        }
        .folium-rail-btn {
            min-width: 32px;
            min-height: 32px;
            padding: 0;
        }

        .folium-note-cards-header {
            font-weight: 700;
            font-size: 1.05em;
            opacity: 1;
            padding: 0 12px;
        }
        .folium-note-cards-rail button {
            min-width: 22px;
            min-height: 22px;
            padding: 0;
        }
        .folium-note-cards-rail {
            background-color: transparent;
            border: none;
        }
        .folium-note-card {
            background-color: @window_bg_color;
            border: 1px solid alpha(@window_fg_color, 0.10);
            border-radius: 10px;
            padding: 10px 10px;
            transition: border-color 140ms ease, background-color 140ms ease, opacity 120ms ease, box-shadow 140ms ease;
        }
        .folium-note-card:hover {
            border-color: alpha(@window_fg_color, 0.25);
        }
        .folium-note-cards-rail-dragging .folium-note-card:not(.folium-note-card-dragging) {
            opacity: 0.52;
        }
        .folium-note-card-dragging {
            opacity: 1.0;
            border: 2px solid alpha(@window_fg_color, 0.92);
            background-color: alpha(@window_fg_color, 0.14);
            box-shadow: 0 8px 18px alpha(black, 0.35);
            transform: scale(1.02);
            transition: none;
        }
        .folium-note-card-active {
            border: 1.5px solid alpha(@window_fg_color, 0.55);
            background-color: alpha(@window_fg_color, 0.07);
        }
        .folium-note-card-title {
            font-weight: 600;
            font-size: 1em;
        }
        .folium-note-card-sep {
            background-color: alpha(@window_fg_color, 0.10);
            min-height: 1px;
        }
        .folium-note-card-meta-box {
            margin-top: 2px;
        }
        .folium-note-card-meta {
            font-size: 0.78em;
            opacity: 0.68;
        }
        .folium-tab-sep {
            background-color: alpha(@window_fg_color, 0.14);
            min-width: 1px;
            margin-top: 8px;
            margin-bottom: 8px;
        }
        .folium-tab {
            border-radius: 7px;
            padding: 0 4px;
            min-width: 140px;
            background-color: transparent;
            transition: background-color 120ms ease;
        }
        .folium-tab:hover {
            background-color: rgba(255, 255, 255, 0.06);
        }
        .folium-tab-active,
        .folium-tab-active:hover {
            background-color: rgba(255, 255, 255, 0.1);
            color: inherit;
        }
        .folium-tab button {
            background: transparent;
            border: none;
            box-shadow: none;
            min-height: 32px;
            color: inherit;
        }
        .folium-tab .folium-tab-open {
            padding: 0 8px 0 12px;
            font-weight: 500;
            font-size: 0.95em;
        }
        .folium-tab .folium-tab-close {
            min-width: 24px;
            min-height: 24px;
            padding: 0;
            margin-right: 4px;
            border-radius: 4px;
            opacity: 0;
            transition: opacity 120ms ease;
        }
        .folium-tab-active .folium-tab-close,
        .folium-tab:hover .folium-tab-close {
            opacity: 0.6;
        }
        .folium-tab .folium-tab-close:hover {
            background-color: transparent;
            opacity: 1.0;
        }
        .folium-code-block {
            background-color: alpha(@window_fg_color, 0.04);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: 8px;
        }
        .folium-code-lang {
            background-color: transparent;
            border: none;
            box-shadow: none;
            padding: 0;
            min-height: 0;
        }
        .folium-code-view, .folium-code-view text {
            background-color: transparent;
        }
        .folium-info-list label {
            caret-color: transparent;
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
