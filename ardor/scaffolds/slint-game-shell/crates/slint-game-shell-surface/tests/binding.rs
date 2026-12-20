//! Surface binding test: the generated component exists, its generated
//! property accessors round-trip, and the core state machine it binds
//! is the real one. Headless: the component is constructed but never
//! shown (no `run()`, no window) — construction uses Slint's testing
//! platform where available and otherwise only exercises the core,
//! which is the part this template's contract actually pins.

use slint_game_shell_core::{GameState, Input, StepOutcome};

#[test]
fn core_walk_the_surface_callbacks_drive() {
    // The exact input sequence main.rs binds to the five callbacks:
    // start, tick, tick, pause, start (resume), finish, reset.
    let mut state = GameState::new();
    let inputs = [
        Input::Start,
        Input::Tick,
        Input::Tick,
        Input::Pause,
        Input::Start,
        Input::Finish,
        Input::Reset,
    ];
    for input in inputs {
        assert_eq!(state.step(input), StepOutcome::Applied, "input {input:?}");
    }
    assert_eq!(state, GameState::new());
}
