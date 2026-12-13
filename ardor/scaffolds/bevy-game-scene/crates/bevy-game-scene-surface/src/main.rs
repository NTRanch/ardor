//! Headless game-scene entry point.
//!
//! Builds the scene app with `MinimalPlugins` (no window, no
//! renderer), seeds two items, and drives the app by a counted
//! number of `update()` calls — the documented headless route —
//! then reports the synced entity count and exits. A windowed game
//! swaps `MinimalPlugins` for `DefaultPlugins` and `update()` for
//! `run()` as a deliberate change.
#![forbid(unsafe_code)]

use bevy::prelude::*;
use bevy_game_scene_core::ItemStore;
use bevy_game_scene_surface::{SceneItemId, headless_app};

fn main() {
    let mut store = ItemStore::new();
    let first = store.insert(1, "alpha");
    assert!(first.is_ok(), "seed insert is valid by construction");
    let second = store.insert(2, "beta");
    assert!(second.is_ok(), "seed insert is valid by construction");

    let mut app = headless_app(store);
    // Counted updates: the first runs Startup + Update, the rest
    // run Update; the sync system is idempotent, so the count is
    // stable across any number of updates.
    for _ in 0..3 {
        app.update();
    }
    let mut query = app.world_mut().query::<&SceneItemId>();
    let count_items = query.iter(app.world()).count();
    println!("bevy-game-scene: {count_items} item entit(ies) synced");
}
