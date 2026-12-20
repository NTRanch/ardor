//! Command gates: round-trips (any edit sequence, full undo ->
//! byte-identical prior state, redo -> byte-identical edited state,
//! compared by serialised bytes), the composite contract, and the
//! worked example: a small room built end to end and verified
//! numerically.

use ardor_blockout::commands::*;
use ardor_blockout::format::{parse, serialize};
use ardor_blockout::vec3::Vec3;
use ardor_blockout::{Collision, CollisionKind, CommandStack, ConvexVolume, Grid, Scene};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn box_vol(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> ConvexVolume {
    ConvexVolume::from_box(v(x0, y0, z0), v(x1, y1, z1)).unwrap()
}

fn add(name: &str, vol: ConvexVolume) -> Box<AddBlock> {
    Box::new(AddBlock::new(name, vol, Collision::default()))
}

#[test]
fn add_translate_undo_redo_byte_identical() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    let empty_ser = serialize(&scene);
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 2.0, 2.0, 2.0)))
        .unwrap();
    let ser1 = serialize(&scene);
    stack
        .execute(
            &mut scene,
            Box::new(TranslateBlocks::new(&["a"], v(1.0, 0.0, 0.0))),
        )
        .unwrap();
    let ser2 = serialize(&scene);
    assert_eq!(
        scene.get("a").unwrap().volume,
        box_vol(1.0, 0.0, 0.0, 3.0, 2.0, 2.0)
    );
    stack.undo(&mut scene).unwrap();
    assert_eq!(serialize(&scene), ser1);
    stack.undo(&mut scene).unwrap();
    assert_eq!(serialize(&scene), empty_ser);
    stack.redo(&mut scene).unwrap();
    assert_eq!(serialize(&scene), ser1);
    stack.redo(&mut scene).unwrap();
    assert_eq!(serialize(&scene), ser2);
}

#[test]
fn worked_example_room() {
    // A room: outer shell 6 x 3 x 5 (volume 90), inner core
    // (0.2,0,0.2)-(5.8,3,4.8) subtracted -> 4 wall fragments totalling
    // 90 - 77.28 = 12.72. A doorway (0.9 wide, 2.1 high) cut through
    // the z-min wall removes 0.9 * 2.1 * 0.2 = 0.378 -> 12.342 total.
    // A partition is added, translated, and snapped back onto the
    // 0.5 grid.
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(
            &mut scene,
            add("shell", box_vol(0.0, 0.0, 0.0, 6.0, 3.0, 5.0)),
        )
        .unwrap();
    stack
        .execute(
            &mut scene,
            add("core", box_vol(0.2, 0.0, 0.2, 5.8, 3.0, 4.8)),
        )
        .unwrap();
    stack
        .execute(&mut scene, Box::new(SubtractBlock::new(&["shell"], "core")))
        .unwrap();
    assert_eq!(
        scene.blocks.len(),
        4,
        "wall fragments: {:?}",
        scene.blocks.iter().map(|b| &b.name).collect::<Vec<_>>()
    );
    let total: f64 = scene.blocks.iter().map(|b| b.volume.volume()).sum();
    assert!(approx(total, 12.72), "walls total {total}");

    // The z-min wall is the fragment containing (1, 1, 0.1).
    let wall = scene
        .blocks
        .iter()
        .find(|b| b.volume.contains_point(v(1.0, 1.0, 0.1)))
        .expect("a wall fragment contains the probe")
        .name
        .clone();
    stack
        .execute(
            &mut scene,
            add("door", box_vol(2.0, 0.0, -0.1, 2.9, 2.1, 0.3)),
        )
        .unwrap();
    stack
        .execute(
            &mut scene,
            Box::new(SubtractBlock::new(&[wall.as_str()], "door")),
        )
        .unwrap();
    let total: f64 = scene.blocks.iter().map(|b| b.volume.volume()).sum();
    assert!(approx(total, 12.342), "after doorway {total}");
    // Doorway probe: inside the cut, inside no block.
    assert!(
        !scene
            .blocks
            .iter()
            .any(|b| b.volume.contains_point(v(2.45, 1.0, 0.1))),
        "doorway probe must be open"
    );
    // Wall probe: still solid. Room interior probe: open.
    assert!(
        scene
            .blocks
            .iter()
            .any(|b| b.volume.contains_point(v(1.0, 1.0, 0.1)))
    );
    assert!(
        !scene
            .blocks
            .iter()
            .any(|b| b.volume.contains_point(v(3.0, 1.5, 2.5)))
    );

    // Partition: added on-grid, translated off-grid, snapped back.
    stack
        .execute(
            &mut scene,
            add("partition", box_vol(3.0, 0.0, 0.5, 3.5, 3.0, 4.5)),
        )
        .unwrap();
    stack
        .execute(
            &mut scene,
            Box::new(TranslateBlocks::new(&["partition"], v(0.25, 0.0, 0.0))),
        )
        .unwrap();
    stack
        .execute(
            &mut scene,
            Box::new(SnapBlocksToGrid::new(&["partition"], Grid::new(0.5))),
        )
        .unwrap();
    let p = &scene.get("partition").unwrap().volume;
    let (min, max) = p.aabb();
    assert_eq!(min, v(3.5, 0.0, 0.5));
    assert_eq!(max, v(4.0, 3.0, 4.5));
    assert!(approx(p.volume(), 6.0));

    // The whole scene round-trips through the format byte-identically.
    let text = serialize(&scene);
    let back = parse(&text).unwrap();
    assert_eq!(serialize(&back), text);
    assert_eq!(back.blocks.len(), scene.blocks.len());

    // Full undo returns the empty scene byte-identically; full redo
    // returns the finished room byte-identically.
    let steps = stack.undo_len();
    for _ in 0..steps {
        stack.undo(&mut scene).unwrap();
    }
    assert_eq!(serialize(&scene), serialize(&Scene::new()));
    for _ in 0..steps {
        stack.redo(&mut scene).unwrap();
    }
    assert_eq!(serialize(&scene), text);
}

