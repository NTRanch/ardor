//! The deterministic pixel measurement of a role-named layer
//! set (ITEM7-SPEC §2): alpha bounding boxes, alpha-weighted
//! centroids, coverage counts, the head half-width at the eye
//! row, iris/eye fit, cropped-edge flags, mouth dark-run
//! measures, and the fitted-then-clamped turn shifts. Pixels
//! only, no ML, no timestamps: the same layer set always
//! measures the same numbers.

use serde::Serialize;

use crate::png::RgbaImage;

/// Coverage convention: a pixel counts when its alpha is at
/// least half (the spec's alpha >= 0.5 rule, matching the
/// format's occlusion edge).
pub const ALPHA_COVER: u8 = 128;

/// One role-named, full-canvas transparent PNG layer, decoded.
#[derive(Debug, Clone)]
pub struct Layer {
    pub role: String,
    pub image: RgbaImage,
}

/// An alpha bounding box in image space (top-left origin, +y
/// down), tight around the covering pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bbox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Bbox {
    /// Centre in image space (may be a half-pixel).
    pub fn centre(&self) -> (f64, f64) {
        (
            self.x as f64 + self.width as f64 / 2.0,
            self.y as f64 + self.height as f64 / 2.0,
        )
    }
    pub fn right(&self) -> u32 {
        self.x + self.width - 1
    }
    pub fn bottom(&self) -> u32 {
        self.y + self.height - 1
    }
}

/// One layer's measurement.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayerMeasure {
    pub role: String,
    /// None when the layer has no covering pixel (zero-alpha).
    pub bbox: Option<Bbox>,
    /// Alpha-weighted centroid in image space.
    pub centroid: Option<(f64, f64)>,
    /// Count of covering pixels (alpha >= 0.5).
    pub coverage: u64,
    /// True when covering art touches any canvas edge (cropped).
    pub touches_edge: bool,
}

/// The head measures derived from the face + eye layers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeadMeasure {
    pub face_bbox: Bbox,
    /// Face centre x in image space.
    pub centre_x: f64,
    /// Head half-width measured at the eye row: half the face
    /// layer's alpha extent across the eye-row band.
    pub half_width_at_eye_row: f64,
    /// The eye-row band used, as image rows [top, bottom].
    pub eye_row_band: (u32, u32),
}

/// One feature's turn fit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnFit {
    pub role: String,
    /// (centroid x - face centre x) / head half-width.
    pub measured_fraction: f64,
    /// The fitted full-turn shift, as a fraction of head
    /// half-width, after clamping to the room the art leaves.
    pub fitted_fraction: f64,
    /// True when the clamp bound the fit.
    pub clamped: bool,
}

/// The mouth's dark-interior measures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MouthMeasure {
    pub bbox: Bbox,
    /// Bounding box of the dark interior pixels inside the
    /// mouth box, when any.
    pub dark_bbox: Option<Bbox>,
    /// Dark interior pixel count.
    pub dark_pixels: u64,
    /// Longest vertical dark run (the mouth's open height).
    pub dark_run_height: u32,
    /// Longest horizontal dark run (the mouth's open width).
    pub dark_run_width: u32,
}

/// The whole measurement report: the `measure_layers` shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeasureReport {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LayerMeasure>,
    pub head: Option<HeadMeasure>,
    /// Iris fit findings, one line per finding (an iris the
    /// wrong size for its eye). Findings, not refusals.
    pub iris_findings: Vec<String>,
    pub mouth: Option<MouthMeasure>,
    pub turn_fits: Vec<TurnFit>,
}

/// A dark interior pixel: covered, and dark (luminance below a
/// third). The mouth interior is drawn dark against the lip/skin
/// paint around it; the rigger reads its runs, per the upstream
/// rigger's pixel-measurement approach.
fn is_dark(img: &RgbaImage, x: u32, y: u32) -> bool {
    let [r, g, b, a] = img.pixel(x, y);
    a >= ALPHA_COVER && (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) < 85 * 1000
}

