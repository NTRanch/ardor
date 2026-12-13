//! Binary entry point: run the desktop app through the documented
//! `iced::application` builder (docs.rs `iced` 0.14.0, crate root
//! "Theming" / "Passive Subscriptions" shape). All application
//! logic lives in this surface crate's library; the core crate
//! stays framework-free. The template's test gate never runs this
//! binary — the app is exercised headlessly in tests.
#![forbid(unsafe_code)]

use iced_desktop_app_surface::DesktopApp;

fn main() -> iced::Result {
    iced::application(DesktopApp::demo, DesktopApp::update, DesktopApp::view).run()
}
