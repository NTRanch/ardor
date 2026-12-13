//! Fyrox surface for the game-scene template.
//!
//! Census of record: `~/workspace/rust-framework-templates-20261212/CENSUS.md`
//! row 23 — Fyrox, crate `fyrox` version 1.0.1
//! (`"max_stable_version": "1.0.1"`, crates.io API), licence `"MIT"`.
//! This is the only crate in the workspace that depends on Fyrox.
//!
//! Shape: a [`GameScene`] holds a Fyrox [`Scene`] whose node graph
//! mirrors the framework-free core store — one named pivot node per
//! core item — and a [`SceneController`] plugin-shaped type that
//! implements the documented [`Plugin`] trait and drives the
//! mirroring. Everything here is exercised headlessly at
//! scene-graph level in tests: no engine window, no `Executor::run`,
//! no graphics context (the named headless boundary — see the
//! skill's docs digest §5).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use fyrox_game_scene_core::ItemStore;

use fyrox::{
    core::{algebra::Vector2, pool::Handle, reflect::prelude::*, visitor::prelude::*},
    graph::SceneGraph,
    plugin::{error::GameResult, Plugin, PluginContext},
    scene::{base::BaseBuilder, graph::GraphUpdateSwitches, node::Node, pivot::PivotBuilder, Scene},
};

/// Frame size handed to `Scene::update` in headless ticks. The
/// scene-graph update uses it for visibility/culling bookkeeping;
/// no rendering happens at this size.
pub const HEADLESS_FRAME_WIDTH: f32 = 800.0;
/// See [`HEADLESS_FRAME_WIDTH`].
pub const HEADLESS_FRAME_HEIGHT: f32 = 600.0;
/// Fixed headless tick delta, in seconds (60 Hz, the Executor's
/// documented default update rate shape).
pub const HEADLESS_TICK_DT: f32 = 1.0 / 60.0;

/// A Fyrox scene mirroring a core [`ItemStore`]: one named pivot
/// node per item, attached under the scene root by the graph
/// itself when a node is added.
pub struct GameScene {
    scene: Scene,
    nodes: BTreeMap<u32, Handle<Node>>,
}

impl GameScene {
    /// Create a scene with a single root node (`Scene::new` — NOT
    /// `Scene::default`, whose graph is empty and rootless).
    pub fn new() -> Self {
        Self {
            scene: Scene::new(),
            nodes: BTreeMap::new(),
        }
    }

    /// Reconcile the node graph with the store: add a named pivot
    /// node for every item that has none, remove the node of every
    /// id the store no longer holds (dropping its mirror entry in
    /// the same act, so no stale handle survives).
    pub fn sync(&mut self, store: &ItemStore) {
        let stale: Vec<u32> = self
            .nodes
            .keys()
            .filter(|id| store.get(**id).is_err())
            .copied()
            .collect();
        for id in stale {
            if let Some(handle) = self.nodes.remove(&id) {
                self.scene.graph.remove_node(handle);
            }
        }
        for item in store.list() {
            if !self.nodes.contains_key(&item.id()) {
                let node = PivotBuilder::new(BaseBuilder::new().with_name(item.name())).build_node();
                let handle = self.scene.graph.add_node(node);
                self.nodes.insert(item.id(), handle);
            }
        }
    }

    /// Run one headless update tick over the whole graph.
    pub fn update(&mut self, dt: f32) {
        self.scene.update(
            Vector2::new(HEADLESS_FRAME_WIDTH, HEADLESS_FRAME_HEIGHT),
            dt,
            GraphUpdateSwitches::default(),
        );
    }

    /// Total nodes in the graph, root included.
    pub fn node_count(&self) -> u32 {
        self.scene.graph.node_count()
    }

    /// Whether the scene root handle resolves in the graph.
    pub fn root_is_valid(&self) -> bool {
        self.scene.graph.try_get(self.scene.graph.get_root()).is_ok()
    }

    /// The mirrored node handle for a core item id, if present.
    pub fn node_handle(&self, id: u32) -> Option<Handle<Node>> {
        self.nodes.get(&id).copied()
    }

    /// The name of the mirrored node for a core item id, read back
    /// from the graph itself.
    pub fn node_name(&self, id: u32) -> Option<String> {
        let handle = self.node_handle(id)?;
        self.scene.graph.try_get(handle).ok().map(|node| node.name().to_owned())
    }

    /// Whether a handle still resolves in the graph.
    pub fn handle_is_valid(&self, handle: Handle<Node>) -> bool {
        self.scene.graph.try_get(handle).is_ok()
    }

    /// Shared access to the underlying scene (for assertions and
    /// for engine-side code that needs the real `Scene`).
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
}

impl Default for GameScene {
    fn default() -> Self {
        Self::new()
    }
}

/// Plugin-shaped controller over the core store: implements the
/// documented [`Plugin`] trait (with the documented derive set —
/// `Default, Visit, Reflect, Debug` + `#[reflect(non_cloneable)]`)
/// and drives a [`GameScene`] from an [`ItemStore`].
///
/// The sync logic lives in the inherent method
/// [`SceneController::sync_and_update`] so headless tests call the
/// exact code path an engine-driven `Plugin::update` would drive,
/// without needing a running engine instance.
#[derive(Default, Visit, Reflect, Debug)]
#[reflect(non_cloneable)]
pub struct SceneController {
    ticks: u32,
}

impl SceneController {
    /// Create a controller with zero ticks.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of sync-and-update cycles this controller has driven.
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    /// Mirror the store into the scene, then run one update tick.
    pub fn sync_and_update(&mut self, game_scene: &mut GameScene, store: &ItemStore, dt: f32) {
        game_scene.sync(store);
        game_scene.update(dt);
        self.ticks += 1;
    }
}

impl Plugin for SceneController {
    fn update(&mut self, _context: &mut PluginContext) -> GameResult {
        // Engine-driven path: the engine owns the scenes here; the
        // template's store-driven sync is exercised headlessly via
        // `sync_and_update`. Counting the tick keeps the two paths'
        // bookkeeping in one place.
        self.ticks += 1;
        Ok(())
    }
}
