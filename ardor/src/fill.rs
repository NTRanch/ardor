//! Flood fill against line art, with the gap census
//! (OpenToonz adaptation inventory §2.4, Item 4): the
//! `paint_fill` tool's engine, pure over RGBA buffers so
//! the tool handler is only argument plumbing.
//!
//! The contract, shared with torogao-paint's `FillRegion`
//! op: a fill either succeeds into an enclosed region or
//! reports exactly where the region is unclosed — never a
//! silent leak. Here the line art is a separate image: a
//! pixel is a **barrier** when it is opaque enough
//! (alpha >= 128) and dark enough (integer luminance at
//! or below the caller's barrier ceiling). A seed's
//! region is the 4-connected set of non-barrier pixels
//! containing it; the region is unclosed when it reaches
//! the image edge. An unclosed region is never painted.
//!
//! Gap locations are reported two ways, both exact:
//! `escape_points` — every region pixel on the image
//! edge; and `gap_points` — region pixels pinched
//! between barrier pixels on two opposing sides, which
//! is where the fill passed through the line (for an
//! axis-aligned wall, exactly the missing pixel).
//!
//! Determinism: fixed integer math, fixed traversal, the
//! codec's fixed zlib level — same inputs give a
//! byte-identical output image and an identical census.

use std::collections::{BTreeMap, HashSet};

/// List caps for the census point sets: the counts are
/// always exact; the points are complete unless the
/// matching `*_truncated` flag says otherwise.
pub const POINT_LIST_CAP: usize = 10_000;

/// One fill request: a seed point plus its paint, named
/// either directly (`color`) or by palette reference
/// (`style`). Exactly one of the two is set — the tool
/// handler enforces that as a params rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillSeed {
    /// Seed x, image px.
    pub x: u32,
    /// Seed y, image px.
    pub y: u32,
    /// Palette style name, resolved against the call's
    /// palette.
    pub style: Option<String>,
    /// Direct RGBA colour.
    pub color: Option<[u8; 4]>,
}

/// What happened to one seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedStatus {
    /// The region was enclosed and painted.
    Filled,
    /// The region reaches the image edge; nothing was
    /// painted for this seed.
    Unclosed,
    /// The seed names a style the palette does not
    /// carry; nothing was painted.
    UnresolvedStyle,
    /// The seed sits on a barrier (line) pixel.
    SeedOnLine,
    /// The seed is outside the image.
    SeedOutside,
}

impl SeedStatus {
    /// The census spelling.
    pub fn as_str(&self) -> &'static str {
        match self {
            SeedStatus::Filled => "filled",
            SeedStatus::Unclosed => "unclosed",
            SeedStatus::UnresolvedStyle => "unresolved_style",
            SeedStatus::SeedOnLine => "seed_on_line",
            SeedStatus::SeedOutside => "seed_outside",
        }
    }
}

/// A region's bounding box, image coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillBox {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width in px.
    pub width: u32,
    /// Height in px.
    pub height: u32,
}

/// One seed's census entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedOutcome {
    /// The seed point.
    pub seed: (u32, u32),
    /// The style name the seed carried, if any.
    pub style: Option<String>,
    /// The resolved RGBA the seed painted (or would have
    /// painted); `None` when no colour resolved.
    pub color: Option<[u8; 4]>,
    /// The outcome.
    pub status: SeedStatus,
    /// Region size in px (the leak's size, for an
    /// unclosed region; 0 when no region was surveyed).
    pub filled_px: u64,
    /// The region's bounding box, when surveyed.
    pub bbox: Option<FillBox>,
    /// Pinch points where the fill passed through the
    /// line, sorted by (y, x), capped at
    /// `POINT_LIST_CAP`.
    pub gap_points: Vec<(u32, u32)>,
    /// True when `gap_points` hit the cap.
    pub gap_points_truncated: bool,
    /// Region pixels on the image edge, sorted by
    /// (y, x), capped at `POINT_LIST_CAP`.
    pub escape_points: Vec<(u32, u32)>,
    /// The exact escape-point count, capped or not.
    pub escape_point_count: u64,
    /// True when `escape_points` hit the cap.
    pub escape_points_truncated: bool,
}

