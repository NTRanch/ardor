//! 2D scene checks (OpenToonz adaptation inventory
//! §2.13, Item 13): deterministic validators over the
//! estate's 2D artefacts, returning censuses, not vibes.
//! Each check is pure over RGBA buffers (or, for the
//! vector check, over the level document text) so the
//! tool handlers in `tools` are only argument plumbing.
//!
//! The region machinery implements the §2.4 census
//! contract shared with the `paint_fill` tool: a pixel
//! of the line image is a **barrier** when it is opaque
//! enough (alpha >= 128) and dark enough (integer
//! luminance at or below the caller's barrier ceiling);
//! a region is the 4-connected set of non-barrier
//! pixels containing a point; a region is **unclosed**
//! when it reaches the image edge. Unclosed regions
//! are reported two ways, both exact: `escape_points`
//! (every region pixel on the image edge) and
//! `gap_points` (region pixels pinched between barrier
//! pixels on two opposing sides — where a fill would
//! pass through the line). The definitions, the point
//! ordering (sorted by (y, x)), and the list cap are
//! the fill contract's, unchanged: the check and the
//! fill can never disagree about what a gap is.
//!
//! Fail-closed throughout: a check that cannot run
//! (missing file, undecodable image, malformed level)
//! is a refusal at the handler, never a PASS.

use std::collections::{BTreeMap, HashSet};

/// List cap for census point sets: the counts are
/// always exact; the points are complete unless the
/// matching `*_truncated` flag says otherwise. (The
/// §2.4 fill census's cap, shared.)
pub const POINT_LIST_CAP: usize = 10_000;

/// A region's bounding box, image coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bbox {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width in px.
    pub width: u32,
    /// Height in px.
    pub height: u32,
}

/// One surveyed region of a line image: a maximal
/// 4-connected set of non-barrier pixels, with the
/// §2.4 census over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionSurvey {
    /// Region size in px.
    pub size_px: u64,
    /// The region's bounding box.
    pub bbox: Bbox,
    /// True when the region reaches the image edge —
    /// the §2.4 definition of unclosed.
    pub touches_edge: bool,
    /// Region pixels on the image edge, sorted by
    /// (y, x), capped at `POINT_LIST_CAP`.
    pub escape_points: Vec<(u32, u32)>,
    /// The exact escape-point count, capped or not.
    pub escape_point_count: u64,
    /// True when `escape_points` hit the cap.
    pub escape_points_truncated: bool,
    /// Pinch points where a fill would pass through
    /// the line, sorted by (y, x), capped at
    /// `POINT_LIST_CAP`.
    pub gap_points: Vec<(u32, u32)>,
    /// True when `gap_points` hit the cap.
    pub gap_points_truncated: bool,
    /// The region's pixels, in survey order. Retained
    /// so layered checks (unpainted) can interrogate
    /// membership without re-surveying.
    pub pixels: Vec<(u32, u32)>,
}

/// Integer luminance (Rec. 601 weights, floor
/// division): the barrier test's darkness measure.
/// (The §2.4 definition, verbatim.)
fn luminance(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000
}

/// The barrier predicate over the line image. (The
/// §2.4 definition, verbatim.)
fn is_barrier(line_rgba: &[u8], idx: usize, barrier_max_luminance: u8) -> bool {
    let alpha = line_rgba[idx + 3];
    if alpha < 128 {
        return false;
    }
    luminance(line_rgba[idx], line_rgba[idx + 1], line_rgba[idx + 2])
        <= u32::from(barrier_max_luminance)
}

/// Cap a sorted point list at `POINT_LIST_CAP`,
/// returning (list, exact count, truncated).
fn cap_points(mut points: Vec<(u32, u32)>) -> (Vec<(u32, u32)>, u64, bool) {
    points.sort_by_key(|&(x, y)| (y, x));
    let count = points.len() as u64;
    let truncated = points.len() > POINT_LIST_CAP;
    points.truncate(POINT_LIST_CAP);
    (points, count, truncated)
}

