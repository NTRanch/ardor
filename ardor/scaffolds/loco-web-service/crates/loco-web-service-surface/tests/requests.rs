//! Request tests: the surface exercised headlessly through Loco's
//! documented testing route (loco.rs/docs/how-to/request-tests) —
//! `loco_rs::testing::request` boots the app in the test
//! environment and hands the test an in-memory `TestServer`; no
//! port is bound and no server is left running.
//!
//! `#[serial]` on every test: the tests share the controller's
//! process-wide store, so they must not interleave.

use loco_rs::testing::prelude::*;
use loco_web_service_surface::App;
use serial_test::serial;

#[tokio::test]
#[serial]
async fn can_create_and_read_back_an_item() {
    request::<App, _, _>(|request, _ctx| async move {
        let created = request
            .post("/items")
            .json(&serde_json::json!({"name": "first", "note": "note one"}))
            .await;
        created.assert_status_ok();
        let body: serde_json::Value = created.json();
        assert_eq!(body["name"], "first");
        assert_eq!(body["note"], "note one");
        let id = body["id"].as_u64().expect("created item carries an id");

        let fetched = request.get(&format!("/items/{id}")).await;
        fetched.assert_status_ok();
        let fetched_body: serde_json::Value = fetched.json();
        assert_eq!(fetched_body, body);

        let listed = request.get("/items").await;
        listed.assert_status_ok();
        let list_body: serde_json::Value = listed.json();
        assert!(
            list_body
                .as_array()
                .expect("list responds with an array")
                .iter()
                .any(|item| item["id"] == body["id"]),
            "the created item appears in the list"
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn invalid_create_is_a_client_error() {
    request::<App, _, _>(|request, _ctx| async move {
        let refused = request
            .post("/items")
            .json(&serde_json::json!({"name": "   ", "note": "blank name"}))
            .await;
        refused.assert_status_bad_request();
    })
    .await;
}

#[tokio::test]
#[serial]
async fn missing_item_is_not_found() {
    request::<App, _, _>(|request, _ctx| async move {
        let missing = request.get("/items/999999").await;
        missing.assert_status_not_found();
    })
    .await;
}
