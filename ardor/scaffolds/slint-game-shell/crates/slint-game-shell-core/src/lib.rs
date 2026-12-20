//! Framework-free deterministic game-state core for the Slint game shell.
//!
//! One job: own the game's state and its fixed-step transitions, with no
//! dependency on any UI framework, so the state machine can be tested
//! headlessly and driven identically by any surface. The surface crate
//! reads this state after every step and pushes it into Slint
//! properties; user intent enters as [`Input`] values through callbacks.
//!
//! Contracts: every step is a pure function of the current state and one
//! input; tick counts are bounded by [`TICK_COUNT_MAX`]; rejected inputs
//! (an input that is not legal in the current phase) leave the state
//! unchanged and are reported as [`StepOutcome::Rejected`], never a panic.

#![forbid(unsafe_code)]

/// Maximum ticks a single shell session will advance before refusing to
/// step further. A bound, not a target: a real title sets its own.
pub const TICK_COUNT_MAX: u32 = 1_000_000;

/// Score gained per tick while running.
pub const SCORE_PER_TICK: u32 = 10;

/// The mutually exclusive phases of the shell's state machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Title screen; no ticking.
    Title,
    /// Game running; ticks advance the score.
    Running,
    /// Paused; ticks are rejected until resumed.
    Paused,
    /// Session finished; only a reset is legal.
    Finished,
}

/// One unit of user intent, as delivered by a surface callback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    /// Start (from Title) or resume (from Paused).
    Start,
    /// Pause (from Running).
    Pause,
    /// Advance one fixed step (legal only while Running).
    Tick,
    /// End the session (from Running or Paused).
    Finish,
    /// Reset to the Title phase from any phase.
    Reset,
}

/// What one call to [`GameState::step`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepOutcome {
    /// The input was legal and the state advanced.
    Applied,
    /// The input is not legal in the current phase; state unchanged.
    Rejected,
}

/// The shell's deterministic game state.
///
/// Invariants (asserted in `step`): `score == tick_count * SCORE_PER_TICK`
/// while Running/Paused/Finished; `tick_count <= TICK_COUNT_MAX`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameState {
    phase: Phase,
    tick_count: u32,
    score: u32,
}

impl GameState {
    /// A fresh state on the Title phase with zero ticks and zero score.
    pub fn new() -> Self {
        Self {
            phase: Phase::Title,
            tick_count: 0,
            score: 0,
        }
    }

    /// The current phase.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Ticks applied so far this session (bounded by [`TICK_COUNT_MAX`]).
    pub fn tick_count(&self) -> u32 {
        self.tick_count
    }

    /// Score accumulated so far this session.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Whether the shell is in the Running phase (the surface uses this
    /// to drive its tick timer; the core never ticks itself).
    pub fn is_running(&self) -> bool {
        self.phase == Phase::Running
    }

    /// Apply one input. Legal transitions:
    /// Title+Start→Running, Running+Pause→Paused, Paused+Start→Running,
    /// Running+Tick→Running (tick+score advance), Running|Paused+Finish→
    /// Finished, any+Reset→Title (counters cleared). Anything else is
    /// [`StepOutcome::Rejected`] and leaves the state unchanged.
    pub fn step(&mut self, input: Input) -> StepOutcome {
        let next = match (self.phase, input) {
            (Phase::Title, Input::Start) => Phase::Running,
            (Phase::Running, Input::Pause) => Phase::Paused,
            (Phase::Paused, Input::Start) => Phase::Running,
            (Phase::Running, Input::Tick) => {
                if self.tick_count >= TICK_COUNT_MAX {
                    return StepOutcome::Rejected;
                }
                self.tick_count += 1;
                self.score += SCORE_PER_TICK;
                debug_assert_eq!(self.score, self.tick_count * SCORE_PER_TICK);
                return StepOutcome::Applied;
            }
            (Phase::Running | Phase::Paused, Input::Finish) => Phase::Finished,
            (_, Input::Reset) => {
                *self = Self::new();
                return StepOutcome::Applied;
            }
            _ => return StepOutcome::Rejected,
        };
        self.phase = next;
        StepOutcome::Applied
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_state_is_title_with_zero_counters() {
        let state = GameState::new();
        assert_eq!(state.phase(), Phase::Title);
        assert_eq!(state.tick_count(), 0);
        assert_eq!(state.score(), 0);
        assert!(!state.is_running());
    }

    #[test]
    fn start_tick_pause_resume_finish_walk() {
        let mut state = GameState::new();
        assert_eq!(state.step(Input::Start), StepOutcome::Applied);
        assert_eq!(state.step(Input::Tick), StepOutcome::Applied);
        assert_eq!(state.step(Input::Tick), StepOutcome::Applied);
        assert_eq!(state.tick_count(), 2);
        assert_eq!(state.score(), 2 * SCORE_PER_TICK);
        assert_eq!(state.step(Input::Pause), StepOutcome::Applied);
        // A tick while paused is rejected and changes nothing.
        assert_eq!(state.step(Input::Tick), StepOutcome::Rejected);
        assert_eq!(state.tick_count(), 2);
        assert_eq!(state.step(Input::Start), StepOutcome::Applied);
        assert_eq!(state.step(Input::Finish), StepOutcome::Applied);
        assert_eq!(state.phase(), Phase::Finished);
    }

    #[test]
    fn reset_clears_counters_from_any_phase() {
        let mut state = GameState::new();
        assert_eq!(state.step(Input::Start), StepOutcome::Applied);
        assert_eq!(state.step(Input::Tick), StepOutcome::Applied);
        assert_eq!(state.step(Input::Reset), StepOutcome::Applied);
        assert_eq!(state, GameState::new());
    }
}