/// Finish one region's census from its surveyed
/// pixels: bounding box, escape points, gap points.
fn finish_region(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    barrier_max_luminance: u8,
    pixels: Vec<(u32, u32)>,
) -> RegionSurvey {
    let barrier_at = |x: u32, y: u32| {
        is_barrier(
            line_rgba,
            ((y * width + x) * 4) as usize,
            barrier_max_luminance,
        )
    };
    let (mut min_x, mut min_y) = (u32::MAX, u32::MAX);
    let (mut max_x, mut max_y) = (0u32, 0u32);
    let mut escape_raw: Vec<(u32, u32)> = Vec::new();
    for &(x, y) in &pixels {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        if x == 0 || y == 0 || x + 1 == width || y + 1 == height {
            escape_raw.push((x, y));
        }
    }
    // Gap points: region pixels pinched between
    // barrier pixels on two opposing sides — where
    // the fill passed through the line. (The §2.4
    // rule, verbatim.)
    let mut gap_raw: Vec<(u32, u32)> = Vec::new();
    for &(x, y) in &pixels {
        let horizontal = x > 0 && x + 1 < width && barrier_at(x - 1, y) && barrier_at(x + 1, y);
        let vertical = y > 0 && y + 1 < height && barrier_at(x, y - 1) && barrier_at(x, y + 1);
        if horizontal || vertical {
            gap_raw.push((x, y));
        }
    }
    let (escape_points, escape_point_count, escape_points_truncated) = cap_points(escape_raw);
    let (gap_points, _, gap_points_truncated) = cap_points(gap_raw);
    RegionSurvey {
        size_px: pixels.len() as u64,
        bbox: Bbox {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        },
        touches_edge: escape_point_count > 0,
        escape_points,
        escape_point_count,
        escape_points_truncated,
        gap_points,
        gap_points_truncated,
        pixels,
    }
}

/// Flood one region from a seed known to be inside
/// the image and not on a barrier pixel.
fn flood_region(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    barrier_max_luminance: u8,
    seed: (u32, u32),
    visited: &mut HashSet<(u32, u32)>,
) -> Vec<(u32, u32)> {
    let barrier_at = |x: u32, y: u32| {
        is_barrier(
            line_rgba,
            ((y * width + x) * 4) as usize,
            barrier_max_luminance,
        )
    };
    let mut stack: Vec<(u32, u32)> = vec![seed];
    visited.insert(seed);
    let mut pixels: Vec<(u32, u32)> = Vec::new();
    while let Some((x, y)) = stack.pop() {
        pixels.push((x, y));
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
    pixels
}

/// Survey every region of the line image, in scan
/// order of each region's first pixel (topmost, then
/// leftmost), so the census order is deterministic.
pub fn survey_regions(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    barrier_max_luminance: u8,
) -> Vec<RegionSurvey> {
    let mut visited: HashSet<(u32, u32)> = HashSet::new();
    let mut regions: Vec<RegionSurvey> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if visited.contains(&(x, y)) || is_barrier(line_rgba, idx, barrier_max_luminance) {
                continue;
            }
            let pixels = flood_region(
                width,
                height,
                line_rgba,
                barrier_max_luminance,
                (x, y),
                &mut visited,
            );
            regions.push(finish_region(
                width,
                height,
                line_rgba,
                barrier_max_luminance,
                pixels,
            ));
        }
    }
    regions
}

/// What one seed point's gap check found. The status
/// spellings are the §2.4 census's, with `enclosed`
/// for the closed case (the fill's `filled` would
/// claim a painting this check never does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedCheck {
    /// The seed point.
    pub seed: (u32, u32),
    /// `enclosed`, `unclosed`, `seed_on_line`, or
    /// `seed_outside`.
    pub status: &'static str,
    /// The seed's region census, when a region was
    /// surveyed.
    pub region: Option<RegionSurvey>,
}

