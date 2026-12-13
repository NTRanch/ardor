//! Headless surface tests: the app is driven through egui's
//! documented headless route — a fresh `egui::Context`, frames run
//! with `RawInput::default()` (no viewport, no window, no GPU) via
//! `Context::run_ui` — and assertions are made on the returned
//! `FullOutput` and on the app/core state the panel presents.

use egui_desktop_app_core::StoreError;
use egui_desktop_app_surface::DesktopApp;

/// Run one frame of the app's real panel through a headless
/// context and return how many shapes the frame produced.
fn run_frame(app: &mut DesktopApp, ctx: &egui::Context) -> usize {
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.show_panel(ui);
    });
    let shapes = output.shapes.len();
    // The integration contract: a FullOutput's textures delta must
    // be handled (painted) or cleared before it is dropped —
    // dropping one with unapplied deltas panics in epaint. A
    // headless test paints nothing, so it clears intentionally.
    output.textures_delta.clear();
    shapes
}

#[test]
fn frame_renders_the_seeded_items() {
    let mut app = DesktopApp::new();
    let ctx = egui::Context::default();
    let shapes = run_frame(&mut app, &ctx);
    assert!(shapes > 0, "a rendered frame produces shapes");
    assert_eq!(app.store().len_items(), 2);
    assert_eq!(app.last_error(), None);
}

#[test]
fn validated_add_through_the_panel_state() {
    let mut app = DesktopApp::new();
    let ctx = egui::Context::default();
    run_frame(&mut app, &ctx);
    app.set_draft("gamma");
    assert_eq!(app.add_draft(), Ok(()));
    assert_eq!(app.store().len_items(), 3);
    assert_eq!(app.store().get(3).expect("added").name(), "gamma");
    assert_eq!(app.draft(), "");
    assert_eq!(app.last_error(), None);
    // The next frame renders the new state without error.
    let shapes = run_frame(&mut app, &ctx);
    assert!(shapes > 0, "the post-add frame produces shapes");
}

#[test]
fn rejected_add_leaves_store_unchanged_and_records_the_error() {
    let mut app = DesktopApp::new();
    let ctx = egui::Context::default();
    run_frame(&mut app, &ctx);
    app.set_draft("");
    assert_eq!(
        app.add_draft(),
        Err(StoreError::InvalidName {
            reason: "name must not be empty"
        })
    );
    assert_eq!(app.store().len_items(), 2);
    assert!(app.last_error().is_some_and(|e| e.contains("empty")));
    // The error is part of the next rendered frame's state.
    let shapes = run_frame(&mut app, &ctx);
    assert!(shapes > 0, "the error frame produces shapes");
}
