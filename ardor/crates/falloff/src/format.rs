//! Text and binary formats for the accumulation field.
//!
//! Surface text: one point per line, `px py pz nx ny nz` (decimal
//! `f32`), `#` comments and blank lines ignored.
//!
//! Params text: `key = value` lines. Required keys: `anchor`
//! (x,y,z), `width`, `mix_factor`, `noise_offset`, `noise_seed`
//! (u64), `noise_scale`, `noise_detail`, `noise_roughness`,
//! `noise_lacunarity`, `max_thickness`, `curve` (x:y pairs joined
//! by commas). Unknown or missing keys are errors — the parameter
//! surface is explicit, never defaulted.
//!
//! Field binary (`ACCF`): magic `ACCF`, u16 version, u32 point
//! count, then per point coverage and thickness as little-endian
//! `f32`. Field text: a `# accf-text 1 count=N` header, then one
//! `coverage thickness` line per point. Rust's `f32` Display is
//! shortest-round-trip, so the text form is exact.

use crate::{Curve, FalloffError, FalloffParams, FieldPoint, NoiseParams, Surface, SurfacePoint};

pub const FIELD_MAGIC: &[u8; 4] = b"ACCF";
pub const FIELD_VERSION: u16 = 1;
const FIELD_HEADER_BYTES: usize = 4 + 2 + 4;
const FIELD_POINT_BYTES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    SurfaceLine { line: usize, text: String },
    ParamsLine { line: usize, text: String },
    UnknownKey { line: usize, key: String },
    DuplicateKey { line: usize, key: String },
    MissingKey { key: &'static str },
    BadValue { key: &'static str, text: String },
    BadMagic,
    BadVersion { version: u16 },
    Truncated { expected: usize, actual: usize },
    TrailingBytes { extra: usize },
    Field(FalloffError),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SurfaceLine { line, text } => {
                write!(f, "surface line {line}: cannot parse {text:?}")
            }
            Self::ParamsLine { line, text } => {
                write!(
                    f,
                    "params line {line}: expected `key = value`, got {text:?}"
                )
            }
            Self::UnknownKey { line, key } => write!(f, "params line {line}: unknown key {key:?}"),
            Self::DuplicateKey { line, key } => {
                write!(f, "params line {line}: duplicate key {key:?}")
            }
            Self::MissingKey { key } => write!(f, "params: missing required key {key:?}"),
            Self::BadValue { key, text } => write!(f, "params key {key:?}: bad value {text:?}"),
            Self::BadMagic => write!(f, "field: bad magic (not an ACCF file)"),
            Self::BadVersion { version } => write!(f, "field: unsupported version {version}"),
            Self::Truncated { expected, actual } => {
                write!(
                    f,
                    "field: truncated (expected {expected} bytes, got {actual})"
                )
            }
            Self::TrailingBytes { extra } => write!(f, "field: {extra} trailing bytes"),
            Self::Field(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FormatError {}

impl From<FalloffError> for FormatError {
    fn from(e: FalloffError) -> Self {
        Self::Field(e)
    }
}

fn parse_f32(text: &str) -> Option<f32> {
    text.parse::<f32>().ok()
}

pub fn parse_surface(text: &str) -> Result<Surface, FormatError> {
    let mut points = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 6 {
            return Err(FormatError::SurfaceLine {
                line: i + 1,
                text: raw.to_string(),
            });
        }
        let mut v = [0.0f32; 6];
        for (j, field) in fields.iter().enumerate() {
            v[j] = parse_f32(field).ok_or_else(|| FormatError::SurfaceLine {
                line: i + 1,
                text: raw.to_string(),
            })?;
        }
        points.push(SurfacePoint {
            position: [v[0], v[1], v[2]],
            normal: [v[3], v[4], v[5]],
        });
    }
    Ok(Surface::new(points)?)
}

fn take<'a>(
    seen: &mut Vec<&'a str>,
    key: &'static str,
    value: &'a str,
    line: usize,
) -> Result<&'a str, FormatError> {
    if seen.contains(&key) {
        return Err(FormatError::DuplicateKey {
            line,
            key: key.to_string(),
        });
    }
    seen.push(key);
    Ok(value)
}

