//! Headless surface tests: the app is built with `MinimalPlugins`
//! (no window, no renderer), driven by counted `update()` calls,
//! and asserted on through the resulting ECS world state.

use bevy::prelude::*;
use bevy_game_scene_core::ItemStore;
use bevy_game_scene_surface::{SceneItemId, SceneItemName, StoreResource, headless_app};

fn seeded_store() -> ItemStore {
    let mut store = ItemStore::new();
    store.insert(1, "alpha").expect("valid insert");
    store.insert(2, "beta").expect("valid insert");
    store
}

fn item_pairs(app: &mut App) -> Vec<(u32, String)> {
    let mut query = app
        .world_mut()
        .query::<(&SceneItemId, &SceneItemName)>();
    let mut pairs: Vec<(u32, String)> = query
        .iter(app.world())
        .map(|(id, name)| (id.0, name.0.clone()))
        .collect();
    pairs.sort_unstable();
    pairs
}

#[test]
fn updates_spawn_one_entity_per_store_item() {
    let mut app = headless_app(seeded_store());
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        item_pairs(&mut app),
        vec![(1, "alpha".to_owned()), (2, "beta".to_owned())]
    );
}

#[test]
fn repeated_updates_never_double_spawn() {
    let mut app = headless_app(seeded_store());
    for _ in 0..6 {
        app.update();
    }
    let mut query = app.world_mut().query::<&SceneItemId>();
    assert_eq!(query.iter(app.world()).count(), 2);
}

#[test]
fn empty_store_spawns_nothing() {
    let mut app = headless_app(ItemStore::new());
    for _ in 0..2 {
        app.update();
    }
    assert!(item_pairs(&mut app).is_empty());
}

#[test]
fn item_inserted_after_first_update_syncs_on_the_next() {
    let mut app = headless_app(seeded_store());
    app.update();
    assert_eq!(item_pairs(&mut app).len(), 2);
    {
        let mut resource = app.world_mut().resource_mut::<StoreResource>();
        resource
            .store_mut()
            .insert(3, "gamma")
            .expect("valid insert");
    }
    app.update();
    assert_eq!(
        item_pairs(&mut app),
        vec![
            (1, "alpha".to_owned()),
            (2, "beta".to_owned()),
            (3, "gamma".to_owned())
        ]
    );
}

#[test]
fn rejected_insert_leaves_the_world_unchanged() {
    let mut app = headless_app(seeded_store());
    app.update();
    let before = item_pairs(&mut app);
    {
        let mut resource = app.world_mut().resource_mut::<StoreResource>();
        let rejected = resource.store_mut().insert(1, "duplicate");
        assert!(rejected.is_err(), "duplicate id must be rejected");
    }
    app.update();
    assert_eq!(item_pairs(&mut app), before);
}
