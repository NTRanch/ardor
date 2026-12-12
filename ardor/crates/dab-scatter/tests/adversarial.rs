//! Adversarial tests: hostile or degenerate inputs are refused by
//! the named rule, or handled by the named fallback — never a NaN
//! placement, never a panic, never unbounded output.

use dab_scatter::{Camera, Params, ScatterError, Triangle, scatter};

fn triangle() -> Triangle {
    Triangle {
        a: [0.0, 0.0, 0.0],
        b: [2.0, 0.0, 0.0],
        c: [0.0, 2.0, 0.0],
    }
}

fn camera() -> Camera {
    Camera {
        position: [2.5, -3.0, 2.2],
        direction: [-0.45, 0.55, -0.4],
    }
}

fn params() -> Params {
    Params {
        seed: 47,
        density: 10.0,
        scale_min: 0.6,
        scale_max: 1.4,
        base_color: [0.9, 0.35, 0.2],
        variation: 0.6,
        facing: 1.0,
    }
}

#[test]
fn empty_surface_refused() {
    assert_eq!(
        scatter(&[], &camera(), &params()),
        Err(ScatterError::EmptySurface)
    );
}

#[test]
fn all_degenerate_surface_refused() {
    // Collinear vertices: a "triangle" with zero area.
    let line = Triangle {
        a: [0.0, 0.0, 0.0],
        b: [1.0, 0.0, 0.0],
        c: [2.0, 0.0, 0.0],
    };
    let point = Triangle {
        a: [1.0, 1.0, 1.0],
        b: [1.0, 1.0, 1.0],
        c: [1.0, 1.0, 1.0],
    };
    assert_eq!(
        scatter(&[line, point], &camera(), &params()),
        Err(ScatterError::ZeroArea)
    );
}

#[test]
fn degenerate_face_in_live_surface_is_skipped_not_fatal() {
    let line = Triangle {
        a: [0.0, 0.0, 0.0],
        b: [1.0, 0.0, 0.0],
        c: [2.0, 0.0, 0.0],
    };
    let dabs = scatter(&[line, triangle()], &camera(), &params()).unwrap();
    assert_eq!(dabs.len(), 20);
    assert!(
        dabs.iter().all(|d| d.face == 1),
        "all dabs on the live face"
    );
}

#[test]
fn nan_vertex_refused() {
    let bad = Triangle {
        a: [f64::NAN, 0.0, 0.0],
        b: [2.0, 0.0, 0.0],
        c: [0.0, 2.0, 0.0],
    };
    assert_eq!(
        scatter(&[bad], &camera(), &params()),
        Err(ScatterError::NonFiniteInput("surface vertex"))
    );
}

#[test]
fn infinite_vertex_refused() {
    let bad = Triangle {
        a: [0.0, 0.0, 0.0],
        b: [f64::INFINITY, 0.0, 0.0],
        c: [0.0, 2.0, 0.0],
    };
    assert!(matches!(
        scatter(&[bad], &camera(), &params()),
        Err(ScatterError::NonFiniteInput(_))
    ));
}

#[test]
fn negative_and_nan_density_refused() {
    let mut p = params();
    p.density = -1.0;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidDensity)
    );
    p.density = f64::NAN;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidDensity)
    );
}

#[test]
fn inverted_or_nonpositive_scale_range_refused() {
    let mut p = params();
    p.scale_min = 1.5;
    p.scale_max = 1.4;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidScaleRange)
    );
    p.scale_min = 0.0;
    p.scale_max = 1.4;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidScaleRange)
    );
    p.scale_min = f64::NAN;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidScaleRange)
    );
}

#[test]
fn out_of_range_variation_and_facing_refused() {
    let mut p = params();
    p.variation = 1.5;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidVariation)
    );
    p.variation = 0.6;
    p.facing = -0.1;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidFacing)
    );
    p.facing = f64::NAN;
    assert_eq!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::InvalidFacing)
    );
}

#[test]
fn zero_camera_direction_refused() {
    let cam = Camera {
        position: [0.0, 0.0, 5.0],
        direction: [0.0, 0.0, 0.0],
    };
    assert_eq!(
        scatter(&[triangle()], &cam, &params()),
        Err(ScatterError::NonFiniteInput("camera direction"))
    );
}

#[test]
fn camera_coincident_with_surface_point_stays_finite() {
    // Camera exactly on a surface vertex: dabs near it take the
    // reversed-view-direction fallback. No NaN may appear anywhere.
    let cam = Camera {
        position: [0.0, 0.0, 0.0],
        direction: [0.0, 0.0, -1.0],
    };
    let dabs = scatter(&[triangle()], &cam, &params()).unwrap();
    assert_eq!(dabs.len(), 20);
    for d in &dabs {
        assert!(d.position.iter().all(|c| c.is_finite()));
        assert!(d.orientation.iter().all(|c| c.is_finite()));
        assert!(d.euler_xyz.iter().all(|c| c.is_finite()));
        let l: f64 = d.orientation.iter().map(|c| c * c).sum::<f64>().sqrt();
        assert!(
            (l - 1.0).abs() < 1e-9,
            "unit quaternion even at the fallback"
        );
    }
}

#[test]
fn camera_on_the_normal_axis_stays_finite() {
    // Camera directly above the face centre, looking straight down:
    // the view is parallel to the normal everywhere near the centre,
    // so the tangent fallback axis is exercised.
    let cam = Camera {
        position: [0.5, 0.5, 5.0],
        direction: [0.0, 0.0, -1.0],
    };
    let dabs = scatter(&[triangle()], &cam, &params()).unwrap();
    for d in &dabs {
        assert!(d.orientation.iter().all(|c| c.is_finite()));
        assert!(d.euler_xyz.iter().all(|c| c.is_finite()));
    }
}

#[test]
fn unbounded_density_refused_by_cap() {
    let mut p = params();
    p.density = 1.0e12;
    match scatter(&[triangle()], &camera(), &p) {
        Err(ScatterError::OutputTooLarge(_)) => {}
        other => panic!("expected OutputTooLarge, got {other:?}"),
    }
}

#[test]
fn nan_base_color_refused() {
    let mut p = params();
    p.base_color = [f64::NAN, 0.0, 0.0];
    assert!(matches!(
        scatter(&[triangle()], &camera(), &p),
        Err(ScatterError::NonFiniteInput("base color"))
    ));
}
