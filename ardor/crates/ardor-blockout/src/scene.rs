//! The scene: an ordered set of named blocks. Each block is one convex
//! volume plus its inherent collision settings (the studied Cyclops
//! model: collision is a property of the block, not a separate system).
//! Blocks are addressed by name in commands and in the data format.

use crate::error::{Error, Result};
use crate::volume::ConvexVolume;

/// Maximum blocks in a scene.
pub const MAX_BLOCKS: usize = 1024;
/// Maximum block name length.
pub const MAX_NAME_LEN: usize = 64;

/// Collision behaviour of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionKind {
    /// No collision.
    None,
    /// Static collision (the studied default).
    Static,
}

impl CollisionKind {
    /// The format spelling of this kind.
    pub fn as_str(&self) -> &'static str {
        match self {
            CollisionKind::None => "none",
            CollisionKind::Static => "static",
        }
    }

    /// Parse the format spelling.
    pub fn parse(s: &str) -> Option<CollisionKind> {
        match s {
            "none" => Some(CollisionKind::None),
            "static" => Some(CollisionKind::Static),
            _ => None,
        }
    }
}

/// A block's collision settings: kind plus physics layer/mask, carried
/// from the studied design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Collision {
    /// Collision behaviour.
    pub kind: CollisionKind,
    /// Physics layer bits.
    pub layer: u32,
    /// Physics mask bits.
    pub mask: u32,
}

impl Default for Collision {
    fn default() -> Self {
        Collision {
            kind: CollisionKind::Static,
            layer: 1,
            mask: 1,
        }
    }
}

/// One named block: a convex volume with collision settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Unique block name.
    pub name: String,
    /// The block's convex volume, in scene space.
    pub volume: ConvexVolume,
    /// The block's collision settings.
    pub collision: Collision,
}

/// Validate a block name: `[A-Za-z0-9_~-]{1,64}`. The `~` character is
/// admitted so generated fragment names (`<target>~<n>`) are valid; it is
/// reserved by convention for generated names.
pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > MAX_NAME_LEN
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'~')
    {
        return Err(Error::InvalidName {
            name: name.to_string(),
        });
    }
    Ok(())
}

/// A blockout scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// Blocks in scene order.
    pub blocks: Vec<Block>,
}

impl Scene {
    /// An empty scene.
    pub fn new() -> Scene {
        Scene { blocks: Vec::new() }
    }

    /// Index of the named block, if present.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.blocks.iter().position(|b| b.name == name)
    }

    /// The named block, or a named refusal.
    pub fn get(&self, name: &str) -> Result<&Block> {
        self.blocks
            .iter()
            .find(|b| b.name == name)
            .ok_or_else(|| Error::UnknownBlock {
                name: name.to_string(),
            })
    }

    /// Mutable access to the named block, or a named refusal.
    pub fn get_mut(&mut self, name: &str) -> Result<&mut Block> {
        self.blocks
            .iter_mut()
            .find(|b| b.name == name)
            .ok_or_else(|| Error::UnknownBlock {
                name: name.to_string(),
            })
    }

    /// Add a block, validating its name, the scene limit, name uniqueness,
    /// and the volume itself.
    pub fn add_block(&mut self, block: Block) -> Result<()> {
        validate_name(&block.name)?;
        if self.blocks.len() >= MAX_BLOCKS {
            return Err(Error::LimitExceeded {
                what: "blocks per scene",
                limit: MAX_BLOCKS,
                actual: self.blocks.len() + 1,
            });
        }
        if self.index_of(&block.name).is_some() {
            return Err(Error::DuplicateName {
                name: block.name.clone(),
            });
        }
        block.volume.validate()?;
        self.blocks.push(block);
        Ok(())
    }

    /// Remove the named block, returning it with its former index.
    pub fn remove_block(&mut self, name: &str) -> Result<(usize, Block)> {
        let idx = self.index_of(name).ok_or_else(|| Error::UnknownBlock {
            name: name.to_string(),
        })?;
        Ok((idx, self.blocks.remove(idx)))
    }

    /// Validate the whole scene: names, uniqueness, limits, and every
    /// block's volume.
    pub fn validate(&self) -> Result<()> {
        if self.blocks.len() > MAX_BLOCKS {
            return Err(Error::LimitExceeded {
                what: "blocks per scene",
                limit: MAX_BLOCKS,
                actual: self.blocks.len(),
            });
        }
        for (i, b) in self.blocks.iter().enumerate() {
            validate_name(&b.name)?;
            if self.blocks[..i].iter().any(|o| o.name == b.name) {
                return Err(Error::DuplicateName {
                    name: b.name.clone(),
                });
            }
            b.volume.validate()?;
        }
        Ok(())
    }
}
