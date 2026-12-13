//! Binary entry point: the Tokio bootstrap and the listener — the
//! only place a socket is bound. Everything testable lives in the
//! library (`router`, the handlers) and is exercised headlessly
//! through Salvo's test client; this file only wires it to the
//! network, per the Salvo Quick Start shape
//! (https://salvo.rs/guide/quick-start.html).

#![forbid(unsafe_code)]

use salvo::prelude::*;
use salvo_web_service_surface::{router, shared_store};

#[tokio::main]
async fn main() {
    let router = router(shared_store());
    let acceptor = TcpListener::new("127.0.0.1:8698").bind().await;
    Server::new(acceptor).serve(router).await;
}
