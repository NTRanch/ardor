//! The command stack, per the estate editor command-stack standard
//! (~/workspace/fyrox-adaptation-review-20261130/EDITOR-COMMAND-STACK-STANDARD.md):
//! every mutation of a scene flows through a named command; there is no
//! direct-mutation path. A command is a data payload (its parameters plus
//! the state it captures), inspectable on the stack, with execute / undo
//! / redo behaviour.
//!
//! Undo state follows the studied Cyclops pattern — whole-state snapshots
//! captured at first execution — generalised from per-block snapshots to
//! a whole-scene snapshot payload, so undo and redo restore byte-identical
//! state by construction and redo replays the captured result instead of
//! recomputing (the studied compute-once-and-cache rule).

use crate::error::{Error, Result};
use crate::scene::{Block, Scene};

/// Maximum commands held in the undo history.
pub const MAX_UNDO_HISTORY: usize = 1024;

/// A named, inspectable scene mutation.
pub trait Command {
    /// The command's wire name (e.g. `"subtract_block"`).
    fn name(&self) -> &str;
    /// Apply the command. Executing an already-executed command replays
    /// its captured result (this is what redo uses).
    fn execute(&mut self, scene: &mut Scene) -> Result<()>;
    /// Restore the state captured before execution.
    fn undo(&mut self, scene: &mut Scene) -> Result<()>;
    /// Restore the state captured at execution.
    fn redo(&mut self, scene: &mut Scene) -> Result<()>;
}

/// Before/after whole-scene snapshot payload shared by commands.
#[derive(Clone, Debug, Default)]
pub struct Snapshots {
    before: Option<Vec<Block>>,
    after: Option<Vec<Block>>,
}

impl Snapshots {
    /// Capture the before state (first execution only).
    pub fn begin(&mut self, scene: &Scene) {
        if self.before.is_none() {
            self.before = Some(scene.blocks.clone());
        }
    }

    /// Capture the after state.
    pub fn finish(&mut self, scene: &Scene) {
        self.after = Some(scene.blocks.clone());
    }

    /// True once the command has executed and captured its result.
    pub fn is_executed(&self) -> bool {
        self.after.is_some()
    }

    /// Restore the before state.
    pub fn undo(&self, scene: &mut Scene) -> Result<()> {
        scene.blocks = self.before.clone().ok_or(Error::NothingToUndo)?;
        Ok(())
    }

    /// Restore the after state.
    pub fn redo(&self, scene: &mut Scene) -> Result<()> {
        scene.blocks = self.after.clone().ok_or(Error::NothingToRedo)?;
        Ok(())
    }
}

/// The shared execute body for snapshot-based commands: replay the
/// captured result when already executed; otherwise capture the before
/// state, apply, capture the after state, and restore the before state
/// on any refusal.
pub fn snap_execute(
    snap: &mut Snapshots,
    scene: &mut Scene,
    apply: impl FnOnce(&mut Scene) -> Result<()>,
) -> Result<()> {
    if snap.is_executed() {
        return snap.redo(scene);
    }
    snap.begin(scene);
    match apply(scene) {
        Ok(()) => {
            snap.finish(scene);
            Ok(())
        }
        Err(e) => {
            let _ = snap.undo(scene);
            Err(e)
        }
    }
}

/// The undo/redo stacks. Executing a command clears the redo history.
#[derive(Default)]
pub struct CommandStack {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
}

impl CommandStack {
    /// An empty stack.
    pub fn new() -> CommandStack {
        CommandStack::default()
    }

    /// Execute a command and push it onto the undo history. The command
    /// is executed first; a refused command is not pushed.
    pub fn execute(&mut self, scene: &mut Scene, mut cmd: Box<dyn Command>) -> Result<()> {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            return Err(Error::LimitExceeded {
                what: "undo history",
                limit: MAX_UNDO_HISTORY,
                actual: self.undo_stack.len() + 1,
            });
        }
        cmd.execute(scene)?;
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
        Ok(())
    }

    /// Undo the most recent command.
    pub fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        let mut cmd = self.undo_stack.pop().ok_or(Error::NothingToUndo)?;
        cmd.undo(scene)?;
        self.redo_stack.push(cmd);
        Ok(())
    }

    /// Redo the most recently undone command.
    pub fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        let mut cmd = self.redo_stack.pop().ok_or(Error::NothingToRedo)?;
        cmd.redo(scene)?;
        self.undo_stack.push(cmd);
        Ok(())
    }

    /// Number of commands that can be undone.
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Number of commands that can be redone.
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Names of the commands on the undo stack, oldest first — the stack
    /// is inspectable.
    pub fn undo_names(&self) -> Vec<&str> {
        self.undo_stack.iter().map(|c| c.name()).collect()
    }
}

/// A composite command: children execute in order and undo in reverse
/// order (the studied CommandUndoList pattern). If a child refuses
/// during execution, the already-executed children are undone in reverse
/// and the refusal is returned — a composite never applies partially.
pub struct CommandList {
    /// The composite's label, reported as its command name.
    pub label: String,
    /// Child commands, in execution order.
    pub commands: Vec<Box<dyn Command>>,
}

impl Command for CommandList {
    fn name(&self) -> &str {
        &self.label
    }

    fn execute(&mut self, scene: &mut Scene) -> Result<()> {
        for i in 0..self.commands.len() {
            if let Err(e) = self.commands[i].execute(scene) {
                for cmd in self.commands[..i].iter_mut().rev() {
                    let _ = cmd.undo(scene);
                }
                return Err(e);
            }
        }
        Ok(())
    }

    fn undo(&mut self, scene: &mut Scene) -> Result<()> {
        for cmd in self.commands.iter_mut().rev() {
            cmd.undo(scene)?;
        }
        Ok(())
    }

    fn redo(&mut self, scene: &mut Scene) -> Result<()> {
        for cmd in self.commands.iter_mut() {
            cmd.redo(scene)?;
        }
        Ok(())
    }
}
