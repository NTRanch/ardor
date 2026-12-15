//! Headless surface tests: the app is exercised through GPUI's
//! documented test route (gpui.rs testing guide) — `#[gpui::test]`
//! with a `TestAppContext`, entities driven through the context,
//! and a real window opened on the test platform and read back
//! through a `VisualTestContext`. No display, no GPU: the test
//! platform renders nothing, and assertions are made on entity
//! state — the same factored operations the shipped view uses.

use gpui::{AppContext, TestAppContext, VisualTestContext};
use gpui_dual_app_surface_gpui::GpuiApp;

#[gpui::test]
fn entity_ops_run_on_the_test_context(cx: &mut TestAppContext) {
    let app = cx.new(|_| GpuiApp::new());
    app.update(cx, |app, _cx| {
        assert_eq!(app.store().len_items(), 2);
        app.set_draft("gamma");
        assert_eq!(app.add_draft(), Ok(()));
        assert_eq!(app.store().len_items(), 3);
    });
    let count = app.read_with(cx, |app, _| app.store().len_items());
    assert_eq!(count, 3);
    app.update(cx, |app, _cx| {
        let removed = app.remove_by_id(1).expect("seeded item removes");
        assert_eq!(removed.name(), "alpha");
    });
    let names: Vec<String> = app.read_with(cx, |app, _| {
        app.store()
            .list()
            .iter()
            .map(|i| i.name().to_owned())
            .collect()
    });
    assert_eq!(names, vec!["beta".to_owned(), "gamma".to_owned()]);
}

#[gpui::test]
async fn window_opens_with_the_app_as_root(cx: &mut TestAppContext) {
    let window = cx
        .update(|cx| cx.open_window(Default::default(), |_, cx| cx.new(|_| GpuiApp::new())))
        .await
        .expect("test window opens");
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut visual).expect("root view present");
    let count = root.read_with(&visual, |app, _| app.store().len_items());
    assert_eq!(count, 2);
    let status = root.read_with(&visual, |app, _| app.status_text());
    assert!(status.contains("2 item(s)"), "status text: {status}");
}
