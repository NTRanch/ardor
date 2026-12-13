//! Headless route tests through `warp::test` — the documented test
//! route for warp filters. No server is started and no port is
//! bound; each test sends mocked requests through the real filter
//! tree and asserts on the reply's status and body.

use warp::http::StatusCode;
use warp_web_service_surface::{ItemDto, routes, shared_store};

#[tokio::test]
async fn health_route_replies_ok() {
    let api = routes(shared_store());
    let reply = warp::test::request()
        .method("GET")
        .path("/health")
        .reply(&api)
        .await;
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(reply.body(), "{\"status\":\"ok\"}");
}

#[tokio::test]
async fn create_then_get_item_round_trips() {
    let api = routes(shared_store());
    let created = warp::test::request()
        .method("POST")
        .path("/items")
        .json(&ItemDto {
            id: 7,
            name: "anvil".to_owned(),
        })
        .reply(&api)
        .await;
    assert_eq!(created.status(), StatusCode::CREATED);

    let fetched = warp::test::request()
        .method("GET")
        .path("/items/7")
        .reply(&api)
        .await;
    assert_eq!(fetched.status(), StatusCode::OK);
    let dto: ItemDto =
        serde_json::from_slice(fetched.body()).expect("item body is the item DTO");
    assert_eq!(
        dto,
        ItemDto {
            id: 7,
            name: "anvil".to_owned()
        }
    );
}

#[tokio::test]
async fn missing_item_replies_not_found() {
    let api = routes(shared_store());
    let reply = warp::test::request()
        .method("GET")
        .path("/items/99")
        .reply(&api)
        .await;
    assert_eq!(reply.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn duplicate_insert_replies_conflict() {
    let api = routes(shared_store());
    let dto = ItemDto {
        id: 3,
        name: "gear".to_owned(),
    };
    let first = warp::test::request()
        .method("POST")
        .path("/items")
        .json(&dto)
        .reply(&api)
        .await;
    assert_eq!(first.status(), StatusCode::CREATED);
    let second = warp::test::request()
        .method("POST")
        .path("/items")
        .json(&dto)
        .reply(&api)
        .await;
    assert_eq!(second.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn empty_name_replies_unprocessable() {
    let api = routes(shared_store());
    let reply = warp::test::request()
        .method("POST")
        .path("/items")
        .json(&ItemDto {
            id: 5,
            name: String::new(),
        })
        .reply(&api)
        .await;
    assert_eq!(reply.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn wrong_method_on_health_replies_method_not_allowed() {
    let api = routes(shared_store());
    // Note: warp::test matches() is not asserted here: the route
    // tree is finished with recover(...), which turns the rejection
    // into a reply, so the recovered tree matches every request.
    // The reply status is the observable gate.
    let reply = warp::test::request()
        .method("POST")
        .path("/health")
        .reply(&api)
        .await;
    assert_eq!(reply.status(), StatusCode::METHOD_NOT_ALLOWED);
}
