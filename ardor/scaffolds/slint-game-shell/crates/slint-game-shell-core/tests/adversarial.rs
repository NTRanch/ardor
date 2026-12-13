//! Adversarial tests for the core state machine: illegal inputs are
//! rejected without mutating state, and the tick bound is a hard stop.

use slint_game_shell_core::{GameState, Input, Phase, StepOutcome, TICK_COUNT_MAX};

#[test]
fn illegal_inputs_are_rejected_and_do_not_mutate() {
    // Tick, Pause, and Finish are all illegal on the Title phase.
    for input in [Input::Tick, Input::Pause, Input::Finish] {
        let mut state = GameState::new();
        let before = state;
        assert_eq!(state.step(input), StepOutcome::Rejected, "input {input:?}");
        assert_eq!(state, before, "rejected input {input:?} mutated state");
    }
    // Start is illegal while already Running; Tick is illegal once Finished.
    let mut state = GameState::new();
    assert_eq!(state.step(Input::Start), StepOutcome::Applied);
    let before = state;
    assert_eq!(state.step(Input::Start), StepOutcome::Rejected);
    assert_eq!(state, before);
    assert_eq!(state.step(Input::Finish), StepOutcome::Applied);
    assert_eq!(state.phase(), Phase::Finished);
    let before = state;
    assert_eq!(state.step(Input::Tick), StepOutcome::Rejected);
    assert_eq!(state, before);
}

#[test]
fn tick_bound_is_a_hard_stop() {
    let mut state = GameState::new();
    assert_eq!(state.step(Input::Start), StepOutcome::Applied);
    for _ in 0..TICK_COUNT_MAX {
        assert_eq!(state.step(Input::Tick), StepOutcome::Applied);
    }
    assert_eq!(state.tick_count(), TICK_COUNT_MAX);
    let before = state;
    assert_eq!(state.step(Input::Tick), StepOutcome::Rejected);
    assert_eq!(state, before);
}
