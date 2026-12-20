//! Bevy surface for the game-scene template.
//!
//! The only crate that depends on Bevy. Owns the
//! [`GameScenePlugin`], the [`StoreResource`] wrapping the
//! framework-free core store, the item components, and the sync
//! system that spawns one entity per validated store item — and
//! nothing else: all domain rules live in `bevy-game-scene-core`.
//!
//! Census of record: CENSUS.md row 21 — bevy 0.20.1, licence
//! MIT OR Apache-2.0 (crates.io `"max_stable_version": "0.20.1"`).
//! The pin uses `default-features = false` with the documented
//! headless baseline collection `default_app` (docs.rs/bevy,
//! "Cargo Features"): no renderer, no windowing, no platform
//! system libraries.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use bevy::prelude::*;
use bevy_game_scene_core::ItemStore;

/// The core store, held in the ECS world as a resource.
///
/// Systems read validated items from here; callers mutate it only
/// through the core's validated operations, so a rejected insert
/// never reaches the world.
#[derive(Resource, Default)]
pub struct StoreResource {
    store: ItemStore,
}

impl StoreResource {
    /// Wrap an already-populated core store.
    #[must_use]
    pub fn new(store: ItemStore) -> Self {
        Self { store }
    }

    /// The wrapped core store (read-only view for systems/tests).
    #[must_use]
    pub fn store(&self) -> &ItemStore {
        &self.store
    }

    /// The wrapped core store (mutable: validated inserts go
    /// through the core's operations).
    pub fn store_mut(&mut self) -> &mut ItemStore {
        &mut self.store
    }
}

/// Ids of store items already synced into the world.
///
/// The sync system consults this set so repeated updates never
/// spawn a second entity for the same item.
#[derive(Resource, Default)]
pub struct SpawnedIds {
    ids: BTreeSet<u32>,
}

/// Marker component: the core-store id of the item this entity
/// represents.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneItemId(pub u32);

/// Component: the validated name of the item this entity
/// represents.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct SceneItemName(pub String);

/// Sync system (Update schedule): spawn one entity per store item
/// that has not been spawned yet.
///
/// Validation never happens here — systems return nothing, so this
/// system consumes only the core store's already-validated items.
pub fn sync_items(
    store: Res<StoreResource>,
    mut spawned: ResMut<SpawnedIds>,
    mut commands: Commands,
) {
    for item in store.store().list() {
        if spawned.ids.insert(item.id()) {
            commands.spawn((SceneItemId(item.id()), SceneItemName(item.name().to_owned())));
        }
    }
}

/// The game-scene plugin: registers the resources and the sync
/// system. Add it to an `App` built with `MinimalPlugins` for the
/// headless route, or with `DefaultPlugins` for a windowed game.
pub struct GameScenePlugin;

impl Plugin for GameScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StoreResource>()
            .init_resource::<SpawnedIds>()
            .add_systems(Update, sync_items);
    }
}

/// Build a headless game-scene app: `MinimalPlugins` (no window,
/// no renderer) plus the game-scene plugin, with `store` installed
/// as the scene's item store.
#[must_use]
pub fn headless_app(store: ItemStore) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(GameScenePlugin)
        .insert_resource(StoreResource::new(store));
    app
}
