//! The `ardor-blockout/1` data format. See FORMAT.md for the full
//! specification. Summary: a line-oriented text format; a header line,
//! then one section per block (blocks written in name order):
//!
//! ```text
//! ardor-blockout 1
//! block room static 1 1
//! v 0 0 0
//! v 6 0 0
//! ...
//! f -1 0 1 2 3
//! ...
//! end
//! ```
//!
//! Floats are written with Rust's shortest-round-trip formatting, so a
//! serialised scene parses back to the identical floats, and serialising
//! the parsed scene reproduces the identical bytes. Face loops are
//! stored as vertex indices wound counter-clockwise seen from outside;
//! face planes are derived from the loops on read, and every volume is
//! fully validated on read — a non-convex, open, or degenerate block in
//! a file is a named refusal, never a silent repair.

use crate::error::{Error, Result};
use crate::scene::{Block, Collision, CollisionKind, MAX_BLOCKS, Scene};
use crate::vec3::Vec3;
use crate::volume::{
    ConvexVolume, Face, MAX_FACE_VERTICES, MAX_FACES_PER_BLOCK, MAX_VERTICES_PER_BLOCK, loop_plane,
};

/// The format header line.
pub const FORMAT_HEADER: &str = "ardor-blockout 1";

fn fmt_f64(x: f64) -> String {
    if x == 0.0 {
        "0".to_string()
    } else {
        format!("{x}")
    }
}

/// Serialise a scene to canonical `ardor-blockout/1` text.
pub fn serialize(scene: &Scene) -> String {
    let mut out = String::new();
    out.push_str(FORMAT_HEADER);
    out.push('\n');
    let mut blocks: Vec<&Block> = scene.blocks.iter().collect();
    blocks.sort_by(|a, b| a.name.cmp(&b.name));
    for b in blocks {
        out.push_str(&format!(
            "block {} {} {} {}\n",
            b.name,
            b.collision.kind.as_str(),
            b.collision.layer,
            b.collision.mask
        ));
        for v in &b.volume.vertices {
            out.push_str(&format!(
                "v {} {} {}\n",
                fmt_f64(v.x),
                fmt_f64(v.y),
                fmt_f64(v.z)
            ));
        }
        for f in &b.volume.faces {
            out.push_str(&format!("f {}", f.material));
            for vi in &f.verts {
                out.push_str(&format!(" {vi}"));
            }
            out.push('\n');
        }
        out.push_str("end\n");
    }
    out
}

struct BlockDraft {
    name: String,
    collision: Collision,
    vertices: Vec<Vec3>,
    faces: Vec<(usize, i32, Vec<u32>)>,
    header_line: usize,
}

fn parse_f64(tok: &str, line: usize) -> Result<f64> {
    let v: f64 = tok.parse().map_err(|_| Error::Parse {
        line,
        message: format!("invalid number {tok:?}"),
    })?;
    if !v.is_finite() {
        return Err(Error::Parse {
            line,
            message: format!("non-finite number {tok:?}"),
        });
    }
    Ok(v)
}

