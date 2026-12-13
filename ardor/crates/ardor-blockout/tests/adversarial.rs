//! Adversarial gates: non-convex, degenerate, self-intersecting, and
//! over-limit inputs are refused with named errors at the boundary —
//! never silently repaired — and a refused command leaves the scene
//! byte-identical.

use ardor_blockout::commands::*;
use ardor_blockout::format::{parse, serialize};
use ardor_blockout::vec3::Vec3;
use ardor_blockout::{Block, Collision, CommandStack, ConvexVolume, Error, Grid, Scene};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn box_vol(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> ConvexVolume {
    ConvexVolume::from_box(v(x0, y0, z0), v(x1, y1, z1)).unwrap()
}

fn add(name: &str, vol: ConvexVolume) -> Box<AddBlock> {
    Box::new(AddBlock::new(name, vol, Collision::default()))
}

/// A self-intersecting (bowtie) volume: a cube with two loop vertices
/// of one face swapped, so the loop crosses itself.
fn bowtie_volume() -> ConvexVolume {
    let mut vol = box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    let face = vol
        .faces
        .iter_mut()
        .find(|f| f.verts.len() == 4)
        .expect("cube has quad faces");
    face.verts.swap(1, 2);
    vol
}

#[test]
fn sentinel_bowtie_operand_refused_at_command_boundary() {
    // MUST-FAIL SENTINEL: a self-intersecting volume used as a boolean
    // operand must be refused with the named InvalidOperand error, and
    // the scene must be untouched.
    let bad = bowtie_volume();
    assert!(
        bad.validate().is_err(),
        "the bowtie volume itself must not validate"
    );
    let mut scene = Scene { blocks: vec![] };
    // Placed directly (bypassing add_block's validation) to model a
    // corrupted scene reaching the command layer.
    scene.blocks.push(Block {
        name: "target".into(),
        volume: box_vol(0.0, 0.0, 0.0, 2.0, 2.0, 2.0),
        collision: Collision::default(),
    });
    scene.blocks.push(Block {
        name: "bad".into(),
        volume: bad,
        collision: Collision::default(),
    });
    let before = serialize(&scene);
    let mut stack = CommandStack::new();
    let err = stack
        .execute(&mut scene, Box::new(SubtractBlock::new(&["target"], "bad")))
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::InvalidOperand {
                op: "subtract_block",
                ..
            }
        ),
        "expected InvalidOperand, got {err}"
    );
    assert_eq!(serialize(&scene), before);
    assert_eq!(stack.undo_len(), 0);
    // And as a move_vertices operand.
    let err = stack
        .execute(
            &mut scene,
            Box::new(MoveVertices::new("bad", &[0], v(1.0, 0.0, 0.0))),
        )
        .unwrap_err();
    assert!(matches!(err, Error::InvalidOperand { .. }), "got {err}");
    assert_eq!(serialize(&scene), before);
}

#[test]
fn degenerate_box_refused() {
    // Zero extent on an axis.
    assert!(matches!(
        ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(1.0, 1.0, 0.0)),
        Err(Error::InvalidVolume { .. })
    ));
    // Non-finite corner.
    assert!(matches!(
        ConvexVolume::from_box(v(0.0, 0.0, 0.0), v(f64::NAN, 1.0, 1.0)),
        Err(Error::InvalidVolume { .. })
    ));
    // Non-convex prism base (an L-shaped base polygon).
    let l_base = [
        v(0.0, 0.0, 0.0),
        v(3.0, 0.0, 0.0),
        v(3.0, 0.0, 1.0),
        v(1.0, 0.0, 1.0),
        v(1.0, 0.0, 3.0),
        v(0.0, 0.0, 3.0),
    ];
    assert!(matches!(
        ConvexVolume::from_prism(&l_base, v(0.0, 2.0, 0.0)),
        Err(Error::InvalidVolume { .. })
    ));
}

#[test]
fn flat_volume_in_file_refused() {
    // A "box" with zero height: its side faces have zero area.
    let text = "\
ardor-blockout 1
block flat static 1 1
v 0 0 0
v 2 0 0
v 2 3 0
v 0 3 0
v 0 0 0
v 2 0 0
v 2 3 0
v 0 3 0
f -1 0 1 5 4
f -1 2 6 7 3
f -1 0 4 7 3
f -1 1 2 6 5
f -1 0 3 2 1
f -1 4 5 6 7
end
";
    let err = parse(text).unwrap_err();
    assert!(
        matches!(err, Error::Parse { .. } | Error::InvalidVolume { .. }),
        "expected a named refusal, got {err}"
    );
}

