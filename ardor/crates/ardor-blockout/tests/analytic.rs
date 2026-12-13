//! Validation gates against analytic geometry ground truth: closed-form
//! volumes, areas, counts, and containment, computed in this file from
//! first principles — never from the crate's own derived values.

use ardor_blockout::snap::{Grid, snap_to_vertex};
use ardor_blockout::vec3::Vec3;
use ardor_blockout::volume::ConvexVolume;
use ardor_blockout::{Block, Collision, Scene};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn box_metrics_match_closed_form() {
    // A 2 x 3 x 4 box: volume 24, surface area 2*(6+8+12) = 52,
    // 8 vertices, 6 faces, 12 edges, centroid at the centre.
    let b = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 3.0, 4.0)).unwrap();
    assert!(approx(b.volume(), 24.0), "volume {}", b.volume());
    assert!(approx(b.surface_area(), 52.0), "area {}", b.surface_area());
    assert_eq!(b.vertices.len(), 8);
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges().len(), 12);
    let c = b.centroid();
    assert!(
        approx(c.x, 1.0) && approx(c.y, 1.5) && approx(c.z, 2.0),
        "centroid {c:?}"
    );
}

#[test]
fn prism_metrics_match_closed_form() {
    // Right-triangle base (legs 2 and 2, area 2) extruded by 3: volume 6.
    // A triangular prism has 6 vertices, 5 faces, 9 edges.
    let p = ConvexVolume::from_prism(
        &[v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), v(0.0, 0.0, 2.0)],
        v(0.0, 3.0, 0.0),
    )
    .unwrap();
    assert!(approx(p.volume(), 6.0), "volume {}", p.volume());
    assert_eq!(p.vertices.len(), 6);
    assert_eq!(p.faces.len(), 5);
    assert_eq!(p.edges().len(), 9);
    assert!(p.contains_point(v(0.5, 1.5, 0.5)));
    // Beyond the hypotenuse (x + z <= 2 inside).
    assert!(!p.contains_point(v(1.5, 1.5, 1.5)));
}

#[test]
fn sentinel_two_box_subtraction() {
    // MUST-PASS SENTINEL: box A (0,0,0)-(4,4,4) minus box B
    // (2,-1,-1)-(6,5,5). B covers the x >= 2 half of A across its full
    // y/z extent, so A \ B is exactly the box (0,0,0)-(2,4,4):
    // one fragment, volume 32, identical to the closed-form box.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(4.0, 4.0, 4.0)).unwrap();
    let b = ConvexVolume::from_box(v(2.0, -1.0, -1.0), v(6.0, 5.0, 5.0)).unwrap();
    let frags = a.subtract(&b);
    assert_eq!(frags.len(), 1, "fragments: {}", frags.len());
    let expected = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 4.0, 4.0)).unwrap();
    assert!(approx(frags[0].volume(), 32.0));
    assert_eq!(frags[0], expected);
}

#[test]
fn subtraction_through_hole_fragment_volumes() {
    // A (0,0,0)-(6,2,6), volume 72. B (2,-1,2)-(4,3,4) punches a
    // 2 x 2 through-hole along y, removing 8. The splitting
    // decomposition yields 4 fragments with volumes {24, 16, 16, 8}.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(6.0, 2.0, 6.0)).unwrap();
    let b = ConvexVolume::from_box(v(2.0, -1.0, 2.0), v(4.0, 3.0, 4.0)).unwrap();
    let frags = a.subtract(&b);
    assert_eq!(frags.len(), 4, "fragments: {}", frags.len());
    let mut vols: Vec<f64> = frags.iter().map(|f| f.volume()).collect();
    vols.sort_by(|x, y| x.partial_cmp(y).unwrap());
    assert!(approx(vols[0], 8.0), "vols {vols:?}");
    assert!(approx(vols[1], 16.0), "vols {vols:?}");
    assert!(approx(vols[2], 16.0), "vols {vols:?}");
    assert!(approx(vols[3], 24.0), "vols {vols:?}");
    let total: f64 = vols.iter().sum();
    assert!(approx(total, 64.0), "total {total}");
    // Fragments are pairwise disjoint: no fragment's centroid is inside
    // another fragment.
    for (i, f) in frags.iter().enumerate() {
        for (j, g) in frags.iter().enumerate() {
            if i != j {
                assert!(
                    !g.contains_point(f.centroid()),
                    "fragment {i} centroid inside {j}"
                );
            }
        }
    }
}

#[test]
fn intersect_boxes_matches_closed_form() {
    // (0,0,0)-(4,4,4) ∩ (2,1,-1)-(6,3,5) = (2,1,0)-(4,3,4), volume 16.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(4.0, 4.0, 4.0)).unwrap();
    let b = ConvexVolume::from_box(v(2.0, 1.0, -1.0), v(6.0, 3.0, 5.0)).unwrap();
    let i = a.intersect(&b).expect("boxes overlap");
    let expected = ConvexVolume::from_box(v(2.0, 1.0, 0.0), v(4.0, 3.0, 4.0)).unwrap();
    assert!(approx(i.volume(), 16.0));
    assert_eq!(i, expected);
    // Disjoint boxes have no intersection.
    let far = ConvexVolume::from_box(v(10.0, 10.0, 10.0), v(11.0, 11.0, 11.0)).unwrap();
    assert!(a.intersect(&far).is_none());
}

