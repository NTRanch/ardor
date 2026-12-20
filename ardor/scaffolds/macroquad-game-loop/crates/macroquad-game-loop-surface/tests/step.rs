//! Headless step tests: drive `GameApp::step_frame` (the factored
//! per-frame transition) and assert on the core state it produces.
//! No test opens the macroquad loop or touches a window/GL
//! context — window creation is the template's named headless
//! limit (see the surface crate doc).

use macroquad_game_loop_core::{SpawnSpec, WorldError};
use macroquad_game_loop_surface::GameApp;

fn spec(label: &str, ttl_seconds: f32) -> SpawnSpec {
    SpawnSpec {
        label: label.to_owned(),
        x_pixels: 100.0,
        y_pixels: 100.0,
        vx_pixels_per_second: 50.0,
        vy_pixels_per_second: 0.0,
        radius_pixels: 6.0,
        ttl_seconds,
    }
}

#[test]
fn seeded_app_steps_and_integrates() {
    let mut app = GameApp::new();
    assert_eq!(app.world().len(), 3);
    let report = app.step_frame(0.1).expect("valid delta steps");
    assert_eq!(report.advanced_count, 3);
    assert_eq!(report.culled_count, 0);
    assert_eq!(app.frame_count(), 1);
    // alpha spawns at x=120 with vx=60 px/s: 0.1 s moves it to 126.
    let alpha = &app.world().sprites()[0];
    assert_eq!(alpha.label(), "alpha");
    assert_eq!(alpha.x_pixels(), 126.0);
}

#[test]
fn step_culls_sprites_at_ttl() {
    let mut app = GameApp::new();
    app.spawn_sprite(spec("ephemeral", 0.2)).expect("valid spawn");
    assert_eq!(app.world().len(), 4);
    let report = app.step_frame(0.2).expect("valid delta steps");
    assert_eq!(report.culled_count, 1);
    assert_eq!(app.world().len(), 3);
    assert!(
        app.world()
            .sprites()
            .iter()
            .all(|sprite| sprite.label() != "ephemeral")
    );
}

#[test]
fn rejected_delta_leaves_world_and_counter_unchanged() {
    let mut app = GameApp::new();
    let before: Vec<f32> = app
        .world()
        .sprites()
        .iter()
        .map(|sprite| sprite.x_pixels())
        .collect();
    assert_eq!(
        app.step_frame(-1.0),
        Err(WorldError::NegativeDelta { dt_seconds: -1.0 })
    );
    assert_eq!(app.frame_count(), 0);
    let after: Vec<f32> = app
        .world()
        .sprites()
        .iter()
        .map(|sprite| sprite.x_pixels())
        .collect();
    assert_eq!(before, after);
    assert!(app.last_error().is_some());
}

#[test]
fn rejected_spawn_is_recorded_not_panicked() {
    let mut app = GameApp::new();
    let mut bad = spec("bad", 1.0);
    bad.radius_pixels = f32::NAN;
    assert_eq!(
        app.spawn_sprite(bad),
        Err(WorldError::NonFinite { field: "radius_pixels" })
    );
    assert_eq!(app.world().len(), 3);
    assert!(
        app.last_error()
            .expect("rejection is recorded")
            .contains("radius_pixels")
    );
}
