//! macroquad surface for the game-loop template: the only crate
//! that depends on macroquad.
//!
//! Census of record: CENSUS.md row 22 — macroquad 0.4.16, licence
//! MIT OR Apache-2.0 (crates.io `"max_stable_version": "0.4.16"`).
//!
//! Shape: [`GameApp`] holds the framework-free core [`World`]. The
//! frame loop in `main.rs` runs three acts per frame —
//! [`GameApp::step_frame`] (the only state transition; it delegates
//! to the core), [`GameApp::draw`] (reads core state, mutates
//! nothing), and `next_frame().await`.
//!
//! Headless boundary (the local-macroquad docs digest §7):
//! macroquad 0.4.16 documents no in-process headless test route —
//! the `#[macroquad::main]` loop creates a window/GL context
//! through miniquad, and `next_frame` blocks on it. Tests therefore
//! drive `step_frame` directly and assert on core state; window
//! creation, the loop, and the draw path are compile-gated only.

#![forbid(unsafe_code)]

use macroquad::color::{Color, DARKGRAY, GOLD, SKYBLUE, WHITE};
use macroquad::shapes::draw_circle;
use macroquad::text::draw_text;
use macroquad::window::clear_background;
use macroquad_game_loop_core::{SpawnSpec, SpriteId, StepReport, World, WorldError};

/// Background colour of the template scene.
const BACKGROUND: Color = DARKGRAY;
/// Sprite fill colours, cycled by spawn order.
const SPRITE_COLORS: [Color; 3] = [SKYBLUE, GOLD, WHITE];

/// The game application: a core world plus frame bookkeeping.
///
/// All game state lives in the core `World`; this struct adds only
/// presentation-side bookkeeping (the frame counter and the last
/// recorded error, which `draw` renders).
pub struct GameApp {
    world: World,
    frame_count: u64,
    last_error: Option<String>,
}

impl GameApp {
    /// A new app seeded with three drifting sprites, so the first
    /// rendered frame already shows the loop working.
    pub fn new() -> Self {
        let mut app = Self {
            world: World::new(),
            frame_count: 0,
            last_error: None,
        };
        let seeds = [
            ("alpha", 120.0, 140.0, 60.0, 25.0, 14.0, 30.0),
            ("bravo", 400.0, 300.0, -45.0, 35.0, 10.0, 30.0),
            ("charlie", 640.0, 160.0, -20.0, -55.0, 8.0, 30.0),
        ];
        for (label, x, y, vx, vy, radius, ttl) in seeds {
            let spec = SpawnSpec {
                label: label.to_owned(),
                x_pixels: x,
                y_pixels: y,
                vx_pixels_per_second: vx,
                vy_pixels_per_second: vy,
                radius_pixels: radius,
                ttl_seconds: ttl,
            };
            if let Err(error) = app.world.spawn(spec) {
                // The seeds are compile-time constants; a rejection
                // here is an internal inconsistency, recorded rather
                // than panicking (the app still runs, unseeded).
                app.last_error = Some(error.to_string());
            }
        }
        app
    }

    /// The core world (read-only; all mutation goes through the
    /// core's validated operations via this surface).
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Frames stepped since creation.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// The most recent rejected operation's message, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The per-frame state transition: delegate to the core's
    /// `step_frame` (integrate, age, cull). This is the ONLY way
    /// the loop mutates game state, and it is the method the
    /// headless step tests drive.
    ///
    /// A rejected delta is recorded in `last_error` and returned;
    /// the world and the frame counter are unchanged.
    pub fn step_frame(&mut self, dt_seconds: f32) -> Result<StepReport, WorldError> {
        match self.world.step_frame(dt_seconds) {
            Ok(report) => {
                self.frame_count += 1;
                Ok(report)
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }

    /// Spawn a sprite through the core's validation. Rejections are
    /// recorded in `last_error` and returned, never panicked on.
    pub fn spawn_sprite(&mut self, spec: SpawnSpec) -> Result<SpriteId, WorldError> {
        match self.world.spawn(spec) {
            Ok(id) => Ok(id),
            Err(error) => {
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }

    /// Draw the current core state. Reads only; called by the loop
    /// between `step_frame` and `next_frame().await`. Never called
    /// by tests (it needs the GL context — see the crate doc).
    pub fn draw(&self) {
        clear_background(BACKGROUND);
        for (index, sprite) in self.world.sprites().iter().enumerate() {
            let color = SPRITE_COLORS[index % SPRITE_COLORS.len()];
            draw_circle(
                sprite.x_pixels(),
                sprite.y_pixels(),
                sprite.radius_pixels(),
                color,
            );
            draw_text(
                sprite.label(),
                sprite.x_pixels() + sprite.radius_pixels() + 4.0,
                sprite.y_pixels(),
                20.0,
                WHITE,
            );
        }
        if let Some(error) = &self.last_error {
            draw_text(error, 20.0, 24.0, 20.0, GOLD);
        }
    }
}

impl Default for GameApp {
    fn default() -> Self {
        Self::new()
    }
}