#[test]
fn merge_hull_is_the_combined_box() {
    // Two boxes sharing the x = 2 face: their hull-union is the
    // combined box (0,0,0)-(4,2,2), volume 16.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0)).unwrap();
    let b = ConvexVolume::from_box(v(2.0, 0.0, 0.0), v(4.0, 2.0, 2.0)).unwrap();
    let mut points = a.vertices.clone();
    points.extend(b.vertices.iter().copied());
    let hull = ConvexVolume::hull_of(&points, &[&a, &b]).unwrap();
    let expected = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(4.0, 2.0, 2.0)).unwrap();
    assert!(approx(hull.volume(), 16.0));
    assert_eq!(hull, expected);
}

#[test]
fn clip_halves_match_closed_form() {
    // Cutting the 4-cube at x = 2 gives two 2 x 4 x 4 halves.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(4.0, 4.0, 4.0)).unwrap();
    let plane = ardor_blockout::Plane::from_normal_point(v(1.0, 0.0, 0.0), v(2.0, 0.0, 0.0));
    let lo = a.cut(plane, -1).expect("lo half");
    let hi = a.cut(plane.flipped(), -1).expect("hi half");
    assert_eq!(
        lo,
        ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 4.0, 4.0)).unwrap()
    );
    assert_eq!(
        hi,
        ConvexVolume::from_box(v(2.0, 0.0, 0.0), v(4.0, 4.0, 4.0)).unwrap()
    );
    assert!(approx(lo.volume() + hi.volume(), 64.0));
}

#[test]
fn move_face_planar_grows_box_by_face_area_times_offset() {
    // Moving the +x face of a 2-cube out by 1 adds 2*2*1 = 4: 8 -> 12,
    // and the result is exactly the box (0,0,0)-(3,2,2).
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0)).unwrap();
    let face = a
        .faces
        .iter()
        .position(|f| f.plane.normal == v(1.0, 0.0, 0.0))
        .expect("box has a +x face");
    let moved = a.face_translated(face, 1.0).expect("face moves out");
    assert!(approx(moved.volume(), 12.0));
    assert_eq!(
        moved,
        ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(3.0, 2.0, 2.0)).unwrap()
    );
    // Moving it in past the opposite face leaves nothing.
    assert!(a.face_translated(face, -3.0).is_none());
}

#[test]
fn move_vertex_adds_a_pyramid() {
    // Unit cube with the (0,0,0) corner pushed to (-1,0,0): the hull is
    // the cube plus a pyramid on the x = 0 face (base 1, height 1,
    // volume 1/3), total 4/3.
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0)).unwrap();
    let idx = a
        .vertices
        .iter()
        .position(|&p| p == v(0.0, 0.0, 0.0))
        .expect("corner exists");
    let mut points = a.vertices.clone();
    points[idx] = points[idx] + v(-1.0, 0.0, 0.0);
    let hull = ConvexVolume::hull_of(&points, &[&a]).unwrap();
    assert!(approx(hull.volume(), 4.0 / 3.0), "volume {}", hull.volume());
}

#[test]
fn grid_snap_matches_the_scale_law() {
    // Unit grid, round-half-up per component (floor(x + 0.5)).
    let g = Grid::new(1.0);
    assert_eq!(g.snap_point(v(0.4, 0.6, -0.5)), v(0.0, 1.0, 0.0));
    // Subdivisions divide the step: unit 1 / 4 = 0.25.
    let g = Grid {
        unit: 1.0,
        power_of_two: 0,
        subdivisions: Some(4),
    };
    assert_eq!(g.snap_scalar(0.3), 0.25);
    assert_eq!(g.snap_scalar(0.4), 0.5);
    // Power-of-two scaling: 0.5 * 2^1 = 1.
    let g = Grid {
        unit: 0.5,
        power_of_two: 1,
        subdivisions: None,
    };
    assert_eq!(g.step(), 1.0);
    assert_eq!(g.snap_scalar(2.6), 3.0);
}

#[test]
fn vertex_snap_world_radius() {
    let mut scene = Scene::new();
    scene
        .add_block(Block {
            name: "b".into(),
            volume: ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0)).unwrap(),
            collision: Collision::default(),
        })
        .unwrap();
    // Within radius of the (2,2,2) corner: snaps exactly onto it.
    assert_eq!(
        snap_to_vertex(v(2.1, 2.05, 1.9), &scene, None, 0.5),
        v(2.0, 2.0, 2.0)
    );
    // Out of range: unchanged.
    assert_eq!(
        snap_to_vertex(v(5.0, 5.0, 5.0), &scene, None, 0.5),
        v(5.0, 5.0, 5.0)
    );
    // Excluding the only block: unchanged.
    assert_eq!(
        snap_to_vertex(v(2.1, 2.05, 1.9), &scene, Some("b"), 0.5),
        v(2.1, 2.05, 1.9)
    );
}

#[test]
fn contains_point_probes() {
    let a = ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(2.0, 2.0, 2.0)).unwrap();
    assert!(a.contains_point(v(1.0, 1.0, 1.0)));
    assert!(
        a.contains_point(v(2.0, 1.0, 1.0)),
        "on the face counts as inside"
    );
    assert!(!a.contains_point(v(2.0000001, 1.0, 1.0)));
    assert!(!a.contains_point(v(-0.5, 1.0, 1.0)));
}
