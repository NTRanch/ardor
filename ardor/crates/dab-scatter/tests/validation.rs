//! Validation tests: the scatter does what the contract says, on
//! inputs shaped like real work.

use dab_scatter::{Camera, Dab, Params, Triangle, quat_rotate, scatter, to_json};

fn flat_triangle() -> Triangle {
    // Right triangle in the XY plane, legs 2x2, area exactly 2.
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

fn barycentric(tri: &Triangle, p: [f64; 3]) -> [f64; 3] {
    // Solve p = w0*a + w1*b + w2*c in the triangle's plane via the
    // standard dot-product method.
    let (a, b, c) = (tri.a, tri.b, tri.c);
    let sub = |u: [f64; 3], v: [f64; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let v0 = sub(b, a);
    let v1 = sub(c, a);
    let v2 = sub(p, a);
    let (d00, d01, d11) = (dot(v0, v0), dot(v0, v1), dot(v1, v1));
    let (d20, d21) = (dot(v2, v0), dot(v2, v1));
    let denom = d00 * d11 - d01 * d01;
    let w1 = (d11 * d20 - d01 * d21) / denom;
    let w2 = (d00 * d21 - d01 * d20) / denom;
    [1.0 - w1 - w2, w1, w2]
}

#[test]
fn count_is_density_times_area() {
    let dabs = scatter(&[flat_triangle()], &camera(), &params()).unwrap();
    assert_eq!(dabs.len(), 20, "density 10 over area 2");
}

#[test]
fn dabs_lie_on_their_face() {
    let tri = flat_triangle();
    let dabs = scatter(&[tri], &camera(), &params()).unwrap();
    for d in &dabs {
        let w = barycentric(&tri, d.position);
        for wi in w {
            assert!((-1e-9..=1.0 + 1e-9).contains(&wi), "barycentric {w:?}");
        }
        assert!(d.position[2].abs() < 1e-9, "on the XY plane");
    }
}

#[test]
fn orientation_z_axis_is_the_face_normal() {
    let dabs = scatter(&[flat_triangle()], &camera(), &params()).unwrap();
    for d in &dabs {
        let z = quat_rotate(d.orientation, [0.0, 0.0, 1.0]);
        assert!(
            (z[0]).abs() < 1e-9 && (z[1]).abs() < 1e-9 && (z[2] - 1.0).abs() < 1e-9,
            "z {z:?}"
        );
        // Unit quaternion.
        let l: f64 = d.orientation.iter().map(|c| c * c).sum::<f64>().sqrt();
        assert!((l - 1.0).abs() < 1e-12);
    }
}

#[test]
fn orientation_up_faces_the_camera_at_full_facing() {
    let cam = camera();
    let dabs = scatter(&[flat_triangle()], &cam, &params()).unwrap();
    for d in &dabs {
        let up = quat_rotate(d.orientation, [0.0, 1.0, 0.0]);
        // Camera direction projected onto the XY plane.
        let to_cam = [
            cam.position[0] - d.position[0],
            cam.position[1] - d.position[1],
            0.0,
        ];
        let l = (to_cam[0] * to_cam[0] + to_cam[1] * to_cam[1]).sqrt();
        let dot = (up[0] * to_cam[0] + up[1] * to_cam[1]) / l;
        assert!(
            dot > 1.0 - 1e-9,
            "dab up should aim at the camera, dot {dot}"
        );
    }
}

#[test]
fn determinism_twin_run_byte_identical() {
    let surf = dab_scatter::fixture_surface();
    let a = scatter(&surf, &camera(), &params()).unwrap();
    let b = scatter(&surf, &camera(), &params()).unwrap();
    assert_eq!(a, b);
    assert_eq!(
        to_json(&a),
        to_json(&b),
        "serialisation must be byte-identical"
    );
}

#[test]
fn different_seed_different_placements() {
    let mut p = params();
    let a = scatter(&[flat_triangle()], &camera(), &p).unwrap();
    p.seed = 48;
    let b = scatter(&[flat_triangle()], &camera(), &p).unwrap();
    assert_ne!(to_json(&a), to_json(&b));
}

#[test]
fn distribution_follows_face_area() {
    // Areas 1 and 3 (scaled copies of the same shape).
    let small = Triangle {
        a: [0.0, 0.0, 0.0],
        b: [1.0, 0.0, 0.0],
        c: [0.0, 2.0, 0.0],
    };
    let big = Triangle {
        a: [5.0, 0.0, 0.0],
        b: [8.0, 0.0, 0.0],
        c: [5.0, 2.0, 0.0],
    };
    assert_eq!(small.area(), 1.0);
    assert_eq!(big.area(), 3.0);
    let dabs = scatter(&[small, big], &camera(), &params()).unwrap();
    let on_small = dabs.iter().filter(|d| d.face == 0).count();
    let on_big = dabs.iter().filter(|d| d.face == 1).count();
    assert_eq!((on_small, on_big), (10, 30));
}

#[test]
fn scale_and_tint_stay_in_contract_ranges() {
    let p = params();
    let dabs = scatter(&[flat_triangle()], &camera(), &p).unwrap();
    for d in &dabs {
        assert!((p.scale_min..=p.scale_max).contains(&d.scale));
        for (t, base) in d.tint.iter().zip(p.base_color) {
            assert!((0.0..=1.0).contains(t));
            // tint = base * m with m in [1 - var/2, 1 + var/2].
            let m = t / base;
            let lo = 1.0 - p.variation / 2.0 - 1e-9;
            let hi = 1.0 + p.variation / 2.0 + 1e-9;
            assert!((lo..=hi).contains(&m));
        }
    }
}

#[test]
fn zero_variation_tint_equals_base_color() {
    let mut p = params();
    p.variation = 0.0;
    let dabs = scatter(&[flat_triangle()], &camera(), &p).unwrap();
    for d in &dabs {
        assert_eq!(d.tint, p.base_color);
    }
}

#[test]
fn zero_density_is_named_empty() {
    let mut p = params();
    p.density = 0.0;
    let dabs = scatter(&[flat_triangle()], &camera(), &p).unwrap();
    assert!(dabs.is_empty());
}

#[test]
fn fixture_round_trips_through_obj() {
    let surf = dab_scatter::fixture_surface();
    let text = dab_scatter::surface_to_obj(&surf);
    let back = dab_scatter::surface_from_obj(&text).unwrap();
    assert_eq!(surf.len(), back.len());
    for (a, b) in surf.iter().zip(&back) {
        for (va, vb) in [a.a, a.b, a.c].iter().zip([b.a, b.b, b.c]) {
            for i in 0..3 {
                assert!((va[i] - vb[i]).abs() < 1e-6);
            }
        }
    }
    // The fixture scatters to a non-trivial, finite placement set.
    let dabs = scatter(&surf, &camera(), &params()).unwrap();
    assert!(dabs.len() > 20);
    assert_all_finite(&dabs);
}

fn assert_all_finite(dabs: &[Dab]) {
    for d in dabs {
        assert!(d.position.iter().all(|c| c.is_finite()));
        assert!(d.orientation.iter().all(|c| c.is_finite()));
        assert!(d.euler_xyz.iter().all(|c| c.is_finite()));
        assert!(d.scale.is_finite());
        assert!(d.tint.iter().all(|c| c.is_finite()));
    }
}