/// Survey one seed's region for the gap check: the
/// §2.4 survey, without painting anything.
pub fn check_seed(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    barrier_max_luminance: u8,
    seed: (u32, u32),
) -> SeedCheck {
    if seed.0 >= width || seed.1 >= height {
        return SeedCheck {
            seed,
            status: "seed_outside",
            region: None,
        };
    }
    let seed_idx = ((seed.1 * width + seed.0) * 4) as usize;
    if is_barrier(line_rgba, seed_idx, barrier_max_luminance) {
        return SeedCheck {
            seed,
            status: "seed_on_line",
            region: None,
        };
    }
    let mut visited: HashSet<(u32, u32)> = HashSet::new();
    let pixels = flood_region(
        width,
        height,
        line_rgba,
        barrier_max_luminance,
        seed,
        &mut visited,
    );
    let region = finish_region(width, height, line_rgba, barrier_max_luminance, pixels);
    let status = if region.touches_edge {
        "unclosed"
    } else {
        "enclosed"
    };
    SeedCheck {
        seed,
        status,
        region: Some(region),
    }
}

/// One enclosed region with paint missing inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaintedRegion {
    /// Index into the line image's region census
    /// (the `survey_regions` order).
    pub region: usize,
    /// The region's size in px.
    pub size_px: u64,
    /// The region's bounding box.
    pub bbox: Bbox,
    /// Pixels inside the region whose paint alpha is
    /// below the caller's floor.
    pub unpainted_px: u64,
    /// The unpainted pixels, sorted by (y, x), capped
    /// at `POINT_LIST_CAP`.
    pub points: Vec<(u32, u32)>,
    /// True when `points` hit the cap.
    pub points_truncated: bool,
}

/// The unpainted-area census of one paint layer:
/// how many enclosed regions were obligated, and
/// which of them hold unpainted pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpaintedCensus {
    /// Enclosed regions surveyed (the obligations).
    pub enclosed_regions: usize,
    /// The obligated regions with paint missing,
    /// in region-census order.
    pub regions: Vec<UnpaintedRegion>,
}

/// Census the unpainted area of a paint layer
/// against a line layer: for every **enclosed**
/// region of the line image (one that does not reach
/// the edge — the exterior is not a painting
/// obligation), the pixels whose paint alpha is
/// below `min_alpha`. Barrier pixels belong to no
/// region and are never censused: paint under the
/// line is the line's business. The two images must
/// share dimensions; the handler refuses otherwise.
pub fn census_unpainted(
    width: u32,
    height: u32,
    line_rgba: &[u8],
    paint_rgba: &[u8],
    barrier_max_luminance: u8,
    min_alpha: u8,
) -> UnpaintedCensus {
    let regions = survey_regions(width, height, line_rgba, barrier_max_luminance);
    let mut enclosed_regions = 0usize;
    let mut out: Vec<UnpaintedRegion> = Vec::new();
    for (index, region) in regions.iter().enumerate() {
        if region.touches_edge {
            continue;
        }
        enclosed_regions += 1;
        let mut missing: Vec<(u32, u32)> = Vec::new();
        for &(x, y) in &region.pixels {
            let idx = ((y * width + x) * 4) as usize;
            if paint_rgba[idx + 3] < min_alpha {
                missing.push((x, y));
            }
        }
        if missing.is_empty() {
            continue;
        }
        let unpainted_px = missing.len() as u64;
        let (points, _, points_truncated) = cap_points(missing);
        out.push(UnpaintedRegion {
            region: index,
            size_px: region.size_px,
            bbox: region.bbox,
            unpainted_px,
            points,
            points_truncated,
        });
    }
    UnpaintedCensus {
        enclosed_regions,
        regions: out,
    }
}

/// The stray-alpha census of one image (the §2.13
/// transparency check): pixels that are neither
/// cleanly transparent nor cleanly opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphaCensus {
    /// Pixels with 0 < alpha < 255: neither fully
    /// transparent nor fully opaque.
    pub partial_alpha_count: u64,
    /// The partial-alpha pixels, sorted by (y, x),
    /// capped at `POINT_LIST_CAP`.
    pub partial_alpha_points: Vec<(u32, u32)>,
    /// True when `partial_alpha_points` hit the cap.
    pub partial_alpha_truncated: bool,
    /// Pixels with alpha == 0 but non-zero colour:
    /// RGB garbage hiding under transparency, which
    /// bleeds the moment anything composites without
    /// premultiplying.
    pub dirty_transparent_count: u64,
    /// The dirty-transparent pixels, sorted by
    /// (y, x), capped at `POINT_LIST_CAP`.
    pub dirty_transparent_points: Vec<(u32, u32)>,
    /// True when `dirty_transparent_points` hit the
    /// cap.
    pub dirty_transparent_truncated: bool,
}

