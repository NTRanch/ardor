//! Framework-free domain core for the macroquad game-loop template.
//!
//! The core owns the game state and the per-frame state transition:
//! a validated, bounded store of sprites that the surface spawns,
//! steps, and culls. It never imports macroquad (or any framework):
//! the surface translates frame time into a plain `f32` delta and
//! reads state back through getters, so the whole simulation is
//! testable in plain `cargo test` with no window or GL context.
//!
//! Contract: every mutating operation validates first and leaves
//! the store unchanged on rejection; failures are the typed
//! [`WorldError`], never a panic on external data.

#![forbid(unsafe_code)]

use std::fmt;

/// Maximum number of live sprites the store will hold.
pub const MAX_SPRITES: usize = 256;
/// Maximum label length, in bytes, accepted by [`World::spawn`].
pub const MAX_LABEL_BYTES: usize = 32;
/// Maximum radius, in pixels, accepted by [`World::spawn`].
pub const MAX_RADIUS_PIXELS: f32 = 64.0;
/// Maximum frame delta, in seconds, accepted by
/// [`World::step_frame`]. A larger delta is a caller bug (a stalled
/// loop must clamp, not teleport the world).
pub const MAX_FRAME_DT_SECONDS: f32 = 0.25;

/// Identifier of a sprite in the store. Ids are issued in increasing
/// order and never reused within one [`World`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpriteId(pub u64);

/// One simulated sprite. Positions and velocities are in pixels and
/// pixels per second, in the surface's screen coordinate space.
#[derive(Debug, Clone, PartialEq)]
pub struct Sprite {
    id: SpriteId,
    label: String,
    x_pixels: f32,
    y_pixels: f32,
    vx_pixels_per_second: f32,
    vy_pixels_per_second: f32,
    radius_pixels: f32,
    age_seconds: f32,
    ttl_seconds: f32,
}

impl Sprite {
    /// The sprite's store identifier.
    pub fn id(&self) -> SpriteId {
        self.id
    }

    /// The validated label the sprite was spawned with.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Current x position, in pixels.
    pub fn x_pixels(&self) -> f32 {
        self.x_pixels
    }

    /// Current y position, in pixels.
    pub fn y_pixels(&self) -> f32 {
        self.y_pixels
    }

    /// Radius, in pixels (what the surface draws).
    pub fn radius_pixels(&self) -> f32 {
        self.radius_pixels
    }

    /// Seconds the sprite has been alive.
    pub fn age_seconds(&self) -> f32 {
        self.age_seconds
    }

    /// Seconds the sprite lives before [`World::step_frame`] culls it.
    pub fn ttl_seconds(&self) -> f32 {
        self.ttl_seconds
    }
}

/// Parameters for [`World::spawn`], validated as a unit before any
/// state changes.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnSpec {
    /// Display label; non-empty, at most [`MAX_LABEL_BYTES`] bytes.
    pub label: String,
    /// Initial x position, in pixels; must be finite.
    pub x_pixels: f32,
    /// Initial y position, in pixels; must be finite.
    pub y_pixels: f32,
    /// Velocity along x, in pixels per second; must be finite.
    pub vx_pixels_per_second: f32,
    /// Velocity along y, in pixels per second; must be finite.
    pub vy_pixels_per_second: f32,
    /// Draw radius, in pixels; in `(0, MAX_RADIUS_PIXELS]`.
    pub radius_pixels: f32,
    /// Time to live, in seconds; must be positive and finite.
    pub ttl_seconds: f32,
}

/// What one [`World::step_frame`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepReport {
    /// Sprites integrated this frame.
    pub advanced_count: usize,
    /// Sprites culled this frame because their age reached their ttl.
    pub culled_count: usize,
}