/// Integer luminance (Rec. 601 weights, floor division):
/// the barrier test's darkness measure.
fn luminance(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000
}

/// The barrier predicate over the line image.
fn is_barrier(line_rgba: &[u8], idx: usize, barrier_max_luminance: u8) -> bool {
    let alpha = line_rgba[idx + 3];
    if alpha < 128 {
        return false;
    }
    luminance(line_rgba[idx], line_rgba[idx + 1], line_rgba[idx + 2])
        <= u32::from(barrier_max_luminance)
}

/// Source-over compositing in integer math (the tool's
/// stated rule; used to lay the line art over the fills).
fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let sa = u32::from(src[3]);
    let da = u32::from(dst[3]);
    let out_a = sa + (da * (255 - sa) + 127) / 255;
    if out_a == 0 {
        return [0, 0, 0, 0];
    }
    let mut out = [0u8; 4];
    for ch in 0..3 {
        let sc = u32::from(src[ch]);
        let dc = u32::from(dst[ch]);
        out[ch] = ((sc * sa + (dc * da * (255 - sa) + 127) / 255 + out_a / 2) / out_a) as u8;
    }
    out[3] = out_a as u8;
    out
}

/// Survey one seed's region over the line image.
struct Survey {
    pixels: Vec<(u32, u32)>,
    bbox: FillBox,
    gap_points: Vec<(u32, u32)>,
    gap_points_truncated: bool,
    escape_points: Vec<(u32, u32)>,
    escape_point_count: u64,
    escape_points_truncated: bool,
}

fn survey(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    barrier_max_luminance: u8,
    seed: (u32, u32),
) -> Survey {
    let barrier_at = |x: u32, y: u32| {
        is_barrier(
            line_rgba,
            ((y * width + x) * 4) as usize,
            barrier_max_luminance,
        )
    };
    let mut visited: HashSet<(u32, u32)> = HashSet::new();
    let mut stack: Vec<(u32, u32)> = vec![seed];
    visited.insert(seed);
    let mut pixels: Vec<(u32, u32)> = Vec::new();
    let mut escape_points: Vec<(u32, u32)> = Vec::new();
    let (mut min_x, mut min_y) = seed;
    let (mut max_x, mut max_y) = seed;
    while let Some((x, y)) = stack.pop() {
        pixels.push((x, y));
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        if x == 0 || y == 0 || x + 1 == width || y + 1 == height {
            escape_points.push((x, y));
        }
        let neighbours = [
            (x.wrapping_sub(1), y, x > 0),
            (x + 1, y, x + 1 < width),
            (x, y.wrapping_sub(1), y > 0),
            (x, y + 1, y + 1 < height),
        ];
        for (nx, ny, in_image) in neighbours {
            if in_image && visited.insert((nx, ny)) && !barrier_at(nx, ny) {
                stack.push((nx, ny));
            }
        }
    }
    // Gap points: region pixels pinched between barrier
    // pixels on two opposing sides — where the fill
    // passed through the line. (Barrier pixels are never
    // region members, so the pinch test is purely the
    // opposing-barrier pair.)
    let mut gap_points: Vec<(u32, u32)> = Vec::new();
    for &(x, y) in &pixels {
        let horizontal = x > 0 && x + 1 < width && barrier_at(x - 1, y) && barrier_at(x + 1, y);
        let vertical = y > 0 && y + 1 < height && barrier_at(x, y - 1) && barrier_at(x, y + 1);
        if horizontal || vertical {
            gap_points.push((x, y));
        }
    }
    gap_points.sort_by_key(|&(x, y)| (y, x));
    let gap_points_truncated = gap_points.len() > POINT_LIST_CAP;
    gap_points.truncate(POINT_LIST_CAP);
    escape_points.sort_by_key(|&(x, y)| (y, x));
    let escape_point_count = escape_points.len() as u64;
    let escape_points_truncated = escape_points.len() > POINT_LIST_CAP;
    escape_points.truncate(POINT_LIST_CAP);
    Survey {
        pixels,
        bbox: FillBox {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        },
        gap_points,
        gap_points_truncated,
        escape_points,
        escape_point_count,
        escape_points_truncated,
    }
}

