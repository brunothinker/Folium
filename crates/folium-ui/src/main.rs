mod buffer_adapter;
mod i18n;
mod shortcuts;
mod state;
mod ui;
mod window;

use adw::prelude::*;
use libadwaita as adw;

const APP_ID: &str = "io.github.brunothinker.Folium";

fn main() {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: set at the start of main, before any other threads exist.
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo")
        };
    }
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(window::build_ui);
    app.run();
}
