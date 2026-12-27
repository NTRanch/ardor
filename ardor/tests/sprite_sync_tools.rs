//! Dispatch-level tests for the sprite pipeline sync suite
//! (group 25): half validation (the full export → register →
//! revise → re-sync loop on a fixture set, byte-exact no-ops),
//! half adversarial (a corrupted sheet refused before any
//! write, a differing revision refused at register, an
//! unregistered resync, a path-shaped set id refused as
//! params — never a pass, never a panic).

use std::path::{Path, PathBuf};

use ardor::loc::sha256_bytes;
use ardor::store::Store;
use ardor::tools::{ToolFailure, dispatch};
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-spritesync-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(dir: &Path) -> Store {
    Store::open(dir).unwrap()
}

fn call(store: &mut Store, tool: &str, args: Value) -> Result<Value, ToolFailure> {
    dispatch(store, tool, &args)
}

/// ToolFailure has no Debug impl; unwrap by hand (the
/// check_tools pattern).
fn ok(r: Result<Value, ToolFailure>) -> Value {
    match r {
        Ok(v) => v,
        Err(e) => panic!("tool failed [{}]: {}", e.code, e.message),
    }
}

fn err(r: Result<Value, ToolFailure>) -> ToolFailure {
    match r {
        Ok(v) => panic!("tool unexpectedly succeeded: {v}"),
        Err(e) => e,
    }
}

/// A 64x64 sheet PNG whose pixels depend on `variant`, so a
/// revision hashes differently from the original.
fn write_sheet(dir: &Path, name: &str, variant: u8) -> String {
    let mut img = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
    for y in 0..64u32 {
        for x in 0..64u32 {
            let ink = ((x / 32) + (y / 32)) % 2 == 0;
            if ink {
                img.put_pixel(x, y, Rgba([variant, x as u8, y as u8, 255]));
            }
        }
    }
    let path = dir.join(name);
    img.save(&path).unwrap();
    ardor::loc::sha256_file(&path).unwrap()
}

