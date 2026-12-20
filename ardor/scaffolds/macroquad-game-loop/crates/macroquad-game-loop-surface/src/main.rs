//! Entry point for the macroquad game-loop template.
//!
//! `window_conf` returns `macroquad::conf::Conf`; the window title
//! and size live on its `miniquad_conf` field (the two-`Conf`
//! shape the docs digest records). The loop is the documented
//! macroquad shape: step state, draw, `next_frame().await`.
//!
//! This binary is compile-gated only in the template's headless
//! gate: creating the window is the named headless limit, so no
//! test runs it.

use macroquad::conf::Conf;
use macroquad::time::get_frame_time;
use macroquad::window::next_frame;
use macroquad_game_loop_surface::GameApp;

fn window_conf() -> Conf {
    Conf {
        miniquad_conf: macroquad::miniquad::conf::Conf {
            window_title: "macroquad-game-loop".to_owned(),
            window_width: 800,
            window_height: 600,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = GameApp::new();
    loop {
        // A rejected frame delta leaves the world unchanged and is
        // recorded on the app (draw renders it); the loop continues.
        if let Err(error) = app.step_frame(get_frame_time()) {
            eprintln!("frame step rejected: {error}");
        }
        app.draw();
        next_frame().await;
    }
}
