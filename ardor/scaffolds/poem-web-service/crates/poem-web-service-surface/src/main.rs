//! Server entry point: build the core store, assemble the route
//! table, bind, and serve. All HTTP shape lives in the library
//! (`build_app`); this binary is only the listener's owner.

#![forbid(unsafe_code)]

use poem::{Server, listener::TcpListener};
use poem_web_service_surface::{build_app, new_shared_store};

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    let app = build_app(new_shared_store());
    Server::new(TcpListener::bind("0.0.0.0:3000")).run(app).await
}