/// Write a complete fixture set (sheet + manifest + frozen
/// spec) in the assembler's forms: 2x2 grid of 32x32 cells,
/// one role ("worker"), two states ("idle", "walk").
/// `frame_variant` changes one frame's recorded hash, the way
/// a re-assembly of revised frames would.
fn write_set(dir: &Path, sheet_name: &str, variant: u8, frame_variant: u8) {
    std::fs::create_dir_all(dir).unwrap();
    let spec = json!({
        "schema": "pixel-sprite-spec/1",
        "spec_id": "workers-set",
        "loops": [
            {"name": "idle", "frames": 2, "fps": 8, "loop": true},
            {"name": "walk", "frames": 2, "fps": 10, "loop": true}
        ]
    });
    let spec_text = serde_json::to_string_pretty(&spec).unwrap();
    std::fs::write(dir.join("workers.spec.json"), &spec_text).unwrap();
    let spec_sha = sha256_bytes(spec_text.as_bytes());

    let sheet_sha = write_sheet(dir, sheet_name, variant);
    let frame = |id: &str, state: &str, index: u64, cx: u64, cy: u64, fv: u8| {
        json!({
            "id": id,
            "role": "worker",
            "state": state,
            "index": index,
            "cell_x": cx,
            "cell_y": cy,
            "origin_px": [cx * 32, cy * 32],
            "sha256": sha256_bytes(format!("frame-bytes-{id}-{fv}").as_bytes()),
        })
    };
    let manifest = json!({
        "spec_id": "workers-set",
        "spec_sha256": spec_sha,
        "sheet": {"file": sheet_name, "width": 64, "height": 64, "sha256": sheet_sha},
        "cell": {"width": 32, "height": 32},
        "grid": {"columns": 2, "rows": 2},
        "padding_px": 0,
        "frames": [
            frame("f0", "idle", 0, 0, 0, frame_variant),
            frame("f1", "idle", 1, 1, 0, frame_variant),
            frame("f2", "walk", 0, 0, 1, frame_variant),
            frame("f3", "walk", 1, 1, 1, frame_variant)
        ],
        "colour_set_digest": "fixture-digest"
    });
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

// ---------- validation half ----------

#[test]
fn export_register_revise_resync_end_to_end() {
    let root = scratch("e2e");
    let mut st = store(&root.join("store"));
    let src = root.join("set-v1");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    write_set(&src, "sheet.png", 0, 0);

    // Readiness: ready, animations derived and spec-joined.
    let check = ok(call(
        &mut st,
        "sprite_set_check",
        json!({"source_dir": src.to_string_lossy()}),
    ));
    assert_eq!(check["ready"], json!(true));
    assert_eq!(check["set_id"], json!("workers-set"));
    assert_eq!(check["failures"], json!([]));
    let anims = check["animations"].as_array().unwrap();
    assert_eq!(anims.len(), 2);
    assert_eq!(anims[0]["name"], json!("idle"));
    assert_eq!(anims[0]["frames"], json!(2));
    assert_eq!(anims[0]["fps"], json!(8));
    assert_eq!(anims[0]["loop"], json!(true));
    assert_eq!(anims[1]["name"], json!("walk"));
    assert_eq!(anims[1]["fps"], json!(10));

    // Register: the project holds exactly the set, hash-equal.
    let reg = ok(call(
        &mut st,
        "sprite_set_register",
        json!({
            "project_dir": project.to_string_lossy(),
            "source_dir": src.to_string_lossy()
        }),
    ));
    assert_eq!(reg["status"], json!("registered"));
    let dest = project.join("sprites").join("workers-set");
    assert_eq!(
        std::fs::read(dest.join("sheet.png")).unwrap(),
        std::fs::read(src.join("sheet.png")).unwrap()
    );
    assert_eq!(
        std::fs::read(dest.join("manifest.json")).unwrap(),
        std::fs::read(src.join("manifest.json")).unwrap()
    );
    let registry = read_json(&project.join("sprites").join("registry.json"));
    assert_eq!(registry["format"], json!("ardor-sprite-registry/1"));
    let entry = &registry["sets"]["workers-set"];
    assert_eq!(entry["spec_id"], json!("workers-set"));
    assert_eq!(entry["frames"].as_array().unwrap().len(), 4);
    assert_eq!(
        entry["sheet"]["sha256"],
        json!(ardor::loc::sha256_file(&src.join("sheet.png")).unwrap())
    );

    // Register again: a byte-exact no-op.
    let registry_bytes = std::fs::read(project.join("sprites").join("registry.json")).unwrap();
    let sheet_bytes = std::fs::read(dest.join("sheet.png")).unwrap();
    let reg2 = ok(call(
        &mut st,
        "sprite_set_register",
        json!({
            "project_dir": project.to_string_lossy(),
            "source_dir": src.to_string_lossy()
        }),
    ));
    assert_eq!(reg2["status"], json!("unchanged"));
    assert_eq!(
        std::fs::read(project.join("sprites").join("registry.json")).unwrap(),
        registry_bytes
    );
    assert_eq!(std::fs::read(dest.join("sheet.png")).unwrap(), sheet_bytes);

    // Revise the source: new pixels, a renamed sheet, one
    // frame's hash changed. Re-sync lands exactly the revision.
    write_set(&src, "sheet-v2.png", 7, 1);
    let sync = ok(call(
        &mut st,
        "sprite_set_resync",
        json!({
            "project_dir": project.to_string_lossy(),
            "set_id": "workers-set"
        }),
    ));
    assert_eq!(sync["status"], json!("updated"));
    let copied = sync["copied"].as_array().unwrap();
    assert!(copied.contains(&json!("sheet-v2.png")), "copied: {copied:?}");
    assert!(copied.contains(&json!("manifest.json")), "copied: {copied:?}");
    assert_eq!(sync["removed"], json!(["sheet.png"]));
    assert!(dest.join("sheet-v2.png").exists());
    assert!(!dest.join("sheet.png").exists(), "stale sheet must be gone");
    assert_eq!(
        std::fs::read(dest.join("sheet-v2.png")).unwrap(),
        std::fs::read(src.join("sheet-v2.png")).unwrap()
    );
    assert_eq!(
        std::fs::read(dest.join("manifest.json")).unwrap(),
        std::fs::read(src.join("manifest.json")).unwrap()
    );
    let registry = read_json(&project.join("sprites").join("registry.json"));
    assert_eq!(
        registry["sets"]["workers-set"]["sheet"]["file"],
        json!("sheet-v2.png")
    );

    // Re-sync with no revision: a byte-exact no-op.
    let registry_bytes = std::fs::read(project.join("sprites").join("registry.json")).unwrap();
    let sheet_bytes = std::fs::read(dest.join("sheet-v2.png")).unwrap();
    let sync2 = ok(call(
        &mut st,
        "sprite_set_resync",
        json!({
            "project_dir": project.to_string_lossy(),
            "set_id": "workers-set"
        }),
    ));
    assert_eq!(sync2["status"], json!("unchanged"));
    assert_eq!(sync2["copied"], json!([]));
    assert_eq!(sync2["removed"], json!([]));
    assert_eq!(
        std::fs::read(project.join("sprites").join("registry.json")).unwrap(),
        registry_bytes
    );
    assert_eq!(
        std::fs::read(dest.join("sheet-v2.png")).unwrap(),
        sheet_bytes
    );
}

// ---------- adversarial half ----------

#[test]
fn corrupt_sheet_is_refused_before_any_write() {
    let root = scratch("corrupt");
    let mut st = store(&root.join("store"));
    let src = root.join("set");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    write_set(&src, "sheet.png", 0, 0);

    // Flip a byte in the sheet after the manifest was written.
    let sheet_path = src.join("sheet.png");
    let mut bytes = std::fs::read(&sheet_path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xFF;
    std::fs::write(&sheet_path, &bytes).unwrap();

    let check = ok(call(
        &mut st,
        "sprite_set_check",
        json!({"source_dir": src.to_string_lossy()}),
    ));
    assert_eq!(check["ready"], json!(false));
    let failures = check["failures"].as_array().unwrap();
    assert!(
        failures.iter().any(|f| f.as_str().unwrap().contains("hashes to")),
        "failures must name the hash mismatch: {failures:?}"
    );

    let e = err(call(
        &mut st,
        "sprite_set_register",
        json!({
            "project_dir": project.to_string_lossy(),
            "source_dir": src.to_string_lossy()
        }),
    ));
    assert!(!e.is_params);
    assert_eq!(e.code, "sprite_set_not_ready");
    assert!(
        !project.join("sprites").exists(),
        "a refused register writes nothing"
    );
}

#[test]
fn differing_revision_is_refused_at_register() {
    let root = scratch("reregister");
    let mut st = store(&root.join("store"));
    let src1 = root.join("set-v1");
    let src2 = root.join("set-v2");
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    write_set(&src1, "sheet.png", 0, 0);
    write_set(&src2, "sheet.png", 9, 0);

    ok(call(
        &mut st,
        "sprite_set_register",
        json!({
            "project_dir": project.to_string_lossy(),
            "source_dir": src1.to_string_lossy()
        }),
    ));
    let e = err(call(
        &mut st,
        "sprite_set_register",
        json!({
            "project_dir": project.to_string_lossy(),
            "source_dir": src2.to_string_lossy()
        }),
    ));
    assert_eq!(e.code, "sprite_set_already_registered");
    assert!(e.message.contains("sprite_set_resync"));
}

#[test]
fn resync_refusals_are_named() {
    let root = scratch("refusals");
    let mut st = store(&root.join("store"));
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();

    let e = err(call(
        &mut st,
        "sprite_set_resync",
        json!({
            "project_dir": project.to_string_lossy(),
            "set_id": "workers-set"
        }),
    ));
    assert_eq!(e.code, "sprite_set_not_registered");

    let e = err(call(
        &mut st,
        "sprite_set_resync",
        json!({
            "project_dir": project.to_string_lossy(),
            "set_id": "../evil"
        }),
    ));
    assert!(e.is_params, "a path-shaped set id is a params refusal");

    let e = err(call(
        &mut st,
        "sprite_set_check",
        json!({"source_dir": root.to_string_lossy(), "bogus": 1}),
    ));
    assert!(e.is_params, "the contract gate refuses unknown keys");
}
