//! Headless surface tests: the app is built through Tauri's
//! documented test route (`tauri::test` — mock builder, mock
//! context, noop assets, `MockRuntime`) and its commands are
//! invoked through real IPC requests (`get_ipc_response`), with
//! assertions on the deserialized results. No window is shown, no
//! display server is involved, and no port is opened.

use std::sync::Mutex;

use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::webview::InvokeRequest;
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::{WebviewWindow, WebviewWindowBuilder};
use tauri_desktop_app_core::ItemStore;
use tauri_desktop_app_surface::ItemView;

/// Build the app under the mock runtime with the same managed
/// state and command handler as `run()`, plus its main webview.
/// The context is the app's real generated context
/// (`generate_context!` over `tauri.conf.json` + capabilities +
/// the app-command permission), not `mock_context`: the mock
/// context's runtime authority is empty, so every command — app
/// commands included — is refused (`Plugin not found`).
fn build_test_app() -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
    let app = mock_builder()
        .manage(Mutex::new(ItemStore::new()))
        .invoke_handler(tauri::generate_handler![
            tauri_desktop_app_surface::commands::list_items,
            tauri_desktop_app_surface::commands::add_item
        ])
        .build(tauri::generate_context!())
        .expect("failed to build mock app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("failed to build mock webview");
    (app, webview)
}

/// Invoke one command through IPC and deserialize the response
/// body (or the error body) as JSON.
fn invoke(
    webview: &WebviewWindow<MockRuntime>,
    cmd: &str,
    body: InvokeBody,
) -> Result<serde_json::Value, serde_json::Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost".parse().expect("test url parses"),
        body,
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    // get_ipc_response's Ok side is an InvokeResponseBody (deserialize
    // it); its Err side is already the error payload as a JSON value.
    get_ipc_response(webview, request)
        .map(|body| body.deserialize::<serde_json::Value>().expect("response is JSON"))
        .map_err(|value| value)
}

#[test]
fn list_items_starts_empty() {
    let (_app, webview) = build_test_app();
    let response = invoke(&webview, "list_items", InvokeBody::default()).expect("list_items ok");
    assert_eq!(response, serde_json::json!([]));
}

#[test]
fn add_item_then_list_items_round_trips_through_ipc() {
    let (_app, webview) = build_test_app();
    let added = invoke(
        &webview,
        "add_item",
        InvokeBody::Json(serde_json::json!({ "name": "alpha" })),
    )
    .expect("add_item ok");
    assert_eq!(added, serde_json::json!({ "id": 1, "name": "alpha" }));
    let view: ItemView = serde_json::from_value(added).expect("response is an ItemView");
    assert_eq!(view, ItemView { id: 1, name: "alpha".to_string() });

    let listed = invoke(&webview, "list_items", InvokeBody::default()).expect("list_items ok");
    assert_eq!(listed, serde_json::json!([{ "id": 1, "name": "alpha" }]));
}

#[test]
fn add_item_rejects_an_empty_name_through_ipc() {
    let (_app, webview) = build_test_app();
    let error = invoke(
        &webview,
        "add_item",
        InvokeBody::Json(serde_json::json!({ "name": "   " })),
    )
    .expect_err("empty name must be an IPC error");
    assert_eq!(error, serde_json::json!("item name is empty"));

    // The rejection left the store unchanged.
    let listed = invoke(&webview, "list_items", InvokeBody::default()).expect("list_items ok");
    assert_eq!(listed, serde_json::json!([]));
}
