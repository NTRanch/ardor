//! Terminal entry point: run the TUI app under ratatui.
//!
//! The documented bootstrap (docs.rs/ratatui 0.30.2, crate root):
//! `ratatui::run` initializes the terminal, runs the closure, and
//! restores the terminal on exit (panic hooks included). The loop
//! draws one frame, then reads one crossterm key event; `q` quits.
//! Startup and event reading are the fallible boundaries — both
//! return `std::io::Result`, propagated as the process result.
#![forbid(unsafe_code)]

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui_tui_app_surface::TuiApp;

fn main() -> std::io::Result<()> {
    let app = TuiApp::new();
    ratatui::run(|mut terminal| {
        loop {
            terminal.draw(|frame| app.render(frame))?;
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if key.code == KeyCode::Char('q') {
                        break Ok(());
                    }
                }
                _ => {}
            }
        }
    })
}
