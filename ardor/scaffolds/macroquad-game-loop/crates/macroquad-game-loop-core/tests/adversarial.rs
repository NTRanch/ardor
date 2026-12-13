//! Adversarial tests for the core store: hostile inputs are
//! rejected with typed errors and leave the store unchanged.

use macroquad_game_loop_core::{MAX_SPRITES, SpawnSpec, SpriteId, World, WorldError};

fn spec(label: &str) -> SpawnSpec {
    SpawnSpec {
        label: label.to_owned(),
        x_pixels: 0.0,
        y_pixels: 0.0,
        vx_pixels_per_second: 0.0,
        vy_pixels_per_second: 0.0,
        radius_pixels: 4.0,
        ttl_seconds: 1.0,
    }
}

#[test]
fn non_finite_spawn_is_rejected_and_store_unchanged() {
    let mut world = World::new();
    let mut bad = spec("nan");
    bad.x_pixels = f32::NAN;
    assert_eq!(
        world.spawn(bad),
        Err(WorldError::NonFinite { field: "x_pixels" })
    );
    let mut bad_ttl = spec("inf");
    bad_ttl.ttl_seconds = f32::INFINITY;
    assert_eq!(
        world.spawn(bad_ttl),
        Err(WorldError::NonFinite { field: "ttl_seconds" })
    );
    assert!(world.is_empty());
}

#[test]
fn invalid_delta_is_rejected_and_world_unchanged() {
    let mut world = World::new();
    let id = world.spawn(spec("still")).expect("valid spec spawns");
    assert_eq!(
        world.step_frame(-0.1),
        Err(WorldError::NegativeDelta { dt_seconds: -0.1 })
    );
    assert_eq!(
        world.step_frame(f32::NAN),
        Err(WorldError::NonFinite { field: "dt_seconds" })
    );
    assert!(matches!(
        world.step_frame(10.0),
        Err(WorldError::AboveBound { field: "dt_seconds", .. })
    ));
    let sprite = world.get(id).expect("sprite still stored");
    assert_eq!(sprite.x_pixels(), 0.0);
    assert_eq!(sprite.age_seconds(), 0.0);
}

#[test]
fn capacity_bound_is_enforced() {
    let mut world = World::new();
    for index in 0..MAX_SPRITES {
        world
            .spawn(spec(&format!("s{index}")))
            .expect("under capacity spawns");
    }
    assert_eq!(world.len(), MAX_SPRITES);
    assert_eq!(
        world.spawn(spec("overflow")),
        Err(WorldError::CapacityFull { capacity: MAX_SPRITES })
    );
    assert_eq!(world.len(), MAX_SPRITES);
}

#[test]
fn bad_labels_and_sizes_are_rejected() {
    let mut world = World::new();
    assert_eq!(world.spawn(spec("")), Err(WorldError::EmptyLabel));
    let long_label = "x".repeat(64);
    assert!(matches!(
        world.spawn(spec(&long_label)),
        Err(WorldError::LabelTooLong { .. })
    ));
    let mut zero_radius = spec("flat");
    zero_radius.radius_pixels = 0.0;
    assert_eq!(
        world.spawn(zero_radius),
        Err(WorldError::NonPositive { field: "radius_pixels" })
    );
    let mut zero_ttl = spec("instant");
    zero_ttl.ttl_seconds = 0.0;
    assert_eq!(
        world.spawn(zero_ttl),
        Err(WorldError::NonPositive { field: "ttl_seconds" })
    );
    assert!(world.is_empty());
}

#[test]
fn despawn_missing_id_is_a_typed_error() {
    let mut world = World::new();
    let missing = SpriteId(999);
    assert_eq!(
        world.despawn(missing),
        Err(WorldError::NotFound { id: missing })
    );
    let id = world.spawn(spec("real")).expect("valid spec spawns");
    let removed = world.despawn(id).expect("stored sprite despawns");
    assert_eq!(removed.id(), id);
    assert!(world.is_empty());
    assert_eq!(world.despawn(id), Err(WorldError::NotFound { id }));
}
