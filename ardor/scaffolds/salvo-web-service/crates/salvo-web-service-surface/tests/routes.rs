//! Surface tests: every route exercised headlessly through Salvo's
//! documented test client (`salvo::test::TestClient` against a
//! `Service`) — no port is bound and no server is left running.
//! Each test builds a fresh store, so ids are deterministic.

use salvo::http::StatusCode;
use salvo::prelude::*;
use salvo::test::{ResponseExt, TestClient};
use salvo_web_service_surface::{router, shared_store};

fn service() -> Service {
    Service::new(router(shared_store()))
}

#[tokio::test]
async fn health_route_reports_ok() {
    let service = service();
    let mut response = TestClient::get("http://127.0.0.1:8698/health").send(&service).await;
    assert_eq!(response.status_code, Some(StatusCode::OK));
    let body = response.take_string().await.expect("health body");
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn create_then_read_round_trips() {
    let service = service();
    let mut created =
        TestClient::post("http://127.0.0.1:8698/items/widget").send(&service).await;
    assert_eq!(created.status_code, Some(StatusCode::CREATED));
    let body = created.take_string().await.expect("create body");
    assert!(body.contains("id=1"), "create body: {body}");
    assert!(body.contains("name=widget"), "create body: {body}");
    assert!(body.contains("quantity=1"), "create body: {body}");

    let mut read = TestClient::get("http://127.0.0.1:8698/items/1").send(&service).await;
    assert_eq!(read.status_code, Some(StatusCode::OK));
    let body = read.take_string().await.expect("read body");
    assert!(body.contains("name=widget"), "read body: {body}");
}

#[tokio::test]
async fn set_quantity_route_updates_the_item() {
    let service = service();
    TestClient::post("http://127.0.0.1:8698/items/widget").send(&service).await;
    let mut updated = TestClient::put("http://127.0.0.1:8698/items/1/7").send(&service).await;
    assert_eq!(updated.status_code, Some(StatusCode::OK));
    let body = updated.take_string().await.expect("update body");
    assert!(body.contains("quantity=7"), "update body: {body}");
}

#[tokio::test]
async fn duplicate_create_is_a_conflict() {
    let service = service();
    TestClient::post("http://127.0.0.1:8698/items/widget").send(&service).await;
    let duplicate = TestClient::post("http://127.0.0.1:8698/items/widget").send(&service).await;
    assert_eq!(duplicate.status_code, Some(StatusCode::CONFLICT));
}

#[tokio::test]
async fn missing_item_is_not_found() {
    let service = service();
    let missing = TestClient::get("http://127.0.0.1:8698/items/99").send(&service).await;
    assert_eq!(missing.status_code, Some(StatusCode::NOT_FOUND));
}

#[tokio::test]
async fn non_numeric_id_is_a_method_mismatch_not_a_match() {
    // `/items/abc` matches the `items/{name}` path shape, which only
    // carries POST - Salvo answers a matched path with the wrong
    // method as 405, not 404. (Proven at this template's first build
    // gate, 2026-12-12: this test originally expected 404.)
    let service = service();
    let response = TestClient::get("http://127.0.0.1:8698/items/abc").send(&service).await;
    assert_eq!(response.status_code, Some(StatusCode::METHOD_NOT_ALLOWED));
}
