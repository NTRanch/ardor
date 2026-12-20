//! Headless route tests: the surface is exercised through
//! `actix_web::test` (`init_service` + `TestRequest` +
//! `call_service`), the framework's documented test route. No socket
//! is bound and no server is started.

use std::sync::Mutex;

use actix_web::http::StatusCode;
use actix_web::{App, test, web};
use actix_web_service_core::ItemStore;
use actix_web_service_surface::configure;
use serde_json::{Value, json};

/// Build the test service from the same `App` configuration `main`
/// serves.
macro_rules! init_app {
    () => {
        test::init_service(
            App::new()
                .app_data(web::Data::new(Mutex::new(ItemStore::new())))
                .configure(configure),
        )
        .await
    };
}

#[actix_web::test]
async fn health_reports_ok() {
    let app = init_app!();
    let req = test::TestRequest::get().uri("/health").to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = test::read_body_json(resp).await;
    assert_eq!(body["status"], "ok");
}

#[actix_web::test]
async fn create_then_get_roundtrips_through_the_routes() {
    let app = init_app!();
    let req = test::TestRequest::post()
        .uri("/items")
        .set_json(json!({"name": "alpha", "note": "first"}))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: Value = test::read_body_json(resp).await;
    assert_eq!(created["id"], 1);
    assert_eq!(created["name"], "alpha");

    let req = test::TestRequest::get().uri("/items/1").to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let fetched: Value = test::read_body_json(resp).await;
    assert_eq!(fetched, created);

    let req = test::TestRequest::get().uri("/items").to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let listed: Value = test::read_body_json(resp).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
}

#[actix_web::test]
async fn missing_item_is_404_and_invalid_create_is_400() {
    let app = init_app!();
    let req = test::TestRequest::get().uri("/items/99").to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let req = test::TestRequest::post()
        .uri("/items")
        .set_json(json!({"name": "  ", "note": "blank name"}))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[actix_web::test]
async fn malformed_json_never_reaches_the_handler() {
    let app = init_app!();
    let req = test::TestRequest::post()
        .uri("/items")
        .set_payload("{not json")
        .insert_header(("content-type", "application/json"))
        .to_request();
    let resp = test::call_service(&app, req).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}