/// Measure one layer's pixels.
pub fn measure_layer(layer: &Layer) -> LayerMeasure {
    let img = &layer.image;
    let (mut minx, mut miny) = (img.width, img.height);
    let (mut maxx, mut maxy) = (0u32, 0u32);
    let mut coverage: u64 = 0;
    let (mut sx, mut sy, mut sw) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..img.height {
        for x in 0..img.width {
            let a = img.alpha(x, y);
            if a >= ALPHA_COVER {
                coverage += 1;
                minx = minx.min(x);
                maxx = maxx.max(x);
                miny = miny.min(y);
                maxy = maxy.max(y);
                let w = a as f64 / 255.0;
                sx += x as f64 * w;
                sy += y as f64 * w;
                sw += w;
            }
        }
    }
    if coverage == 0 {
        return LayerMeasure {
            role: layer.role.clone(),
            bbox: None,
            centroid: None,
            coverage: 0,
            touches_edge: false,
        };
    }
    LayerMeasure {
        role: layer.role.clone(),
        bbox: Some(Bbox {
            x: minx,
            y: miny,
            width: maxx - minx + 1,
            height: maxy - miny + 1,
        }),
        centroid: Some((sx / sw, sy / sw)),
        coverage,
        touches_edge: minx == 0 || miny == 0 || maxx == img.width - 1 || maxy == img.height - 1,
    }
}

