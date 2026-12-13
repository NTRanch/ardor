//! Headless route tests: the real router is driven in-process via
//! `tower::ServiceExt::oneshot` — the documented test route (see the
//! skill's docs digest §6). No listener, no port, no running server.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum_web_service_core::ItemStore;
use axum_web_service_surface::{router, shared};
use tower::ServiceExt;

/// Upper bound on a response body the tests will read (1 MiB).
const BODY_BYTES_MAX: usize = 1 << 20;

fn test_router() -> axum::Router {
    router(shared(ItemStore::new()))
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), BODY_BYTES_MAX)
        .await
        .expect("collect response body");
    serde_json::from_slice(&bytes).expect("response body is JSON")
}

fn request(method: Method, uri: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body)
        .expect("build request")
}

#[tokio::test]
async fn health_route_answers_ok() {
    let response = test_router()
        .oneshot(request(Method::GET, "/health", Body::empty()))
        .await
        .expect("oneshot health");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await, serde_json::json!({ "status": "ok" }));
}

#[tokio::test]
async fn create_then_get_then_list_round_trip() {
    let app = test_router();
    let created = app
        .clone()
        .oneshot(request(
            Method::POST,
            "/items",
            Body::from(r#"{"name":"alpha"}"#),
        ))
        .await
        .expect("oneshot create");
    assert_eq!(created.status(), StatusCode::CREATED);
    assert_eq!(
        body_json(created).await,
        serde_json::json!({ "id": 1, "name": "alpha" })
    );

    let fetched = app
        .clone()
        .oneshot(request(Method::GET, "/items/1", Body::empty()))
        .await
        .expect("oneshot get");
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(
        body_json(fetched).await,
        serde_json::json!({ "id": 1, "name": "alpha" })
    );

    let listed = app
        .oneshot(request(Method::GET, "/items", Body::empty()))
        .await
        .expect("oneshot list");
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(
        body_json(listed).await,
        serde_json::json!([{ "id": 1, "name": "alpha" }])
    );
}

#[tokio::test]
async fn unknown_item_is_not_found_with_error_body() {
    let response = test_router()
        .oneshot(request(Method::GET, "/items/42", Body::empty()))
        .await
        .expect("oneshot missing item");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = body_json(response).await;
    assert_eq!(body["error"], "no item with id 42");
}

#[tokio::test]
async fn invalid_create_is_bad_request_and_stores_nothing() {
    let app = test_router();
    let rejected = app
        .clone()
        .oneshot(request(
            Method::POST,
            "/items",
            Body::from(r#"{"name":"   "}"#),
        ))
        .await
        .expect("oneshot invalid create");
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);

    let listed = app
        .oneshot(request(Method::GET, "/items", Body::empty()))
        .await
        .expect("oneshot list after rejection");
    assert_eq!(body_json(listed).await, serde_json::json!([]));
}