#[test]
fn undo_storm_returns_byte_identical_origin() {
    // A deterministic pseudo-random command sequence (LCG), then full
    // undo -> byte-identical empty scene, full redo -> byte-identical
    // final state.
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    let mut state: u64 = 0x853c_49e6_748f_ea9b;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    let mut live: Vec<String> = Vec::new();
    let mut counter = 0usize;
    for _ in 0..200 {
        let r = next() % 100;
        if r < 45 || live.is_empty() {
            let name = format!("s{counter}");
            counter += 1;
            let x = (next() % 20) as f64;
            let z = (next() % 20) as f64;
            let sx = 1.0 + (next() % 3) as f64;
            let sz = 1.0 + (next() % 3) as f64;
            stack
                .execute(
                    &mut scene,
                    add(&name, box_vol(x, 0.0, z, x + sx, 2.0, z + sz)),
                )
                .unwrap();
            live.push(name);
        } else if r < 70 {
            let name = live[next() % live.len()].clone();
            let off = if next() % 2 == 0 {
                v(1.0, 0.0, 0.0)
            } else {
                v(0.0, 0.0, 1.0)
            };
            stack
                .execute(
                    &mut scene,
                    Box::new(TranslateBlocks::new(&[name.as_str()], off)),
                )
                .unwrap();
        } else if r < 85 {
            let idx = next() % live.len();
            let name = live.remove(idx);
            stack
                .execute(&mut scene, Box::new(RemoveBlocks::new(&[name.as_str()])))
                .unwrap();
        } else {
            let name = live[next() % live.len()].clone();
            let kind = if next() % 2 == 0 {
                CollisionKind::None
            } else {
                CollisionKind::Static
            };
            stack
                .execute(
                    &mut scene,
                    Box::new(SetCollision::new(
                        &name,
                        Collision {
                            kind,
                            layer: 3,
                            mask: 5,
                        },
                    )),
                )
                .unwrap();
        }
    }
    let final_ser = serialize(&scene);
    assert_eq!(stack.undo_len(), 200);
    for _ in 0..200 {
        stack.undo(&mut scene).unwrap();
    }
    assert_eq!(serialize(&scene), serialize(&Scene::new()));
    for _ in 0..200 {
        stack.redo(&mut scene).unwrap();
    }
    assert_eq!(serialize(&scene), final_ser);
}

#[test]
fn composite_rolls_back_on_refusal() {
    // A composite whose second child is refused (duplicate name) must
    // leave the scene exactly as it was and not reach the stack.
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    let list = ardor_blockout::CommandList {
        label: "pair".to_string(),
        commands: vec![
            add("x", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)),
            add("x", box_vol(2.0, 2.0, 2.0, 3.0, 3.0, 3.0)),
        ],
    };
    let before = serialize(&scene);
    assert!(stack.execute(&mut scene, Box::new(list)).is_err());
    assert_eq!(serialize(&scene), before);
    assert_eq!(stack.undo_len(), 0);
}

#[test]
fn composite_undoes_as_one_entry() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    let list = ardor_blockout::CommandList {
        label: "trio".to_string(),
        commands: vec![
            add("a", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)),
            add("b", box_vol(2.0, 0.0, 0.0, 3.0, 1.0, 1.0)),
            Box::new(TranslateBlocks::new(&["a"], v(0.0, 1.0, 0.0))),
        ],
    };
    stack.execute(&mut scene, Box::new(list)).unwrap();
    assert_eq!(stack.undo_len(), 1);
    assert_eq!(
        scene.get("a").unwrap().volume,
        box_vol(0.0, 1.0, 0.0, 1.0, 2.0, 1.0)
    );
    stack.undo(&mut scene).unwrap();
    assert_eq!(serialize(&scene), serialize(&Scene::new()));
    stack.redo(&mut scene).unwrap();
    assert_eq!(
        scene.get("a").unwrap().volume,
        box_vol(0.0, 1.0, 0.0, 1.0, 2.0, 1.0)
    );
}