/// Parse `ardor-blockout/1` text into a validated scene.
pub fn parse(text: &str) -> Result<Scene> {
    let mut scene = Scene::new();
    let mut draft: Option<BlockDraft> = None;
    let mut saw_header = false;
    let mut last_line = 0usize;
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        last_line = line_no;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !saw_header {
            if line == FORMAT_HEADER {
                saw_header = true;
                continue;
            }
            if line.starts_with("ardor-blockout") {
                return Err(Error::UnsupportedVersion {
                    found: line.to_string(),
                });
            }
            return Err(Error::Parse {
                line: line_no,
                message: format!("expected header {FORMAT_HEADER:?}"),
            });
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        match toks[0] {
            "block" => {
                if draft.is_some() {
                    return Err(Error::Parse {
                        line: line_no,
                        message: "block section opened before the previous 'end'".into(),
                    });
                }
                if toks.len() != 5 {
                    return Err(Error::Parse {
                        line: line_no,
                        message: "expected: block <name> <none|static> <layer> <mask>".into(),
                    });
                }
                crate::scene::validate_name(toks[1])?;
                let kind = CollisionKind::parse(toks[2]).ok_or_else(|| Error::Parse {
                    line: line_no,
                    message: format!("unknown collision kind {:?}", toks[2]),
                })?;
                let layer: u32 = toks[3].parse().map_err(|_| Error::Parse {
                    line: line_no,
                    message: format!("invalid layer {:?}", toks[3]),
                })?;
                let mask: u32 = toks[4].parse().map_err(|_| Error::Parse {
                    line: line_no,
                    message: format!("invalid mask {:?}", toks[4]),
                })?;
                draft = Some(BlockDraft {
                    name: toks[1].to_string(),
                    collision: Collision { kind, layer, mask },
                    vertices: Vec::new(),
                    faces: Vec::new(),
                    header_line: line_no,
                });
            }
            "v" => {
                let d = draft.as_mut().ok_or_else(|| Error::Parse {
                    line: line_no,
                    message: "'v' line outside a block section".into(),
                })?;
                if toks.len() != 4 {
                    return Err(Error::Parse {
                        line: line_no,
                        message: "expected: v <x> <y> <z>".into(),
                    });
                }
                if !d.faces.is_empty() {
                    return Err(Error::Parse {
                        line: line_no,
                        message: "'v' line after 'f' lines in a block section".into(),
                    });
                }
                if d.vertices.len() >= MAX_VERTICES_PER_BLOCK {
                    return Err(Error::LimitExceeded {
                        what: "vertices per block",
                        limit: MAX_VERTICES_PER_BLOCK,
                        actual: d.vertices.len() + 1,
                    });
                }
                d.vertices.push(Vec3::new(
                    parse_f64(toks[1], line_no)?,
                    parse_f64(toks[2], line_no)?,
                    parse_f64(toks[3], line_no)?,
                ));
            }
            "f" => {
                let d = draft.as_mut().ok_or_else(|| Error::Parse {
                    line: line_no,
                    message: "'f' line outside a block section".into(),
                })?;
                if toks.len() < 5 {
                    return Err(Error::Parse {
                        line: line_no,
                        message: "expected: f <material> <i0> <i1> <i2> [i3 ...]".into(),
                    });
                }
                if d.faces.len() >= MAX_FACES_PER_BLOCK {
                    return Err(Error::LimitExceeded {
                        what: "faces per block",
                        limit: MAX_FACES_PER_BLOCK,
                        actual: d.faces.len() + 1,
                    });
                }
                let material: i32 = toks[1].parse().map_err(|_| Error::Parse {
                    line: line_no,
                    message: format!("invalid material {:?}", toks[1]),
                })?;
                let mut idxs: Vec<u32> = Vec::new();
                for tok in &toks[2..] {
                    let idx: u32 = tok.parse().map_err(|_| Error::Parse {
                        line: line_no,
                        message: format!("invalid vertex index {tok:?}"),
                    })?;
                    if idx as usize >= d.vertices.len() {
                        return Err(Error::Parse {
                            line: line_no,
                            message: format!("vertex index {idx} out of range"),
                        });
                    }
                    idxs.push(idx);
                }
                if idxs.len() > MAX_FACE_VERTICES {
                    return Err(Error::LimitExceeded {
                        what: "vertices per face",
                        limit: MAX_FACE_VERTICES,
                        actual: idxs.len(),
                    });
                }
                d.faces.push((line_no, material, idxs));
            }
            "end" => {
                let d = draft.take().ok_or_else(|| Error::Parse {
                    line: line_no,
                    message: "'end' without a block section".into(),
                })?;
                if scene.blocks.len() >= MAX_BLOCKS {
                    return Err(Error::LimitExceeded {
                        what: "blocks per scene",
                        limit: MAX_BLOCKS,
                        actual: scene.blocks.len() + 1,
                    });
                }
                let mut faces: Vec<Face> = Vec::new();
                for (fline, material, idxs) in &d.faces {
                    let points: Vec<Vec3> =
                        idxs.iter().map(|&vi| d.vertices[vi as usize]).collect();
                    let plane = loop_plane(&points).ok_or_else(|| Error::Parse {
                        line: *fline,
                        message: "face loop has zero area".into(),
                    })?;
                    faces.push(Face {
                        plane,
                        verts: idxs.clone(),
                        material: *material,
                    });
                }
                let volume = ConvexVolume {
                    vertices: d.vertices,
                    faces,
                };
                volume.validate()?;
                scene.add_block(Block {
                    name: d.name,
                    volume,
                    collision: d.collision,
                })?;
            }
            other => {
                return Err(Error::Parse {
                    line: line_no,
                    message: format!("unexpected line starting with {other:?}"),
                });
            }
        }
    }
    if !saw_header {
        return Err(Error::Parse {
            line: 1,
            message: format!("expected header {FORMAT_HEADER:?}"),
        });
    }
    if let Some(d) = draft {
        return Err(Error::Parse {
            line: last_line,
            message: format!(
                "block {:?} (line {}) is missing its 'end'",
                d.name, d.header_line
            ),
        });
    }
    Ok(scene)
}
