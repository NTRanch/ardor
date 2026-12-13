//! Game entry point: the documented Fyrox bootstrap — build an
//! `Executor`, register the plugin, run it.
//!
//! This binary is compile-checked by the gate but never run by it:
//! `Executor::run` opens a window and runs the engine event loop,
//! which is outside the headless test boundary.

#![forbid(unsafe_code)]

use fyrox::{engine::executor::Executor, event_loop::EventLoop};
use fyrox_game_scene_surface::SceneController;

fn main() {
    let event_loop = EventLoop::new().expect("event loop must be creatable on this platform");
    let mut executor = Executor::new(Some(event_loop));
    executor.add_plugin(SceneController::new());
    executor.run();
}
