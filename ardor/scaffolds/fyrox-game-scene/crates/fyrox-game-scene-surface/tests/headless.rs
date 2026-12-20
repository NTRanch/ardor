//! Headless scene-graph tests: construct the scene without an
//! engine window, add/remove nodes as the core store changes, run
//! the graph's update, and assert on node state.

use fyrox::plugin::Plugin;
use fyrox_game_scene_core::ItemStore;
use fyrox_game_scene_surface::{GameScene, SceneController, HEADLESS_TICK_DT};

fn assert_plugin<T: Plugin>() {}

#[test]
fn controller_satisfies_the_plugin_bounds() {
    // Compile-time proof: SceneController carries the documented
    // Plugin trait (PluginAsAny + Visit + Reflect bounds included).
    assert_plugin::<SceneController>();
}

#[test]
fn empty_store_mirrors_to_root_only() {
    let store = ItemStore::new();
    let mut controller = SceneController::new();
    let mut game_scene = GameScene::new();
    assert!(game_scene.root_is_valid());
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    // Root only: Scene::new creates exactly one root node.
    assert_eq!(game_scene.node_count(), 1);
    assert_eq!(controller.ticks(), 1);
}

#[test]
fn store_items_become_named_nodes() {
    let mut store = ItemStore::new();
    store.insert(1, "spawn point").expect("valid insert");
    store.insert(2, "exit door").expect("valid insert");
    let mut controller = SceneController::new();
    let mut game_scene = GameScene::new();
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    assert_eq!(game_scene.node_count(), 3);
    assert_eq!(game_scene.node_name(1).as_deref(), Some("spawn point"));
    assert_eq!(game_scene.node_name(2).as_deref(), Some("exit door"));
}

#[test]
fn removed_item_removes_its_node_and_invalidates_the_handle() {
    let mut store = ItemStore::new();
    store.insert(1, "spawn point").expect("valid insert");
    store.insert(2, "exit door").expect("valid insert");
    let mut controller = SceneController::new();
    let mut game_scene = GameScene::new();
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    let stale = game_scene.node_handle(2).expect("mirrored");
    assert!(game_scene.handle_is_valid(stale));

    store.remove(2).expect("present");
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    assert_eq!(game_scene.node_count(), 2);
    assert_eq!(game_scene.node_name(2), None);
    assert!(!game_scene.handle_is_valid(stale));
    assert_eq!(controller.ticks(), 2);
}

#[test]
fn sync_is_idempotent_and_rejected_input_changes_nothing() {
    let mut store = ItemStore::new();
    store.insert(1, "spawn point").expect("valid insert");
    let mut controller = SceneController::new();
    let mut game_scene = GameScene::new();
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    let before = game_scene.node_count();
    // A rejected core insert must not leak into the graph.
    assert!(store.insert(1, "duplicate").is_err());
    assert!(store.insert(3, "   ").is_err());
    controller.sync_and_update(&mut game_scene, &store, HEADLESS_TICK_DT);
    assert_eq!(game_scene.node_count(), before);
    assert_eq!(game_scene.node_name(1).as_deref(), Some("spawn point"));
}
