//! The application object: this crate's implementation of Loco's
//! `Hooks` trait, following the documented application shape
//! (docs.rs/loco-rs 1.4.0, `loco_rs::controller` module example and
//! the `Hooks` trait page).
//!
//! The boot is the documented **no-DB** form —
//! `create_app::<Self>(mode, environment, config)` — because this
//! template's service is DB-free; the with-DB form
//! (`create_app::<Self, Migrator>`) is the one-line change a
//! SeaORM-backed service makes here.
//!
//! Feature note (measured, build gate run 1): `Hooks::truncate` and
//! `Hooks::seed` are members of the trait only under Loco's
//! `with-db` feature — with `default-features = false` and no
//! `with-db`, implementing them is error[E0407] ("not a member of
//! trait `Hooks`"). This DB-free impl therefore omits them; a
//! DB-backed service adds both back with the `with-db` boot.

use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks},
    bgworker::Queue,
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    environment::Environment,
    task::Tasks,
    Result,
};

use crate::controllers;

/// The Loco application. Stateless by design: all service state
/// lives behind the controllers (see `controllers::items`).
pub struct App;

#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes().add_route(controllers::items::routes())
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}
}