pub fn parse_params(text: &str) -> Result<FalloffParams, FormatError> {
    let mut anchor = None;
    let mut width = None;
    let mut mix_factor = None;
    let mut noise_offset = None;
    let mut noise_seed = None;
    let mut noise_scale = None;
    let mut noise_detail = None;
    let mut noise_roughness = None;
    let mut noise_lacunarity = None;
    let mut max_thickness = None;
    let mut curve = None;
    let mut seen: Vec<&str> = Vec::new();

    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| FormatError::ParamsLine {
                line: line_no,
                text: raw.to_string(),
            })?;
        let (key, value) = (key.trim(), value.trim());
        let bad = |k: &'static str| FormatError::BadValue {
            key: k,
            text: value.to_string(),
        };
        match key {
            "anchor" => {
                let v = take(&mut seen, "anchor", value, line_no)?;
                let parts: Vec<&str> = v.split(',').collect();
                if parts.len() != 3 {
                    return Err(bad("anchor"));
                }
                let mut a = [0.0f32; 3];
                for (j, part) in parts.iter().enumerate() {
                    a[j] = parse_f32(part.trim()).ok_or_else(|| bad("anchor"))?;
                }
                anchor = Some(a);
            }
            "width" => {
                let v = take(&mut seen, "width", value, line_no)?;
                width = Some(parse_f32(v).ok_or_else(|| bad("width"))?);
            }
            "mix_factor" => {
                let v = take(&mut seen, "mix_factor", value, line_no)?;
                mix_factor = Some(parse_f32(v).ok_or_else(|| bad("mix_factor"))?);
            }
            "noise_offset" => {
                let v = take(&mut seen, "noise_offset", value, line_no)?;
                noise_offset = Some(parse_f32(v).ok_or_else(|| bad("noise_offset"))?);
            }
            "noise_seed" => {
                let v = take(&mut seen, "noise_seed", value, line_no)?;
                noise_seed = Some(v.parse::<u64>().map_err(|_| bad("noise_seed"))?);
            }
            "noise_scale" => {
                let v = take(&mut seen, "noise_scale", value, line_no)?;
                noise_scale = Some(parse_f32(v).ok_or_else(|| bad("noise_scale"))?);
            }
            "noise_detail" => {
                let v = take(&mut seen, "noise_detail", value, line_no)?;
                noise_detail = Some(parse_f32(v).ok_or_else(|| bad("noise_detail"))?);
            }
            "noise_roughness" => {
                let v = take(&mut seen, "noise_roughness", value, line_no)?;
                noise_roughness = Some(parse_f32(v).ok_or_else(|| bad("noise_roughness"))?);
            }
            "noise_lacunarity" => {
                let v = take(&mut seen, "noise_lacunarity", value, line_no)?;
                noise_lacunarity = Some(parse_f32(v).ok_or_else(|| bad("noise_lacunarity"))?);
            }
            "max_thickness" => {
                let v = take(&mut seen, "max_thickness", value, line_no)?;
                max_thickness = Some(parse_f32(v).ok_or_else(|| bad("max_thickness"))?);
            }
            "curve" => {
                let v = take(&mut seen, "curve", value, line_no)?;
                let mut pts = Vec::new();
                for pair in v.split(',') {
                    let (xs, ys) = pair.split_once(':').ok_or_else(|| bad("curve"))?;
                    let x = parse_f32(xs.trim()).ok_or_else(|| bad("curve"))?;
                    let y = parse_f32(ys.trim()).ok_or_else(|| bad("curve"))?;
                    pts.push((x, y));
                }
                curve = Some(Curve::new(pts).map_err(|e| FormatError::Field(e.into()))?);
            }
            _ => {
                return Err(FormatError::UnknownKey {
                    line: line_no,
                    key: key.to_string(),
                });
            }
        }
    }

    let params = FalloffParams {
        anchor: anchor.ok_or(FormatError::MissingKey { key: "anchor" })?,
        width: width.ok_or(FormatError::MissingKey { key: "width" })?,
        mix_factor: mix_factor.ok_or(FormatError::MissingKey { key: "mix_factor" })?,
        noise_offset: noise_offset.ok_or(FormatError::MissingKey {
            key: "noise_offset",
        })?,
        noise: NoiseParams {
            seed: noise_seed.ok_or(FormatError::MissingKey { key: "noise_seed" })?,
            scale: noise_scale.ok_or(FormatError::MissingKey { key: "noise_scale" })?,
            detail: noise_detail.ok_or(FormatError::MissingKey {
                key: "noise_detail",
            })?,
            roughness: noise_roughness.ok_or(FormatError::MissingKey {
                key: "noise_roughness",
            })?,
            lacunarity: noise_lacunarity.ok_or(FormatError::MissingKey {
                key: "noise_lacunarity",
            })?,
        },
        curve: curve.ok_or(FormatError::MissingKey { key: "curve" })?,
        max_thickness: max_thickness.ok_or(FormatError::MissingKey {
            key: "max_thickness",
        })?,
    };
    params.validate()?;
    Ok(params)
}

