//! Headless route tests through Rocket's documented local client
//! (`rocket::local::blocking::Client`): no socket, no running server.

use rocket::http::Status;
use rocket::local::blocking::Client;

use rocket_web_service_surface::build_rocket;

#[test]
fn health_route_reports_ok_and_seeded_count() {
    let client = Client::tracked(build_rocket()).expect("valid rocket instance");
    let mut response = client.get("/health").dispatch();
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(response.into_string(), Some("ok items=1".to_owned()));
}

#[test]
fn item_route_returns_the_seeded_item() {
    let client = Client::tracked(build_rocket()).expect("valid rocket instance");
    let mut response = client.get("/items/1").dispatch();
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(
        response.into_string(),
        Some("1 example-item seeded by the surface builder".to_owned())
    );
}

#[test]
fn item_route_missing_id_is_404() {
    let client = Client::tracked(build_rocket()).expect("valid rocket instance");
    let response = client.get("/items/999").dispatch();
    assert_eq!(response.status(), Status::NotFound);
}
