//! Desktop entry point: run the GPUI surface.
//!
//! The documented standalone bootstrap (gpui.rs introduction):
//! `gpui_platform::application()` builds the platform application,
//! `run` hands over the root `App` context; `open_window` returns
//! a task, detached with its errors logged. The window's root view
//! is the surface's [`GpuiApp`].
#![forbid(unsafe_code)]

use gpui::prelude::*;
use gpui::{App, Bounds, QuitMode, TaskExt, WindowBounds, WindowOptions, px, size};
use gpui_dual_app_surface_gpui::GpuiApp;
use gpui_platform::application;

fn main() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(500.0), px(400.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| GpuiApp::new()),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