pub fn write_field_binary(field: &[FieldPoint]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FIELD_HEADER_BYTES + field.len() * FIELD_POINT_BYTES);
    out.extend_from_slice(FIELD_MAGIC);
    out.extend_from_slice(&FIELD_VERSION.to_le_bytes());
    out.extend_from_slice(&(field.len() as u32).to_le_bytes());
    for p in field {
        out.extend_from_slice(&p.coverage.to_le_bytes());
        out.extend_from_slice(&p.thickness.to_le_bytes());
    }
    out
}

pub fn read_field_binary(bytes: &[u8]) -> Result<Vec<FieldPoint>, FormatError> {
    if bytes.len() < FIELD_HEADER_BYTES {
        return Err(FormatError::Truncated {
            expected: FIELD_HEADER_BYTES,
            actual: bytes.len(),
        });
    }
    if &bytes[0..4] != FIELD_MAGIC {
        return Err(FormatError::BadMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != FIELD_VERSION {
        return Err(FormatError::BadVersion { version });
    }
    let count = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
    if count > crate::POINTS_MAX {
        return Err(FormatError::Field(FalloffError::SurfaceTooLarge {
            points: count,
        }));
    }
    let expected = FIELD_HEADER_BYTES + count * FIELD_POINT_BYTES;
    if bytes.len() < expected {
        return Err(FormatError::Truncated {
            expected,
            actual: bytes.len(),
        });
    }
    if bytes.len() > expected {
        return Err(FormatError::TrailingBytes {
            extra: bytes.len() - expected,
        });
    }
    let mut field = Vec::with_capacity(count);
    for i in 0..count {
        // Bounds are proven by the `expected` length check above:
        // every index here is < bytes.len() by construction.
        let base = FIELD_HEADER_BYTES + i * FIELD_POINT_BYTES;
        let coverage = f32::from_le_bytes([
            bytes[base],
            bytes[base + 1],
            bytes[base + 2],
            bytes[base + 3],
        ]);
        let thickness = f32::from_le_bytes([
            bytes[base + 4],
            bytes[base + 5],
            bytes[base + 6],
            bytes[base + 7],
        ]);
        field.push(FieldPoint {
            coverage,
            thickness,
        });
    }
    Ok(field)
}

pub fn write_field_text(field: &[FieldPoint]) -> String {
    let mut out = format!("# accf-text 1 count={}\n", field.len());
    for p in field {
        out.push_str(&format!("{} {}\n", p.coverage, p.thickness));
    }
    out
}

pub fn parse_field_text(text: &str) -> Result<Vec<FieldPoint>, FormatError> {
    let mut field = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 2 {
            return Err(FormatError::SurfaceLine {
                line: i + 1,
                text: raw.to_string(),
            });
        }
        let coverage = parse_f32(fields[0]).ok_or_else(|| FormatError::SurfaceLine {
            line: i + 1,
            text: raw.to_string(),
        })?;
        let thickness = parse_f32(fields[1]).ok_or_else(|| FormatError::SurfaceLine {
            line: i + 1,
            text: raw.to_string(),
        })?;
        field.push(FieldPoint {
            coverage,
            thickness,
        });
    }
    Ok(field)
}
