//! Route tests, exercised headlessly through Poem's documented test
//! route: `poem::test::TestClient` (feature `test`) drives the real
//! `build_app` route table in process — no listener, no port.

use poem::{http::StatusCode, test::TestClient};
use poem_web_service_surface::{build_app, new_shared_store};
use serde_json::{Value, json};

fn client() -> TestClient<impl poem::Endpoint> {
    TestClient::new(build_app(new_shared_store()))
}

#[tokio::test]
async fn health_reports_ok() {
    let resp = client().get("/health").send().await;
    resp.assert_status_is_ok();
    resp.assert_json(json!({ "status": "ok" })).await;
}

#[tokio::test]
async fn create_then_get_round_trips() {
    let cli = client();
    let resp = cli
        .post("/items")
        .body_json(&json!({ "name": "alpha", "note": "first" }))
        .send()
        .await;
    resp.assert_status(StatusCode::CREATED);
    let created: Value = resp.json().await.value().deserialize();
    assert_eq!(created["id"], json!(1));
    assert_eq!(created["name"], json!("alpha"));

    let resp = cli.get("/items/1").send().await;
    resp.assert_status_is_ok();
    resp.assert_json(json!({ "id": 1, "name": "alpha", "note": "first" }))
        .await;

    let resp = cli.get("/items").send().await;
    resp.assert_status_is_ok();
    let listed: Value = resp.json().await.value().deserialize();
    assert_eq!(listed.as_array().expect("list body").len(), 1);
}

#[tokio::test]
async fn missing_item_maps_to_404() {
    let resp = client().get("/items/999").send().await;
    resp.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn invalid_item_maps_to_400() {
    let resp = client()
        .post("/items")
        .body_json(&json!({ "name": "", "note": "" }))
        .send()
        .await;
    resp.assert_status(StatusCode::BAD_REQUEST);
}
