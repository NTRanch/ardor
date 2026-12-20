//! Validation tests: the field computes what the studied chain
//! computes, in the cases where the expected value is known exactly.

use falloff::format::{parse_params, parse_surface, read_field_binary, write_field_binary};
use falloff::{Curve, FalloffParams, NoiseParams, Surface, SurfacePoint, compute_field};

fn linear_curve() -> Curve {
    Curve::new(vec![(0.0, 0.0), (1.0, 1.0)]).unwrap()
}

fn studied_curve() -> Curve {
    // The measured Float Curve points from the #41 group.
    Curve::new(vec![(0.0, 0.0), (0.14545478, 0.7875005), (1.0, 1.0)]).unwrap()
}

fn params(mix_factor: f32, curve: Curve) -> FalloffParams {
    FalloffParams {
        anchor: [0.0, 0.0, 0.0],
        width: 1.0,
        mix_factor,
        noise_offset: 0.4,
        noise: NoiseParams {
            seed: 7,
            scale: 4.0,
            detail: 4.5,
            roughness: 0.36666667,
            lacunarity: 2.0,
        },
        curve,
        max_thickness: 0.04,
    }
}

fn surface_along_x(distances: &[f32]) -> Surface {
    let points = distances
        .iter()
        .map(|&d| SurfacePoint {
            position: [d, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
        })
        .collect();
    Surface::new(points).unwrap()
}

#[test]
fn linear_curve_is_identity_and_clamps() {
    let c = linear_curve();
    for x in [0.0, 0.13, 0.5, 0.875, 1.0] {
        assert!((c.eval(x) - x).abs() < 1e-6, "eval({x}) = {}", c.eval(x));
    }
    assert_eq!(c.eval(-3.0), 0.0);
    assert_eq!(c.eval(7.5), 1.0);
}

#[test]
fn studied_curve_endpoints_and_monotonicity() {
    let c = studied_curve();
    assert_eq!(c.eval(0.0), 0.0);
    assert_eq!(c.eval(1.0), 1.0);
    assert!((c.eval(0.14545478) - 0.7875005).abs() < 1e-6);
    let mut prev = 0.0;
    for i in 1..=100 {
        let y = c.eval(i as f32 / 100.0);
        assert!(y >= prev - 1e-7, "not monotone at step {i}: {y} < {prev}");
        assert!((0.0..=1.0).contains(&y));
        prev = y;
    }
}

#[test]
fn distance_only_field_matches_hand_computation() {
    // mix_factor = 0 → the blend is pure distance; linear curve →
    // coverage = clamp(width − d) exactly.
    let surface = surface_along_x(&[0.0, 0.25, 0.5, 1.0, 2.0]);
    let field = compute_field(&surface, &params(0.0, linear_curve())).unwrap();
    let expected = [1.0, 0.75, 0.5, 0.0, 0.0];
    for (fp, &e) in field.iter().zip(&expected) {
        assert!(
            (fp.coverage - e).abs() < 1e-6,
            "coverage {} != {e}",
            fp.coverage
        );
        assert!((fp.thickness - e * 0.04).abs() < 1e-7);
    }
}

#[test]
fn noise_only_field_stays_in_range() {
    // mix_factor = 1 → the blend is pure noise + offset; with a wide
    // width every point gets some coverage, always within contract.
    let mut p = params(1.0, studied_curve());
    p.width = 10.0;
    let surface = surface_along_x(&[0.0, 0.3, 1.1, 4.7]);
    let field = compute_field(&surface, &p).unwrap();
    for fp in &field {
        assert!((0.0..=1.0).contains(&fp.coverage));
        assert!((fp.thickness - fp.coverage * 0.04).abs() < 1e-9);
        assert!(fp.coverage.is_finite() && fp.thickness.is_finite());
    }
}

#[test]
fn studied_parameters_at_anchor_give_full_coverage() {
    // Studied width and curve, distance-only: at the anchor g = width
    // = 1.4514 > 1, so the curve clamps to full coverage.
    let mut p = params(0.0, studied_curve());
    p.width = 1.4514;
    let surface = surface_along_x(&[0.0]);
    let field = compute_field(&surface, &p).unwrap();
    assert_eq!(field[0].coverage, 1.0);
    assert!((field[0].thickness - 0.04).abs() < 1e-9);
}

#[test]
fn fbm_output_range_and_seed_sensitivity() {
    let mut any_difference = false;
    for i in 0..32 {
        let p = [i as f32 * 0.37, 1.25, -2.5 + i as f32 * 0.11];
        let a = falloff::noise::fbm(3, p, 4.5, 0.36666667, 2.0);
        let b = falloff::noise::fbm(4, p, 4.5, 0.36666667, 2.0);
        assert!((0.0..=1.0).contains(&a), "fbm out of range: {a}");
        if a != b {
            any_difference = true;
        }
    }
    assert!(any_difference, "different seeds never differed");
    assert_eq!(falloff::noise::fbm(3, [0.0, 0.0, 0.0], 0.0, 0.5, 2.0), 0.5);
}

#[test]
fn format_round_trips_are_exact() {
    let surface = parse_surface("0 0 0 0 0 1\n# comment\n\n1.5 -2 0.25 0 1 0\n").unwrap();
    assert_eq!(surface.len(), 2);
    let p = params(0.45833334, studied_curve());
    let field = compute_field(&surface, &p).unwrap();
    let bytes = write_field_binary(&field);
    let back = read_field_binary(&bytes).unwrap();
    assert_eq!(field, back);
    let text = falloff::format::write_field_text(&field);
    let back_text = falloff::format::parse_field_text(&text).unwrap();
    assert_eq!(field, back_text);
}

#[test]
fn params_text_parses_the_studied_fixture() {
    let text = "\
anchor = -1.544, 0.2634, 1.6389
width = 1.4514
mix_factor = 0.45833334
noise_offset = 0.4
noise_seed = 0
noise_scale = 4.0
noise_detail = 4.5
noise_roughness = 0.36666667
noise_lacunarity = 2.0
max_thickness = 0.04
curve = 0:0, 0.14545478:0.7875005, 1:1
";
    let p = parse_params(text).unwrap();
    assert_eq!(p.width, 1.4514);
    assert_eq!(p.noise.seed, 0);
    assert_eq!(p.curve.points().len(), 3);
    p.validate().unwrap();
}