/// Every way a core operation can reject its input. A rejection
/// always leaves the store unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum WorldError {
    /// The label was empty.
    EmptyLabel,
    /// The label exceeded [`MAX_LABEL_BYTES`] bytes.
    LabelTooLong {
        /// Actual label length, in bytes.
        len_bytes: usize,
        /// The bound that was exceeded.
        max_bytes: usize,
    },
    /// A numeric field was NaN or infinite.
    NonFinite {
        /// Name of the offending field.
        field: &'static str,
    },
    /// A numeric field that must be positive was not.
    NonPositive {
        /// Name of the offending field.
        field: &'static str,
    },
    /// A numeric field exceeded its documented bound.
    AboveBound {
        /// Name of the offending field.
        field: &'static str,
        /// The bound that was exceeded.
        max: f32,
    },
    /// The store already holds [`MAX_SPRITES`] sprites.
    CapacityFull {
        /// The capacity that was reached.
        capacity: usize,
    },
    /// No sprite with this id exists.
    NotFound {
        /// The id that was looked up.
        id: SpriteId,
    },
    /// The frame delta was negative.
    NegativeDelta {
        /// The delta that was rejected, in seconds.
        dt_seconds: f32,
    },
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorldError::EmptyLabel => write!(f, "label must not be empty"),
            WorldError::LabelTooLong { len_bytes, max_bytes } => write!(
                f,
                "label is {len_bytes} bytes, over the {max_bytes}-byte bound"
            ),
            WorldError::NonFinite { field } => write!(f, "{field} must be finite"),
            WorldError::NonPositive { field } => write!(f, "{field} must be positive"),
            WorldError::AboveBound { field, max } => {
                write!(f, "{field} exceeds its bound of {max}")
            }
            WorldError::CapacityFull { capacity } => {
                write!(f, "sprite store is full at {capacity} sprites")
            }
            WorldError::NotFound { id } => write!(f, "no sprite with id {}", id.0),
            WorldError::NegativeDelta { dt_seconds } => {
                write!(f, "frame delta {dt_seconds} is negative")
            }
        }
    }
}

impl std::error::Error for WorldError {}

/// The bounded sprite store plus the per-frame transition.
///
/// Invariants: at most [`MAX_SPRITES`] sprites; every stored sprite
/// passed spawn validation; `sprites()` is in id order.
#[derive(Debug, Default)]
pub struct World {
    sprites: Vec<Sprite>,
    next_id: u64,
}

impl World {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of live sprites.
    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    /// Whether the store holds no sprites.
    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    /// All live sprites, in id order.
    pub fn sprites(&self) -> &[Sprite] {
        &self.sprites
    }

    /// Look up one sprite by id.
    pub fn get(&self, id: SpriteId) -> Option<&Sprite> {
        self.sprites.iter().find(|sprite| sprite.id == id)
    }

    /// Validate `spec` and add a sprite, returning its id.
    ///
    /// On rejection the store is unchanged.
    pub fn spawn(&mut self, spec: SpawnSpec) -> Result<SpriteId, WorldError> {
        validate_spawn(&spec)?;
        if self.sprites.len() >= MAX_SPRITES {
            return Err(WorldError::CapacityFull { capacity: MAX_SPRITES });
        }
        let id = SpriteId(self.next_id);
        self.next_id += 1;
        self.sprites.push(Sprite {
            id,
            label: spec.label,
            x_pixels: spec.x_pixels,
            y_pixels: spec.y_pixels,
            vx_pixels_per_second: spec.vx_pixels_per_second,
            vy_pixels_per_second: spec.vy_pixels_per_second,
            radius_pixels: spec.radius_pixels,
            age_seconds: 0.0,
            ttl_seconds: spec.ttl_seconds,
        });
        Ok(id)
    }

    /// Remove one sprite by id.
    pub fn despawn(&mut self, id: SpriteId) -> Result<Sprite, WorldError> {
        let position = self
            .sprites
            .iter()
            .position(|sprite| sprite.id == id)
            .ok_or(WorldError::NotFound { id })?;
        Ok(self.sprites.remove(position))
    }

