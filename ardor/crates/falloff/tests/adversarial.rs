//! Adversarial tests: degenerate surfaces, hostile parameters, and
//! corrupt files are refused by named rule — never a NaN field,
//! never a panic, never a silently clamped contract violation.

use falloff::format::{FormatError, parse_params, parse_surface, read_field_binary};
use falloff::{Curve, CurveError, FalloffError, FalloffParams, NoiseParams, Surface, SurfacePoint};

fn point(x: f32) -> SurfacePoint {
    SurfacePoint {
        position: [x, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
    }
}

fn base_params() -> FalloffParams {
    FalloffParams {
        anchor: [0.0, 0.0, 0.0],
        width: 1.0,
        mix_factor: 0.45833334,
        noise_offset: 0.4,
        noise: NoiseParams {
            seed: 0,
            scale: 4.0,
            detail: 4.5,
            roughness: 0.36666667,
            lacunarity: 2.0,
        },
        curve: Curve::new(vec![(0.0, 0.0), (1.0, 1.0)]).unwrap(),
        max_thickness: 0.04,
    }
}

#[test]
fn empty_surface_refused() {
    assert_eq!(Surface::new(vec![]), Err(FalloffError::EmptySurface));
    assert_eq!(
        parse_surface("# only a comment\n"),
        Err(FormatError::Field(FalloffError::EmptySurface))
    );
}

#[test]
fn oversized_surface_refused() {
    let points: Vec<SurfacePoint> = (0..=falloff::POINTS_MAX).map(|_| point(0.0)).collect();
    assert!(matches!(
        Surface::new(points),
        Err(FalloffError::SurfaceTooLarge { .. })
    ));
}

#[test]
fn non_finite_and_degenerate_points_refused_with_index() {
    let mut pts = vec![point(0.0), point(1.0)];
    pts[1].position[0] = f32::NAN;
    assert_eq!(
        Surface::new(pts),
        Err(FalloffError::NonFinitePosition { index: 1 })
    );

    let mut pts = vec![point(0.0)];
    pts[0].normal = [f32::INFINITY, 0.0, 0.0];
    assert_eq!(
        Surface::new(pts),
        Err(FalloffError::NonFiniteNormal { index: 0 })
    );

    let mut pts = vec![point(0.0)];
    pts[0].normal = [0.0, 0.0, 0.0];
    assert_eq!(
        Surface::new(pts),
        Err(FalloffError::DegenerateNormal { index: 0 })
    );
}

#[test]
fn anchor_inside_surface_is_valid() {
    // Anchor coincident with a point: distance 0, no singularity.
    let surface = Surface::new(vec![point(0.0)]).unwrap();
    let field = falloff::compute_field(&surface, &base_params()).unwrap();
    assert!(field[0].coverage.is_finite());
}

#[test]
fn hostile_parameters_refused() {
    let surface = Surface::new(vec![point(0.0)]).unwrap();
    let cases: Vec<(FalloffParams, FalloffError)> = {
        let b = base_params();
        vec![
            (
                FalloffParams {
                    anchor: [f32::INFINITY, 0.0, 0.0],
                    ..b.clone()
                },
                FalloffError::NonFiniteAnchor,
            ),
            (
                FalloffParams {
                    width: f32::NAN,
                    ..b.clone()
                },
                FalloffError::NonFiniteWidth,
            ),
            (
                FalloffParams {
                    mix_factor: 1.0001,
                    ..b.clone()
                },
                FalloffError::MixFactorOutOfRange,
            ),
            (
                FalloffParams {
                    mix_factor: -0.5,
                    ..b.clone()
                },
                FalloffError::MixFactorOutOfRange,
            ),
            (
                FalloffParams {
                    noise_offset: f32::NAN,
                    ..b.clone()
                },
                FalloffError::NonFiniteNoiseOffset,
            ),
            (
                FalloffParams {
                    noise: NoiseParams {
                        scale: 0.0,
                        ..b.noise
                    },
                    ..b.clone()
                },
                FalloffError::InvalidNoiseScale,
            ),
            (
                FalloffParams {
                    noise: NoiseParams {
                        detail: 24.5,
                        ..b.noise
                    },
                    ..b.clone()
                },
                FalloffError::InvalidNoiseDetail,
            ),
            (
                FalloffParams {
                    noise: NoiseParams {
                        detail: -1.0,
                        ..b.noise
                    },
                    ..b.clone()
                },
                FalloffError::InvalidNoiseDetail,
            ),
            (
                FalloffParams {
                    noise: NoiseParams {
                        roughness: 1.5,
                        ..b.noise
                    },
                    ..b.clone()
                },
                FalloffError::InvalidRoughness,
            ),
            (
                FalloffParams {
                    noise: NoiseParams {
                        lacunarity: 0.0,
                        ..b.noise
                    },
                    ..b.clone()
                },
                FalloffError::InvalidLacunarity,
            ),
            (
                FalloffParams {
                    max_thickness: -0.01,
                    ..b.clone()
                },
                FalloffError::InvalidMaxThickness,
            ),
        ]
    };
    for (params, expected) in cases {
        assert_eq!(
            falloff::compute_field(&surface, &params),
            Err(expected.clone()),
            "case {expected:?}"
        );
    }
}

#[test]
fn hostile_curves_refused() {
    assert_eq!(Curve::new(vec![(0.0, 0.0)]), Err(CurveError::TooFewPoints));
    assert_eq!(
        Curve::new(vec![(0.0, 0.0), (0.0, 1.0)]),
        Err(CurveError::NonIncreasingX)
    );
    assert_eq!(
        Curve::new(vec![(1.0, 0.0), (0.0, 1.0)]),
        Err(CurveError::NonIncreasingX)
    );
    assert_eq!(
        Curve::new(vec![(0.0, 0.0), (1.0, 1.2)]),
        Err(CurveError::YOutOfRange)
    );
    assert_eq!(
        Curve::new(vec![(0.0, -0.1), (1.0, 1.0)]),
        Err(CurveError::YOutOfRange)
    );
    assert_eq!(
        Curve::new(vec![(0.0, 0.0), (f32::NAN, 1.0)]),
        Err(CurveError::NonFinitePoint)
    );
}

#[test]
fn corrupt_files_refused() {
    // Surface line with a missing field names its line.
    assert!(matches!(
        parse_surface("0 0 0 0 0\n"),
        Err(FormatError::SurfaceLine { line: 1, .. })
    ));
    // Params: unknown key, duplicate key, missing key, bad value.
    assert!(matches!(
        parse_params("bogus = 1\n"),
        Err(FormatError::UnknownKey { .. })
    ));
    assert!(matches!(
        parse_params("width = 1\nwidth = 2\n"),
        Err(FormatError::DuplicateKey { .. })
    ));
    assert!(matches!(
        parse_params("width = 1\n"),
        Err(FormatError::MissingKey { .. })
    ));
    assert!(matches!(
        parse_params("width = wide\n"),
        Err(FormatError::BadValue { key: "width", .. })
    ));
    // Binary field: bad magic, bad version, truncation, trailing bytes.
    assert_eq!(
        read_field_binary(b"XXXX\x01\0\0\0\0\0"),
        Err(FormatError::BadMagic)
    );
    let mut bad_version = b"ACCF\x02\0\0\0\0\0".to_vec();
    assert!(matches!(
        read_field_binary(&bad_version),
        Err(FormatError::BadVersion { version: 2 })
    ));
    bad_version[4] = 1;
    bad_version.truncate(8);
    assert!(matches!(
        read_field_binary(&bad_version),
        Err(FormatError::Truncated { .. })
    ));
    let mut good = falloff::format::write_field_binary(&[falloff::FieldPoint {
        coverage: 0.5,
        thickness: 0.02,
    }]);
    good.push(0);
    assert!(matches!(
        read_field_binary(&good),
        Err(FormatError::TrailingBytes { extra: 1 })
    ));
}
