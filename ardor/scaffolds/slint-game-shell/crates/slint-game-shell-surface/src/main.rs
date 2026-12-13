//! Slint game shell — surface binary.
//!
//! One job: bind the framework-free core state machine
//! (`slint-game-shell-core`) to the Slint window generated from
//! `ui/app-window.slint`. Properties flow core -> surface (re-pushed
//! after every mutation); callbacks flow surface -> core (each user
//! intent becomes one core [`Input`]). This crate is the only one in
//! the workspace that depends on Slint.
//!
//! Census of record: `~/workspace/rust-framework-templates-20261212/CENSUS.md`
//! row 1 — Slint 1.19.1; licence GPL-3.0-only OR
//! LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0
//! (estate relies on LicenseRef-Slint-Royalty-free-2.0; attribution
//! duty at distribution time — see the scaffold README).

// `deny`, not `forbid`: Slint's generated code carries
// `#[allow(unsafe_code)]` on its vtable statics, and an `allow` cannot
// override a crate-level `forbid` (E0453, proven at this template's
// first build gate, 2026-12-12). `deny` keeps estate code unsafe-free
// while letting the generated module's own allow stand.
#![deny(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;
use slint_game_shell_core::{GameState, Input, Phase};

slint::include_modules!();

/// The phase's stable label, as shown by the window's `phase-label`
/// property. Kept in the surface: presentation is a surface concern.
fn phase_label(phase: Phase) -> &'static str {
    match phase {
        Phase::Title => "title",
        Phase::Running => "running",
        Phase::Paused => "paused",
        Phase::Finished => "finished",
    }
}

/// Push the full core state into the window's properties. Called once
/// at startup and after every applied or rejected input, so the UI can
/// never drift from the core.
fn push_state(window: &AppWindow, state: &GameState) {
    window.set_phase_label(phase_label(state.phase()).into());
    // Counters are u32 in the core and int (i32) in Slint; both are
    // bounded well inside i32 (tick bound 1_000_000, score bound
    // 10_000_000), and the conversion is checked, never cast blindly.
    let ticks = i32::try_from(state.tick_count()).expect("tick count exceeds Slint int range");
    let score = i32::try_from(state.score()).expect("score exceeds Slint int range");
    window.set_tick_count(ticks);
    window.set_score(score);
}

/// Register one window callback so it steps the shared core state with
/// `input` and re-pushes the state afterwards.
fn bind_input(window: &AppWindow, state: &Rc<RefCell<GameState>>, input: Input, register: fn(&AppWindow, Box<dyn Fn()>)) {
    let weak = window.as_weak();
    let state = Rc::clone(state);
    register(
        window,
        Box::new(move || {
            state.borrow_mut().step(input);
            if let Some(window) = weak.upgrade() {
                push_state(&window, &state.borrow());
            }
        }),
    );
}

fn main() -> Result<(), slint::PlatformError> {
    let state = Rc::new(RefCell::new(GameState::new()));
    let window = AppWindow::new()?;

    bind_input(&window, &state, Input::Start, |w, f| w.on_start_requested(f));
    bind_input(&window, &state, Input::Pause, |w, f| w.on_pause_requested(f));
    bind_input(&window, &state, Input::Tick, |w, f| w.on_tick_step(f));
    bind_input(&window, &state, Input::Finish, |w, f| w.on_finish_requested(f));
    bind_input(&window, &state, Input::Reset, |w, f| w.on_reset_requested(f));

    push_state(&window, &state.borrow());
    window.run()
}
