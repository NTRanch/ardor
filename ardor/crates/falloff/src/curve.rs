//! Piecewise curve through control points, evaluated with monotone
//! cubic Hermite interpolation (Fritsch–Carlson). This is the estate
//! counterpart of the studied Float Curve node: a monotone shaping
//! curve whose evaluation cannot overshoot the control-point values,
//! so a curve with y in [0, 1] shapes coverage into [0, 1] by
//! construction. Evaluation clamps the input to the curve's domain,
//! as Blender's curve mapping does.

/// A validated shaping curve: at least two points, x strictly
/// increasing, every coordinate finite, every y in [0, 1].
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    points: Vec<(f32, f32)>,
    /// Fritsch–Carlson tangents, one per control point.
    tangents: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurveError {
    TooFewPoints,
    NonFinitePoint,
    NonIncreasingX,
    YOutOfRange,
}

impl Curve {
    pub fn new(points: Vec<(f32, f32)>) -> Result<Self, CurveError> {
        if points.len() < 2 {
            return Err(CurveError::TooFewPoints);
        }
        for &(x, y) in &points {
            if !x.is_finite() || !y.is_finite() {
                return Err(CurveError::NonFinitePoint);
            }
            if !(0.0..=1.0).contains(&y) {
                return Err(CurveError::YOutOfRange);
            }
        }
        for pair in points.windows(2) {
            if pair[1].0 <= pair[0].0 {
                return Err(CurveError::NonIncreasingX);
            }
        }
        let tangents = fritsch_carlson_tangents(&points);
        Ok(Self { points, tangents })
    }

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points
    }

    /// Evaluate at `x`, clamped to the curve's x-domain.
    pub fn eval(&self, x: f32) -> f32 {
        let first = self.points[0];
        let last = self.points[self.points.len() - 1];
        if x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        // Binary search for the segment containing x. The point count
        // is small and caller-bounded, but the search keeps eval O(log n).
        let mut lo = 0usize;
        let mut hi = self.points.len() - 1;
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.points[mid].0 <= x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (x0, y0) = self.points[lo];
        let (x1, y1) = self.points[lo + 1];
        let h = x1 - x0;
        let t = (x - x0) / h;
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        h00 * y0 + h10 * h * self.tangents[lo] + h01 * y1 + h11 * h * self.tangents[lo + 1]
    }
}

/// Fritsch–Carlson monotone tangents: secant slopes first, endpoint
/// tangents from the adjacent secant, interior tangents zeroed at
/// local extrema and otherwise the weighted harmonic mean of the
/// neighbouring secants, then the monotonicity limiter pass.
fn fritsch_carlson_tangents(points: &[(f32, f32)]) -> Vec<f32> {
    let n = points.len();
    let mut secants = vec![0.0f32; n - 1];
    for i in 0..n - 1 {
        secants[i] = (points[i + 1].1 - points[i].1) / (points[i + 1].0 - points[i].0);
    }
    let mut tangents = vec![0.0f32; n];
    tangents[0] = secants[0];
    tangents[n - 1] = secants[n - 2];
    for i in 1..n - 1 {
        let (d_prev, d_next) = (secants[i - 1], secants[i]);
        if d_prev * d_next <= 0.0 {
            tangents[i] = 0.0;
        } else {
            let h_prev = points[i].0 - points[i - 1].0;
            let h_next = points[i + 1].0 - points[i].0;
            let w1 = 2.0 * h_next + h_prev;
            let w2 = h_next + 2.0 * h_prev;
            tangents[i] = (w1 + w2) / (w1 / d_prev + w2 / d_next);
        }
    }
    // Limiter: scale tangents per segment so the Hermite piece stays
    // monotone (alpha^2 + beta^2 <= 9 region, Fritsch–Carlson).
    for i in 0..n - 1 {
        let d = secants[i];
        if d == 0.0 {
            tangents[i] = 0.0;
            tangents[i + 1] = 0.0;
            continue;
        }
        let alpha = tangents[i] / d;
        let beta = tangents[i + 1] / d;
        let norm = alpha * alpha + beta * beta;
        if norm > 9.0 {
            let tau = 3.0 / norm.sqrt();
            tangents[i] = tau * alpha * d;
            tangents[i + 1] = tau * beta * d;
        }
    }
    tangents
}