/// Census one image's stray alpha. Scan order is
/// (y, x), so the point lists are canonical without
/// a sort.
pub fn census_alpha(width: u32, height: u32, rgba: &[u8]) -> AlphaCensus {
    let mut partial: Vec<(u32, u32)> = Vec::new();
    let mut dirty: Vec<(u32, u32)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let (r, g, b, a) = (rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]);
            if a == 0 {
                if r != 0 || g != 0 || b != 0 {
                    dirty.push((x, y));
                }
            } else if a < 255 {
                partial.push((x, y));
            }
        }
    }
    let partial_count = partial.len() as u64;
    let partial_truncated = partial.len() > POINT_LIST_CAP;
    partial.truncate(POINT_LIST_CAP);
    let dirty_count = dirty.len() as u64;
    let dirty_truncated = dirty.len() > POINT_LIST_CAP;
    dirty.truncate(POINT_LIST_CAP);
    AlphaCensus {
        partial_alpha_count: partial_count,
        partial_alpha_points: partial,
        partial_alpha_truncated: partial_truncated,
        dirty_transparent_count: dirty_count,
        dirty_transparent_points: dirty,
        dirty_transparent_truncated: dirty_truncated,
    }
}

/// The format stamp the vector style check governs.
pub const VECTOR_LEVEL_FORMAT: &str = "lumen-vector-level/1";

/// Byte bound for a level document (the format's own
/// LVL-204 bound).
pub const VECTOR_LEVEL_BYTES_MAX: usize = 4 * 1024 * 1024;

/// The style-reference census of one
/// `lumen-vector-level/1` document: every stroke's
/// style binding checked against the palette the
/// document defines. Unlike the format's own LVL-201
/// refusal — which names the **first** unresolved id
/// and stops — this census lists **all** of them:
/// that is the difference between a loader and a
/// check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleCensus {
    /// The level's name (empty when the document
    /// omits it).
    pub name: String,
    /// Style ids the palette defines, in document
    /// order (duplicates included — see below).
    pub defined_ids: Vec<String>,
    /// Ids defined more than once, with their
    /// definition counts, sorted by id. (The
    /// format's LVL-202 defect, censused.)
    pub duplicate_ids: Vec<(String, u64)>,
    /// Stroke count.
    pub stroke_count: usize,
    /// References per defined-or-not style id,
    /// sorted by id.
    pub reference_counts: Vec<(String, u64)>,
    /// Every unresolved reference: (stroke index,
    /// style id), in document order.
    pub unresolved: Vec<(usize, String)>,
}

