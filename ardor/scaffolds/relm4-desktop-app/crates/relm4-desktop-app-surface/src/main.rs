//! Binary entry point: seed the core store and run the Relm4
//! app. All component machinery lives in this surface crate's
//! library; the core crate stays framework-free. Running the app
//! needs a display (GTK initialisation) — the template's gate
//! never starts it; the headless tests drive the component's
//! message logic instead (see the library doc).
#![forbid(unsafe_code)]

use relm4::RelmApp;
use relm4_desktop_app_surface::{ItemsApp, demo_store};

fn main() {
    let app = RelmApp::new("relm4.template.desktop-app");
    app.run::<ItemsApp>(demo_store());
}