#[test]
fn nonconvex_volume_in_file_refused() {
    // An L-shaped prism (a valid prism shape, but not convex): the
    // vertex at (3,0,0) lies outside the inner wall's half-space, so
    // validation must refuse it as not convex.
    let text = "\
ardor-blockout 1
block ell static 1 1
v 0 0 0
v 3 0 0
v 3 1 0
v 1 1 0
v 1 3 0
v 0 3 0
v 0 0 2
v 3 0 2
v 3 1 2
v 1 1 2
v 1 3 2
v 0 3 2
f -1 0 5 4 3 2 1
f -1 6 7 8 9 10 11
f -1 0 1 7 6
f -1 1 2 8 7
f -1 2 3 9 8
f -1 3 4 10 9
f -1 4 5 11 10
f -1 5 0 6 11
end
";
    let err = parse(text).unwrap_err();
    assert!(
        matches!(err, Error::InvalidVolume { .. }),
        "expected InvalidVolume, got {err}"
    );
}

#[test]
fn malformed_files_refused_with_named_errors() {
    // Wrong version.
    assert!(matches!(
        parse("ardor-blockout 2\n"),
        Err(Error::UnsupportedVersion { .. })
    ));
    // No header at all.
    assert!(matches!(parse("hello\n"), Err(Error::Parse { .. })));
    assert!(matches!(parse(""), Err(Error::Parse { .. })));
    // Vertex index out of range.
    let bad_index = "\
ardor-blockout 1
block t static 1 1
v 0 0 0
v 2 0 0
v 0 2 0
v 0 0 2
f -1 0 2 1
f -1 0 1 99
f -1 0 3 2
f -1 1 2 3
end
";
    assert!(matches!(parse(bad_index), Err(Error::Parse { .. })));
    // Unterminated block.
    let unterminated = "\
ardor-blockout 1
block t static 1 1
v 0 0 0
";
    assert!(matches!(parse(unterminated), Err(Error::Parse { .. })));
    // Unknown keyword.
    let unknown = "\
ardor-blockout 1
frobnicate 1 2 3
";
    assert!(matches!(parse(unknown), Err(Error::Parse { .. })));
    // Invalid block name.
    let bad_name = "\
ardor-blockout 1
block bad!name static 1 1
end
";
    assert!(matches!(parse(bad_name), Err(Error::InvalidName { .. })));
    // Duplicate block name (two tetrahedra with the same name).
    let tet = "\
block t static 1 1
v 0 0 0
v 2 0 0
v 0 2 0
v 0 0 2
f -1 0 2 1
f -1 0 1 3
f -1 0 3 2
f -1 1 2 3
end
";
    let dup = format!("ardor-blockout 1\n{tet}{tet}");
    assert!(matches!(parse(&dup), Err(Error::DuplicateName { .. })));
    // Non-finite coordinate.
    let nan = "\
ardor-blockout 1
block t static 1 1
v 0 0 NaN
end
";
    assert!(matches!(parse(nan), Err(Error::Parse { .. })));
}

#[test]
fn vertex_limit_in_file_refused() {
    // 513 vertices in one block: the 513th 'v' line trips the limit.
    let mut text = String::from("ardor-blockout 1\nblock big static 1 1\n");
    for i in 0..513 {
        text.push_str(&format!("v {i} 0 0\n"));
    }
    text.push_str("end\n");
    let err = parse(&text).unwrap_err();
    assert!(
        matches!(
            err,
            Error::LimitExceeded {
                what: "vertices per block",
                limit: 512,
                actual: 513
            }
        ),
        "got {err}"
    );
}