/// Census a vector level's style references. The
/// parse is deliberately narrower than the format's
/// field-strict loader: the check governs style
/// bindings, so it reads the palette and the
/// strokes' `style` fields and refuses — by name —
/// only what makes those unreadable (not JSON, not
/// the governed format, palette or strokes missing
/// or misshapen, an entry without its id/style).
/// Geometry and colour validity stay the loader's
/// LVL-* business.
pub fn census_vector_styles(text: &str) -> Result<StyleCensus, String> {
    if text.len() > VECTOR_LEVEL_BYTES_MAX {
        return Err(format!(
            "level document exceeds the format's byte bound ({VECTOR_LEVEL_BYTES_MAX})"
        ));
    }
    let document: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("level is not valid JSON: {e}"))?;
    let Some(object) = document.as_object() else {
        return Err("level document is not a JSON object".to_string());
    };
    match object.get("format").and_then(serde_json::Value::as_str) {
        Some(VECTOR_LEVEL_FORMAT) => {}
        Some(other) => {
            return Err(format!(
                "format stamp is {other:?}, not {VECTOR_LEVEL_FORMAT:?}"
            ));
        }
        None => return Err("level document carries no format stamp".to_string()),
    }
    let name = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let Some(palette) = object.get("palette").and_then(serde_json::Value::as_array) else {
        return Err("level palette is missing or not an array".to_string());
    };
    let mut defined_ids: Vec<String> = Vec::with_capacity(palette.len());
    let mut definitions: BTreeMap<String, u64> = BTreeMap::new();
    for (index, entry) in palette.iter().enumerate() {
        let Some(id) = entry.get("id").and_then(serde_json::Value::as_str) else {
            return Err(format!("palette entry {index} carries no string id"));
        };
        defined_ids.push(id.to_string());
        *definitions.entry(id.to_string()).or_insert(0) += 1;
    }
    let duplicate_ids: Vec<(String, u64)> = definitions
        .iter()
        .filter(|&(_, &count)| count > 1)
        .map(|(id, &count)| (id.clone(), count))
        .collect();
    let Some(strokes) = object.get("strokes").and_then(serde_json::Value::as_array) else {
        return Err("level strokes are missing or not an array".to_string());
    };
    let defined: std::collections::HashSet<&str> = defined_ids.iter().map(String::as_str).collect();
    let mut references: BTreeMap<String, u64> = BTreeMap::new();
    let mut unresolved: Vec<(usize, String)> = Vec::new();
    for (index, stroke) in strokes.iter().enumerate() {
        let Some(style) = stroke.get("style").and_then(serde_json::Value::as_str) else {
            return Err(format!("stroke {index} carries no string style"));
        };
        *references.entry(style.to_string()).or_insert(0) += 1;
        if !defined.contains(style) {
            unresolved.push((index, style.to_string()));
        }
    }
    Ok(StyleCensus {
        name,
        defined_ids,
        duplicate_ids,
        stroke_count: strokes.len(),
        reference_counts: references.into_iter().collect(),
        unresolved,
    })
}