/// Run the fill: paint every enclosed seed's region
/// onto the base (or a transparent canvas), in seed
/// order, then lay the line art over the result.
/// Returns the output RGBA and one census entry per
/// seed, in seed order.
pub fn fill_image(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    base_rgba: Option<&[u8]>,
    seeds: &[FillSeed],
    palette: &BTreeMap<String, [u8; 4]>,
    barrier_max_luminance: u8,
) -> (Vec<u8>, Vec<SeedOutcome>) {
    let mut canvas: Vec<u8> = match base_rgba {
        Some(base) => base.to_vec(),
        None => vec![0u8; line_rgba.len()],
    };
    let mut outcomes: Vec<SeedOutcome> = Vec::with_capacity(seeds.len());
    for seed in seeds {
        let mut outcome = SeedOutcome {
            seed: (seed.x, seed.y),
            style: seed.style.clone(),
            color: None,
            status: SeedStatus::Filled,
            filled_px: 0,
            bbox: None,
            gap_points: Vec::new(),
            gap_points_truncated: false,
            escape_points: Vec::new(),
            escape_point_count: 0,
            escape_points_truncated: false,
        };
        // Resolve the paint first: a style that does not
        // resolve is a census fact, never a default.
        let resolved = match (&seed.style, &seed.color) {
            (Some(style), _) => palette.get(style).copied(),
            (None, Some(color)) => Some(*color),
            (None, None) => None,
        };
        if resolved.is_none() {
            outcome.status = SeedStatus::UnresolvedStyle;
            outcomes.push(outcome);
            continue;
        }
        outcome.color = resolved;
        if seed.x >= width || seed.y >= height {
            outcome.status = SeedStatus::SeedOutside;
            outcomes.push(outcome);
            continue;
        }
        let seed_idx = ((seed.y * width + seed.x) * 4) as usize;
        if is_barrier(line_rgba, seed_idx, barrier_max_luminance) {
            outcome.status = SeedStatus::SeedOnLine;
            outcomes.push(outcome);
            continue;
        }
        let found = survey(
            width,
            height,
            line_rgba,
            barrier_max_luminance,
            (seed.x, seed.y),
        );
        outcome.filled_px = found.pixels.len() as u64;
        outcome.bbox = Some(found.bbox);
        outcome.gap_points = found.gap_points;
        outcome.gap_points_truncated = found.gap_points_truncated;
        outcome.escape_points = found.escape_points;
        outcome.escape_point_count = found.escape_point_count;
        outcome.escape_points_truncated = found.escape_points_truncated;
        if outcome.escape_point_count > 0 {
            outcome.status = SeedStatus::Unclosed;
            outcomes.push(outcome);
            continue;
        }
        let color = resolved.expect("resolved above");
        for (x, y) in &found.pixels {
            let idx = ((y * width + x) * 4) as usize;
            canvas[idx..idx + 4].copy_from_slice(&color);
        }
        outcome.status = SeedStatus::Filled;
        outcomes.push(outcome);
    }
    // The line art rides over the fills.
    for i in (0..canvas.len()).step_by(4) {
        let src = [
            line_rgba[i],
            line_rgba[i + 1],
            line_rgba[i + 2],
            line_rgba[i + 3],
        ];
        if src[3] == 0 {
            continue;
        }
        let dst = [canvas[i], canvas[i + 1], canvas[i + 2], canvas[i + 3]];
        canvas[i..i + 4].copy_from_slice(&over(src, dst));
    }
    (canvas, outcomes)
}