#[test]
fn merge_command_hull_union_and_undo() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 2.0, 2.0, 2.0)))
        .unwrap();
    stack
        .execute(&mut scene, add("b", box_vol(2.0, 0.0, 0.0, 4.0, 2.0, 2.0)))
        .unwrap();
    stack
        .execute(&mut scene, Box::new(MergeBlocks::new(&["a", "b"], "ab")))
        .unwrap();
    assert_eq!(scene.blocks.len(), 1);
    assert_eq!(
        scene.get("ab").unwrap().volume,
        box_vol(0.0, 0.0, 0.0, 4.0, 2.0, 2.0)
    );
    stack.undo(&mut scene).unwrap();
    assert_eq!(scene.blocks.len(), 2);
}

#[test]
fn intersect_command_consumes_tool_and_can_empty_target() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 4.0, 4.0, 4.0)))
        .unwrap();
    stack
        .execute(&mut scene, add("b", box_vol(2.0, 1.0, -1.0, 6.0, 3.0, 5.0)))
        .unwrap();
    stack
        .execute(&mut scene, Box::new(IntersectBlock::new("a", "b")))
        .unwrap();
    assert_eq!(scene.blocks.len(), 1);
    assert_eq!(
        scene.get("a").unwrap().volume,
        box_vol(2.0, 1.0, 0.0, 4.0, 3.0, 4.0)
    );
    // Disjoint intersection removes the target as well as the tool.
    stack
        .execute(
            &mut scene,
            add("c", box_vol(10.0, 10.0, 10.0, 11.0, 11.0, 11.0)),
        )
        .unwrap();
    stack
        .execute(
            &mut scene,
            add("d", box_vol(20.0, 20.0, 20.0, 21.0, 21.0, 21.0)),
        )
        .unwrap();
    stack
        .execute(&mut scene, Box::new(IntersectBlock::new("c", "d")))
        .unwrap();
    assert!(scene.get("c").is_err());
    assert!(scene.get("d").is_err());
}

#[test]
fn subtract_untouched_target_is_left_exactly() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 2.0, 2.0, 2.0)))
        .unwrap();
    stack
        .execute(
            &mut scene,
            add("far", box_vol(10.0, 10.0, 10.0, 11.0, 11.0, 11.0)),
        )
        .unwrap();
    stack
        .execute(&mut scene, Box::new(SubtractBlock::new(&["a"], "far")))
        .unwrap();
    assert_eq!(scene.blocks.len(), 1);
    assert_eq!(
        scene.get("a").unwrap().volume,
        box_vol(0.0, 0.0, 0.0, 2.0, 2.0, 2.0)
    );
}

#[test]
fn move_vertices_command_rehulls() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("c", box_vol(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)))
        .unwrap();
    let idx = scene
        .get("c")
        .unwrap()
        .volume
        .vertices
        .iter()
        .position(|&p| p == v(0.0, 0.0, 0.0))
        .unwrap() as u32;
    stack
        .execute(
            &mut scene,
            Box::new(MoveVertices::new("c", &[idx], v(-1.0, 0.0, 0.0))),
        )
        .unwrap();
    let vol = scene.get("c").unwrap().volume.volume();
    assert!(approx(vol, 4.0 / 3.0), "volume {vol}");
    stack.undo(&mut scene).unwrap();
    assert!(approx(scene.get("c").unwrap().volume.volume(), 1.0));
}

#[test]
fn clip_command_splits_and_undoes() {
    let mut scene = Scene::new();
    let mut stack = CommandStack::new();
    stack
        .execute(&mut scene, add("a", box_vol(0.0, 0.0, 0.0, 4.0, 4.0, 4.0)))
        .unwrap();
    let plane = ardor_blockout::Plane::from_normal_point(v(1.0, 0.0, 0.0), v(2.0, 0.0, 0.0));
    stack
        .execute(&mut scene, Box::new(ClipBlock::new("a", plane, -1)))
        .unwrap();
    assert_eq!(scene.blocks.len(), 2);
    assert_eq!(
        scene.get("a~lo").unwrap().volume,
        box_vol(0.0, 0.0, 0.0, 2.0, 4.0, 4.0)
    );
    assert_eq!(
        scene.get("a~hi").unwrap().volume,
        box_vol(2.0, 0.0, 0.0, 4.0, 4.0, 4.0)
    );
    stack.undo(&mut scene).unwrap();
    assert_eq!(scene.blocks.len(), 1);
}