/// Load a PNG from the server host into RGBA (the
/// checks' input surface: a paint document's layer
/// renders are PNGs, the same surface `paint_fill`
/// consumes). Errors are plain strings; handlers map
/// them to the `check_refused` domain failure.
pub fn load_png_rgba(path: &str) -> Result<crate::pngcodec::PngRgba, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    crate::pngcodec::decode_png_rgba(&bytes).map_err(|e| format!("cannot decode {path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24x24 line art: a 1-px black wall ring at
    /// inset 2 (interior 18x18 = 324 px), optionally
    /// with a gap at (21, 12). (The §2.4 fixture,
    /// shared with the fill tests.)
    fn ring(gap: bool) -> (u32, u32, Vec<u8>) {
        let (w, h) = (24u32, 24u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let ink = |rgba: &mut Vec<u8>, x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            rgba[i + 3] = 255;
        };
        for x in 2..=21u32 {
            ink(&mut rgba, x, 2);
            ink(&mut rgba, x, 21);
        }
        for y in 3..=20u32 {
            ink(&mut rgba, 2, y);
            if !(gap && y == 12) {
                ink(&mut rgba, 21, y);
            }
        }
        (w, h, rgba)
    }

    #[test]
    fn closed_ring_surveys_two_regions_and_an_enclosed_seed() {
        let (w, h, rgba) = ring(false);
        let regions = survey_regions(w, h, &rgba, 128);
        assert_eq!(regions.len(), 2, "exterior + interior");
        let interior = regions.iter().find(|r| !r.touches_edge).expect("interior");
        assert_eq!(interior.size_px, 324);
        assert_eq!(
            interior.bbox,
            Bbox {
                x: 3,
                y: 3,
                width: 18,
                height: 18
            }
        );
        assert!(interior.gap_points.is_empty());
        let seed = check_seed(w, h, &rgba, 128, (12, 12));
        assert_eq!(seed.status, "enclosed");
        assert_eq!(seed.region.expect("region").size_px, 324);
    }

    #[test]
    fn planted_gap_merges_the_regions_and_names_the_pinch() {
        let (w, h, rgba) = ring(true);
        let regions = survey_regions(w, h, &rgba, 128);
        assert_eq!(regions.len(), 1, "the leak merges interior and exterior");
        assert!(regions[0].touches_edge);
        assert!(
            regions[0].gap_points.contains(&(21, 12)),
            "the census names the planted gap: {:?}",
            regions[0].gap_points
        );
        let seed = check_seed(w, h, &rgba, 128, (12, 12));
        assert_eq!(seed.status, "unclosed");
        assert!(seed.region.expect("region").escape_point_count > 0);
    }

    #[test]
    fn seed_facts_are_spelled_not_silenced() {
        let (w, h, rgba) = ring(false);
        assert_eq!(check_seed(w, h, &rgba, 128, (2, 2)).status, "seed_on_line");
        assert_eq!(
            check_seed(w, h, &rgba, 128, (99, 99)).status,
            "seed_outside"
        );
    }

    #[test]
    fn unpainted_census_finds_the_missed_patch_exactly() {
        let (w, h, line) = ring(false);
        // Paint covers the interior except a 2x2 patch
        // at (10..12, 10..12).
        let mut paint = vec![0u8; line.len()];
        for y in 3..21u32 {
            for x in 3..21u32 {
                if (10..12).contains(&x) && (10..12).contains(&y) {
                    continue;
                }
                let i = ((y * w + x) * 4) as usize;
                paint[i + 3] = 255;
            }
        }
        let found = census_unpainted(w, h, &line, &paint, 128, 1);
        assert_eq!(found.enclosed_regions, 1);
        assert_eq!(found.regions.len(), 1);
        assert_eq!(found.regions[0].unpainted_px, 4);
        assert_eq!(
            found.regions[0].points,
            vec![(10, 10), (11, 10), (10, 11), (11, 11)]
        );
        // Fully painted: no findings.
        let mut full = paint.clone();
        for y in 10..12u32 {
            for x in 10..12u32 {
                let i = ((y * w + x) * 4) as usize;
                full[i + 3] = 255;
            }
        }
        assert!(
            census_unpainted(w, h, &line, &full, 128, 1)
                .regions
                .is_empty()
        );
    }

    #[test]
    fn alpha_census_counts_both_stray_kinds() {
        let (w, h) = (4u32, 2u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // (1, 0): partial alpha. (2, 0): dirty
        // transparent. (3, 0): opaque. Rest: clean
        // transparent.
        let set = |rgba: &mut Vec<u8>, x: u32, px: [u8; 4]| {
            let i = (x * 4) as usize; // row y = 0
            rgba[i..i + 4].copy_from_slice(&px);
        };
        set(&mut rgba, 1, [10, 20, 30, 128]);
        set(&mut rgba, 2, [9, 0, 0, 0]);
        set(&mut rgba, 3, [1, 2, 3, 255]);
        let census = census_alpha(w, h, &rgba);
        assert_eq!(census.partial_alpha_count, 1);
        assert_eq!(census.partial_alpha_points, vec![(1, 0)]);
        assert_eq!(census.dirty_transparent_count, 1);
        assert_eq!(census.dirty_transparent_points, vec![(2, 0)]);
    }

    #[test]
    fn style_census_lists_every_unresolved_reference() {
        let text = r#"{
            "format": "lumen-vector-level/1",
            "name": "t",
            "canvas": {"width": 10, "height": 10},
            "palette": [
                {"id": "ink", "color": [0, 0, 0, 1]},
                {"id": "ink", "color": [1, 1, 1, 1]},
                {"id": "skin", "color": [1, 0.8, 0.6, 1]}
            ],
            "strokes": [
                {"style": "ink"},
                {"style": "hair"},
                {"style": "skin"},
                {"style": "hair"}
            ]
        }"#;
        let census = census_vector_styles(text).expect("census");
        assert_eq!(census.defined_ids.len(), 3);
        assert_eq!(census.duplicate_ids, vec![("ink".to_string(), 2)]);
        assert_eq!(census.stroke_count, 4);
        assert_eq!(
            census.unresolved,
            vec![(1, "hair".to_string()), (3, "hair".to_string())],
            "all unresolved references, not first-only"
        );
        assert_eq!(
            census.reference_counts,
            vec![
                ("hair".to_string(), 2),
                ("ink".to_string(), 1),
                ("skin".to_string(), 1)
            ]
        );
    }

    #[test]
    fn style_census_refuses_what_it_cannot_read() {
        assert!(census_vector_styles("not json").is_err());
        assert!(census_vector_styles(r#"{"format": "other/1"}"#).is_err());
        assert!(census_vector_styles(r#"{"format": "lumen-vector-level/1"}"#).is_err());
        assert!(
            census_vector_styles(
                r#"{"format": "lumen-vector-level/1", "palette": [], "strokes": [{"x": 1}]}"#
            )
            .is_err()
        );
    }
}

// ---------- edit locality (sprite-forge M35 adaptation, 2026-12-30) ----------
//
// Verifies a plate variant differs from its base only inside an
// allowed region: the mask image marks allowed pixels (alpha >=
// 128). Any changed pixel outside the mask is named and counted —
// the deterministic proof that a canvas edit stayed where it was
// allowed to go. Pure over RGBA buffers, like every check here.

/// The edit-locality census over one base/variant/mask triple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditLocality {
    /// Pixels that changed inside the allowed region.
    pub changed_inside: u64,
    /// Pixels that changed outside it — the defect count.
    pub changed_outside: u64,
    /// The out-of-region changed points, sorted by (y, x), capped
    /// at `POINT_LIST_CAP` (the count above is always exact).
    pub outside_points: Vec<(u32, u32)>,
    /// True when `outside_points` hit the cap.
    pub outside_truncated: bool,
    /// True iff nothing changed outside the allowed region.
    pub pass: bool,
}

/// Compare `variant` against `base` under the allowed-region
/// `mask`. All three buffers are RGBA over the same dimensions; a
/// size disagreement is a refusal, never a partial check.
pub fn edit_locality(
    width: u32,
    height: u32,
    base: &[u8],
    variant: &[u8],
    mask: &[u8],
) -> Result<EditLocality, String> {
    let expected = width as usize * height as usize * 4;
    for (name, buf) in [("base", base), ("variant", variant), ("mask", mask)] {
        if buf.len() != expected {
            return Err(format!(
                "{name} buffer has {} bytes, expected {expected} for {width}x{height} RGBA",
                buf.len()
            ));
        }
    }
    let (mut inside, mut outside) = (0u64, 0u64);
    let mut points: Vec<(u32, u32)> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize * 4;
            if base[idx..idx + 4] != variant[idx..idx + 4] {
                if mask[idx + 3] >= 128 {
                    inside += 1;
                } else {
                    outside += 1;
                    if points.len() < POINT_LIST_CAP {
                        points.push((x, y));
                    }
                }
            }
        }
    }
    Ok(EditLocality {
        changed_inside: inside,
        changed_outside: outside,
        outside_truncated: outside as usize > points.len(),
        outside_points: points,
        pass: outside == 0,
    })
}

#[cfg(test)]
mod edit_locality_tests {
    use super::*;

    fn buffers() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        // 4x4: base all black-opaque; mask allows the left half.
        let px = [0u8, 0, 0, 255];
        let base: Vec<u8> = px.repeat(16);
        let variant = base.clone();
        let mut mask = Vec::new();
        for _y in 0..4 {
            for x in 0..4 {
                mask.extend_from_slice(&[0, 0, 0, if x < 2 { 255 } else { 0 }]);
            }
        }
        (base, variant, mask)
    }

    #[test]
    fn in_region_edit_passes() {
        let (base, mut variant, mask) = buffers();
        variant[0] = 200; // (0,0) red channel — inside the mask
        let report = edit_locality(4, 4, &base, &variant, &mask).expect("check runs");
        assert!(report.pass);
        assert_eq!(report.changed_inside, 1);
        assert_eq!(report.changed_outside, 0);
    }

    #[test]
    fn one_pixel_outside_is_caught() {
        let (base, mut variant, mask) = buffers();
        // Pixel (3, 2): byte offset (2*4 + 3) * 4.
        variant[(2 * 4 + 3) * 4] = 200;
        let report = edit_locality(4, 4, &base, &variant, &mask).expect("check runs");
        assert!(!report.pass);
        assert_eq!(report.changed_outside, 1);
        assert_eq!(report.outside_points, vec![(3, 2)]);
    }

    #[test]
    fn size_mismatch_refuses() {
        let (base, variant, mask) = buffers();
        assert!(edit_locality(4, 5, &base, &variant, &mask).is_err());
    }
}
