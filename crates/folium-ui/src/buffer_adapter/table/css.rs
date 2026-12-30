thread_local! {
    static TABLE_CSS_LOADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn ensure_table_css() {
    TABLE_CSS_LOADED.with(|loaded| {
        if loaded.get() {
            return;
        }
        let Some(display) = gtk4::gdk::Display::default() else {
            return;
        };
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(
            r#"
.folium-table-grid {
    background-color: rgba(255, 255, 255, 0.14);
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 6px;
    padding: 0px;
}
.folium-table-cell {
    background-color: #1f1f1f;
    border: none;
    border-radius: 0px;
}
.folium-table-cell:focus-within {
    background-color: #28282c;
}
.folium-table-cell text {
    background-color: transparent;
    color: #f6f5f4;
}
.folium-table-cell text selection,
.folium-table-cell text selection:focus {
    background-color: alpha(@accent_bg_color, 0.55);
    color: @accent_fg_color;
}
.folium-table-cell.folium-table-cell-selected,
.folium-table-cell.folium-table-cell-selected:focus-within {
    background-color: alpha(@accent_bg_color, 0.35);
}
.folium-table-menu {
    opacity: 0.65;
}
.folium-table-menu:hover {
    opacity: 1.0;
}
"#,
        );
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
        loaded.set(true);
    });
}