#[test]
fn boolean_operand_face_limit_refused() {
    // A 200-point Fibonacci sphere hull has ~396 triangular faces,
    // over the 128-face boolean operand limit.
    let mut points = Vec::new();
    let n = 200;
    for i in 0..n {
        let y = 1.0 - (i as f64 / (n - 1) as f64) * 2.0;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let theta = i as f64 * 2.399_963_229_728_653;
        points.push(v(r * theta.cos() * 5.0, y * 5.0, r * theta.sin() * 5.0));
    }
    let sphere = ConvexVolume::hull_of(&points, &[]).unwrap();
    assert!(sphere.faces.len() > 128, "faces {}", sphere.faces.len());
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack.execute(&mut scene, add("big", sphere)).unwrap();
    stack
        .execute(&mut scene, add("t", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)))
        .unwrap();
    let before = serialize(&scene);
    let err = stack
        .execute(&mut scene, Box::new(SubtractBlock::new(&["t"], "big")))
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::LimitExceeded {
                what: "faces per boolean operand",
                limit: 128,
                ..
            }
        ),
        "got {err}"
    );
    assert_eq!(serialize(&scene), before);
}

#[test]
fn clip_that_does_not_cut_refused() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)))
        .unwrap();
    let before = serialize(&scene);
    // Plane far away from the block.
    let plane = ardor_blockout::Plane::from_normal_point(v(1.0, 0.0, 0.0), v(100.0, 0.0, 0.0));
    let err = stack
        .execute(&mut scene, Box::new(ClipBlock::new("a", plane, -1)))
        .unwrap_err();
    assert!(
        matches!(err, Error::EmptyResult { op: "clip_block" }),
        "got {err}"
    );
    // Plane coincident with the +x face: one side is the whole block,
    // the other is empty — still not a cut.
    let plane = ardor_blockout::Plane::from_normal_point(v(1.0, 0.0, 0.0), v(1.0, 0.0, 0.0));
    let err = stack
        .execute(&mut scene, Box::new(ClipBlock::new("a", plane, -1)))
        .unwrap_err();
    assert!(
        matches!(err, Error::EmptyResult { op: "clip_block" }),
        "got {err}"
    );
    assert_eq!(serialize(&scene), before);
}

#[test]
fn move_face_planar_collapse_refused() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)))
        .unwrap();
    let before = serialize(&scene);
    let face = scene
        .get("a")
        .unwrap()
        .volume
        .faces
        .iter()
        .position(|f| f.plane.normal == v(1.0, 0.0, 0.0))
        .unwrap();
    // Moving the +x face in by 2 crosses the -x face: empty result.
    let err = stack
        .execute(&mut scene, Box::new(MoveFacePlanar::new("a", face, -2.0)))
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::EmptyResult {
                op: "move_face_planar"
            }
        ),
        "got {err}"
    );
    assert_eq!(serialize(&scene), before);
    // Face index out of range.
    let err = stack
        .execute(&mut scene, Box::new(MoveFacePlanar::new("a", 99, 1.0)))
        .unwrap_err();
    assert!(matches!(err, Error::InvalidOperand { .. }), "got {err}");
}

#[test]
fn snap_collapse_refused() {
    // A 0.1-sized block snapped to a unit grid collapses to a point.
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(
            &mut scene,
            add("tiny", box_vol(0.1, 0.1, 0.1, 0.2, 0.2, 0.2)),
        )
        .unwrap();
    let before = serialize(&scene);
    let err = stack
        .execute(
            &mut scene,
            Box::new(SnapBlocksToGrid::new(&["tiny"], Grid::new(1.0))),
        )
        .unwrap_err();
    assert!(matches!(err, Error::DegenerateHull { .. }), "got {err}");
    assert_eq!(serialize(&scene), before);
}

#[test]
fn unknown_and_duplicate_blocks_refused() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    assert!(matches!(
        stack.execute(
            &mut scene,
            Box::new(TranslateBlocks::new(&["ghost"], v(1.0, 0.0, 0.0)))
        ),
        Err(Error::UnknownBlock { .. })
    ));
    assert!(matches!(
        stack.execute(&mut scene, Box::new(RemoveBlocks::new(&["ghost"]))),
        Err(Error::UnknownBlock { .. })
    ));
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)))
        .unwrap();
    assert!(matches!(
        stack.execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0))),
        Err(Error::DuplicateName { .. })
    ));
    assert_eq!(stack.undo_len(), 1);
    // Empty-stack undo/redo are named refusals too.
    let mut stack2 = CommandStack::new();
    assert!(matches!(stack2.undo(&mut scene), Err(Error::NothingToUndo)));
    assert!(matches!(stack2.redo(&mut scene), Err(Error::NothingToRedo)));
}