/// Measure a whole layer set. Size consistency is the caller's
/// check (the rigger refuses mismatches by name); every layer
/// here must share the first layer's size.
pub fn measure_layers(layers: &[Layer]) -> MeasureReport {
    let (width, height) = layers
        .first()
        .map(|l| (l.image.width, l.image.height))
        .unwrap_or((0, 0));
    let measures: Vec<LayerMeasure> = layers.iter().map(measure_layer).collect();
    let get = |role: &str| measures.iter().find(|m| m.role == role);
    let img_of = |role: &str| layers.iter().find(|l| l.role == role).map(|l| &l.image);

    // Head: face box; half-width at the eye row band (the rows
    // spanning both eye boxes' centres, widened by an eighth of
    // the mean eye height either side, clamped to the canvas).
    let head = match (get("face"), get("eye_L"), get("eye_R")) {
        (Some(face), Some(el), Some(er)) => {
            let (Some(fb), Some(lb), Some(rb)) = (face.bbox, el.bbox, er.bbox) else {
                return MeasureReport {
                    width,
                    height,
                    layers: measures,
                    head: None,
                    iris_findings: Vec::new(),
                    mouth: None,
                    turn_fits: Vec::new(),
                };
            };
            let (_, lcy) = lb.centre();
            let (_, rcy) = rb.centre();
            let widen = ((lb.height + rb.height) as f64 / 8.0).round() as u32;
            let top = (lcy.min(rcy) as u32).saturating_sub(widen);
            let bottom = ((lcy.max(rcy) as u32) + widen).min(height - 1);
            let face_img = img_of("face").expect("face measured");
            let mut extent: Option<(u32, u32)> = None;
            for y in top..=bottom {
                for x in 0..width {
                    if face_img.alpha(x, y) >= ALPHA_COVER {
                        extent = Some(match extent {
                            None => (x, x),
                            Some((lo, hi)) => (lo.min(x), hi.max(x)),
                        });
                    }
                }
            }
            let half = extent.map(|(lo, hi)| (hi - lo + 1) as f64 / 2.0).unwrap_or(fb.width as f64 / 2.0);
            Some(HeadMeasure {
                face_bbox: fb,
                centre_x: fb.centre().0,
                half_width_at_eye_row: half,
                eye_row_band: (top, bottom),
            })
        }
        _ => None,
    };

    // Iris fit: an iris must sit inside its eye box and be
    // smaller than it in both axes.
    let mut iris_findings = Vec::new();
    for side in ["L", "R"] {
        if let (Some(iris), Some(eye)) = (get(&format!("iris_{side}")), get(&format!("eye_{side}")))
            && let (Some(ib), Some(eb)) = (iris.bbox, eye.bbox) {
                if ib.width >= eb.width || ib.height >= eb.height {
                    iris_findings.push(format!(
                        "iris_{side} is the wrong size for eye_{side}: iris {}x{} vs eye {}x{} (an iris must be smaller than its eye in both axes)",
                        ib.width, ib.height, eb.width, eb.height
                    ));
                }
                if ib.x < eb.x || ib.y < eb.y || ib.right() > eb.right() || ib.bottom() > eb.bottom() {
                    iris_findings.push(format!(
                        "iris_{side} spills outside eye_{side}'s box (iris at {},{}..{},{}; eye at {},{}..{},{})",
                        ib.x, ib.y, ib.right(), ib.bottom(), eb.x, eb.y, eb.right(), eb.bottom()
                    ));
                }
            }
    }

    // Mouth: the box, and the dark interior's runs inside it.
    let mouth = match (get("mouth"), img_of("mouth")) {
        (Some(m), Some(img)) => m.bbox.map(|bbox| {
            let (mut dmin, mut dmax) = (None::<(u32, u32)>, None::<(u32, u32)>);
            let mut dark_pixels: u64 = 0;
            let mut dark_run_height = 0u32;
            let mut dark_run_width = 0u32;
            for y in bbox.y..=bbox.bottom() {
                let mut run = 0u32;
                for x in bbox.x..=bbox.right() {
                    if is_dark(img, x, y) {
                        dark_pixels += 1;
                        run += 1;
                        dark_run_width = dark_run_width.max(run);
                        dmin = Some(match dmin {
                            None => (x, y),
                            Some((a, b)) => (a.min(x), b.min(y)),
                        });
                        dmax = Some(match dmax {
                            None => (x, y),
                            Some((a, b)) => (a.max(x), b.max(y)),
                        });
                    } else {
                        run = 0;
                    }
                }
            }
            for x in bbox.x..=bbox.right() {
                let mut run = 0u32;
                for y in bbox.y..=bbox.bottom() {
                    if is_dark(img, x, y) {
                        run += 1;
                        dark_run_height = dark_run_height.max(run);
                    } else {
                        run = 0;
                    }
                }
            }
            MouthMeasure {
                bbox,
                dark_bbox: match (dmin, dmax) {
                    (Some((x0, y0)), Some((x1, y1))) => Some(Bbox {
                        x: x0,
                        y: y0,
                        width: x1 - x0 + 1,
                        height: y1 - y0 + 1,
                    }),
                    _ => None,
                },
                dark_pixels,
                dark_run_height,
                dark_run_width,
            }
        }),
        _ => None,
    };

    // Turn fit: feature centroids vs face centre, fitted to a
    // full-turn shift, clamped to the room the art leaves (the
    // distance from the feature's box to the face plate's edge
    // in its shift direction).
    let mut turn_fits = Vec::new();
    if let Some(head) = &head {
        let fb = head.face_bbox;
        for role in ["eye_L", "eye_R", "nose", "mouth", "iris_L", "iris_R"] {
            if let Some(m) = get(role)
                && let (Some((cx, _)), Some(bb)) = (m.centroid, m.bbox) {
                    let measured = (cx - head.centre_x) / head.half_width_at_eye_row;
                    // Fitted: at a full turn the feature travels
                    // half its resting offset again (the upstream
                    // fit's shape).
                    let fitted_raw = measured * 0.5;
                    let room = if measured >= 0.0 {
                        (fb.right() as f64 - bb.right() as f64) / head.half_width_at_eye_row
                    } else {
                        (bb.x as f64 - fb.x as f64) / head.half_width_at_eye_row
                    };
                    let fitted = fitted_raw.clamp(-room.max(0.0), room.max(0.0));
                    turn_fits.push(TurnFit {
                        role: role.to_string(),
                        measured_fraction: measured,
                        fitted_fraction: fitted,
                        clamped: (fitted - fitted_raw).abs() > 1e-12,
                    });
                }
        }
    }

    MeasureReport {
        width,
        height,
        layers: measures,
        head,
        iris_findings,
        mouth,
        turn_fits,
    }
}
