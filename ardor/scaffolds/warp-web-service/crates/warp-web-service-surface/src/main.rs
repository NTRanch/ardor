//! Binary entry point: construct the core store, compose the
//! routes, and serve them. All serving machinery lives in this
//! surface crate; the core crate stays framework-free.
#![forbid(unsafe_code)]

use warp_web_service_surface::{routes, shared_store};

/// The loopback port the template serves on. A deployment chooses
/// its own; the template's gate never starts this binary (tests run
/// headlessly through `warp::test`).
const SERVICE_PORT: u16 = 3030;

#[tokio::main]
async fn main() {
    let store = shared_store();
    warp::serve(routes(store))
        .run(([127, 0, 0, 1], SERVICE_PORT))
        .await;
}
