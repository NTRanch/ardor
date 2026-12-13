//! Format gates: byte-exact round-trips, hand-authored files, and the
//! standalone reader binary exercised as a separate process.

use ardor_blockout::format::{parse, serialize};
use ardor_blockout::vec3::Vec3;
use ardor_blockout::{Block, Collision, ConvexVolume, Scene};

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

const TETRA: &str = "\
ardor-blockout 1
block tet static 1 1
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

#[test]
fn roundtrip_bytes_are_identical() {
    let mut scene = Scene::new();
    let mut prism = ConvexVolume::from_prism(
        &[v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), v(0.0, 0.0, 2.0)],
        v(0.0, 3.0, 0.0),
    )
    .unwrap();
    prism.faces[0].material = 7;
    scene
        .add_block(Block {
            name: "prism".into(),
            volume: prism,
            collision: Collision::default(),
        })
        .unwrap();
    scene
        .add_block(Block {
            name: "room".into(),
            volume: ConvexVolume::from_box(v(-1.5, 0.0, 0.25), v(4.0, 2.5, 5.0)).unwrap(),
            collision: Collision {
                kind: ardor_blockout::CollisionKind::None,
                layer: 0,
                mask: 0,
            },
        })
        .unwrap();
    let text = serialize(&scene);
    let back = parse(&text).unwrap();
    assert_eq!(
        serialize(&back),
        text,
        "serialise -> parse -> serialise must be byte-identical"
    );
    assert_eq!(back.blocks.len(), 2);
    let room = back.get("room").unwrap();
    assert!((room.volume.volume() - 5.5 * 2.5 * 4.75).abs() < 1e-9);
}

#[test]
fn hand_authored_tetrahedron_parses() {
    // The FORMAT.md worked example: volume 8/6 = 4/3.
    let scene = parse(TETRA).unwrap();
    assert_eq!(scene.blocks.len(), 1);
    let tet = scene.get("tet").unwrap();
    assert_eq!(tet.volume.vertices.len(), 4);
    assert_eq!(tet.volume.faces.len(), 4);
    assert!(
        (tet.volume.volume() - 4.0 / 3.0).abs() < 1e-9,
        "volume {}",
        tet.volume.volume()
    );
}

#[test]
fn comments_and_blank_lines_are_ignored() {
    let text = "\
# a leading comment
ardor-blockout 1

# the tetrahedron
block tet static 1 1
v 0 0 0
v 2 0 0
# a comment among vertices
v 0 2 0
v 0 0 2
f -1 0 2 1
f -1 0 1 3
f -1 0 3 2
f -1 1 2 3
end

# trailing comment
";
    let scene = parse(text).unwrap();
    assert_eq!(scene.blocks.len(), 1);
}

#[test]
fn serialise_reaches_a_fixed_point() {
    // A hand-authored file whose vertices are listed in non-canonical
    // order: after one serialise/parse pass the bytes are stable.
    let text = "\
ardor-blockout 1
block b static 1 1
v 1 1 1
v 0 0 0
v 1 0 0
v 0 1 0
v 0 0 1
v 1 0 1
v 0 1 1
v 1 1 0
f -1 1 2 5 4
f -1 3 6 0 7
f -1 1 3 7 2
f -1 4 5 0 6
f -1 1 4 6 3
f -1 2 7 0 5
end
";
    let scene = parse(text).unwrap();
    let s1 = serialize(&scene);
    let scene2 = parse(&s1).unwrap();
    let s2 = serialize(&scene2);
    assert_eq!(s1, s2);
    assert!((scene.get("b").unwrap().volume.volume() - 1.0).abs() < 1e-9);
}

#[test]
fn reader_binary_reports_and_refuses() {
    let path = std::env::temp_dir().join("ardor-blockout-reader-test.txt");
    std::fs::write(&path, TETRA).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_blockout-read"))
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("blocks: 1"), "stdout: {stdout}");
    assert!(
        stdout.contains("block tet collision=static"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("volume=1.333333"), "stdout: {stdout}");
    // A bad file is refused with exit code 2 and the named error.
    std::fs::write(&path, "ardor-blockout 9\n").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_blockout-read"))
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("unsupported format version"),
        "stderr: {stderr}"
    );
    let _ = std::fs::remove_file(&path);
}