    /// Advance the world by one frame of `dt_seconds`: integrate
    /// every sprite's position by its velocity, age it, and cull
    /// sprites whose age reached their ttl.
    ///
    /// The delta is validated (finite, non-negative, at most
    /// [`MAX_FRAME_DT_SECONDS`]) before anything moves; a rejected
    /// delta leaves the world unchanged.
    pub fn step_frame(&mut self, dt_seconds: f32) -> Result<StepReport, WorldError> {
        if !dt_seconds.is_finite() {
            return Err(WorldError::NonFinite { field: "dt_seconds" });
        }
        if dt_seconds < 0.0 {
            return Err(WorldError::NegativeDelta { dt_seconds });
        }
        if dt_seconds > MAX_FRAME_DT_SECONDS {
            return Err(WorldError::AboveBound {
                field: "dt_seconds",
                max: MAX_FRAME_DT_SECONDS,
            });
        }
        let advanced_count = self.sprites.len();
        for sprite in &mut self.sprites {
            sprite.x_pixels += sprite.vx_pixels_per_second * dt_seconds;
            sprite.y_pixels += sprite.vy_pixels_per_second * dt_seconds;
            sprite.age_seconds += dt_seconds;
        }
        let before_cull = self.sprites.len();
        self.sprites.retain(|sprite| sprite.age_seconds < sprite.ttl_seconds);
        Ok(StepReport {
            advanced_count,
            culled_count: before_cull - self.sprites.len(),
        })
    }
}

fn validate_spawn(spec: &SpawnSpec) -> Result<(), WorldError> {
    if spec.label.is_empty() {
        return Err(WorldError::EmptyLabel);
    }
    if spec.label.len() > MAX_LABEL_BYTES {
        return Err(WorldError::LabelTooLong {
            len_bytes: spec.label.len(),
            max_bytes: MAX_LABEL_BYTES,
        });
    }
    let finite_fields: [(&'static str, f32); 4] = [
        ("x_pixels", spec.x_pixels),
        ("y_pixels", spec.y_pixels),
        ("vx_pixels_per_second", spec.vx_pixels_per_second),
        ("vy_pixels_per_second", spec.vy_pixels_per_second),
    ];
    for (field, value) in finite_fields {
        if !value.is_finite() {
            return Err(WorldError::NonFinite { field });
        }
    }
    if !spec.radius_pixels.is_finite() {
        return Err(WorldError::NonFinite { field: "radius_pixels" });
    }
    if spec.radius_pixels <= 0.0 {
        return Err(WorldError::NonPositive { field: "radius_pixels" });
    }
    if spec.radius_pixels > MAX_RADIUS_PIXELS {
        return Err(WorldError::AboveBound {
            field: "radius_pixels",
            max: MAX_RADIUS_PIXELS,
        });
    }
    if !spec.ttl_seconds.is_finite() {
        return Err(WorldError::NonFinite { field: "ttl_seconds" });
    }
    if spec.ttl_seconds <= 0.0 {
        return Err(WorldError::NonPositive { field: "ttl_seconds" });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(label: &str) -> SpawnSpec {
        SpawnSpec {
            label: label.to_owned(),
            x_pixels: 10.0,
            y_pixels: 20.0,
            vx_pixels_per_second: 100.0,
            vy_pixels_per_second: -50.0,
            radius_pixels: 8.0,
            ttl_seconds: 2.0,
        }
    }

    #[test]
    fn spawn_and_get_round_trip() {
        let mut world = World::new();
        let id = world.spawn(spec("hero")).expect("valid spec spawns");
        assert_eq!(world.len(), 1);
        let sprite = world.get(id).expect("spawned sprite is stored");
        assert_eq!(sprite.label(), "hero");
        assert_eq!(sprite.x_pixels(), 10.0);
        assert_eq!(sprite.age_seconds(), 0.0);
    }

    #[test]
    fn step_integrates_position_and_ages() {
        let mut world = World::new();
        let id = world.spawn(spec("mover")).expect("valid spec spawns");
        let report = world.step_frame(0.1).expect("valid delta steps");
        assert_eq!(report.advanced_count, 1);
        assert_eq!(report.culled_count, 0);
        let sprite = world.get(id).expect("sprite still live");
        assert_eq!(sprite.x_pixels(), 20.0);
        assert_eq!(sprite.y_pixels(), 15.0);
        assert_eq!(sprite.age_seconds(), 0.1);
    }

    #[test]
    fn step_culls_at_ttl() {
        let mut world = World::new();
        let mut short = spec("short");
        short.ttl_seconds = 0.2;
        world.spawn(short).expect("valid spec spawns");
        world.spawn(spec("long")).expect("valid spec spawns");
        let report = world.step_frame(0.2).expect("valid delta steps");
        assert_eq!(report.culled_count, 1);
        assert_eq!(world.len(), 1);
        assert_eq!(world.sprites()[0].label(), "long");
    }
}
