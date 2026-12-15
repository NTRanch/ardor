//! Headless surface tests: the app is drawn through ratatui's
//! documented test route — a `Terminal` over a `TestBackend`
//! (docs.rs/ratatui, `backend::TestBackend`: an in-memory backend
//! for integration tests of the entire terminal UI) — and
//! assertions are made on the resulting buffer contents. No real
//! terminal is ever opened.

use gpui_dual_app_core::StoreError;
use gpui_dual_app_surface_tui::TuiApp;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

/// Draw one frame of the app into a 40x8 TestBackend terminal and
/// return the buffer's text (every cell symbol, row by row).
fn draw_text(app: &TuiApp) -> String {
    let backend = TestBackend::new(40, 8);
    let mut terminal = Terminal::new(backend).expect("test terminal constructs");
    terminal
        .draw(|frame| app.render(frame))
        .expect("draw into the in-memory backend succeeds");
    let buffer = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

#[test]
fn frame_renders_the_seeded_items_and_status() {
    let app = TuiApp::new();
    let text = draw_text(&app);
    assert!(text.contains("alpha"), "list shows the first seed: {text}");
    assert!(text.contains("beta"), "list shows the second seed: {text}");
    assert!(
        text.contains("2 item(s)"),
        "status bar shows the count: {text}"
    );
}

#[test]
fn validated_add_appears_in_the_next_frame() {
    let mut app = TuiApp::new();
    app.set_draft("gamma");
    assert_eq!(app.add_draft(), Ok(()));
    assert_eq!(app.store().len_items(), 3);
    assert_eq!(app.draft(), "");
    assert_eq!(app.last_error(), None);
    let text = draw_text(&app);
    assert!(text.contains("gamma"), "list shows the added item: {text}");
    assert!(
        text.contains("3 item(s)"),
        "status bar shows the new count: {text}"
    );
}

#[test]
fn rejected_add_leaves_store_unchanged_and_status_shows_the_error() {
    let mut app = TuiApp::new();
    app.set_draft("");
    assert_eq!(
        app.add_draft(),
        Err(StoreError::InvalidName {
            reason: "name must not be empty"
        })
    );
    assert_eq!(app.store().len_items(), 2);
    let text = draw_text(&app);
    assert!(
        text.contains("error:"),
        "status bar shows the recorded error: {text}"
    );
    assert!(
        !text.contains("gamma"),
        "no phantom item was rendered: {text}"
    );
}

#[test]
fn remove_drops_the_item_from_the_next_frame() {
    let mut app = TuiApp::new();
    let removed = app.remove_by_id(2).expect("seeded item removes");
    assert_eq!(removed.name(), "beta");
    assert_eq!(app.store().len_items(), 1);
    let text = draw_text(&app);
    assert!(!text.contains("beta"), "removed item is gone: {text}");
    assert!(
        text.contains("1 item(s)"),
        "status bar shows the new count: {text}"
    );
}
