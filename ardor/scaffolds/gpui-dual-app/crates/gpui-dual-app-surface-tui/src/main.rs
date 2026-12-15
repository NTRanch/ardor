//! Terminal entry point: run the TUI surface under ratatui.
//!
//! The documented bootstrap (docs.rs/ratatui 0.30.2, crate root):
//! `ratatui::run` initializes the terminal, runs the closure, and
//! restores the terminal on exit (panic hooks included). The loop
//! draws one frame, then reads one crossterm key event: characters
//! edit the draft, Enter adds it, `d` removes the first listed
//! item, `q` quits. Startup and event reading are the fallible
//! boundaries — both return `std::io::Result`, propagated as the
//! process result.
#![forbid(unsafe_code)]

use gpui_dual_app_surface_tui::TuiApp;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};

fn main() -> std::io::Result<()> {
    let mut app = TuiApp::new();
    ratatui::run(|terminal| {
        loop {
            terminal.draw(|frame| app.render(frame))?;
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                    KeyCode::Char('q') => break Ok(()),
                    KeyCode::Enter => {
                        let _result = app.add_draft();
                    }
                    KeyCode::Backspace => {
                        let mut draft = app.draft().to_owned();
                        draft.pop();
                        app.set_draft(&draft);
                    }
                    KeyCode::Char('d') if app.draft().is_empty() => {
                        if let Some(first) = app.store().list().first() {
                            let _result = app.remove_by_id(first.id());
                        }
                    }
                    KeyCode::Char(c) => {
                        let mut draft = app.draft().to_owned();
                        draft.push(c);
                        app.set_draft(&draft);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    })
}
