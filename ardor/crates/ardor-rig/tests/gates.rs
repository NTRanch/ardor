//! SPEC §6 gates for ardor-rig, half validation / half
//! adversarial.
//!
//! The specimen is a PLANTED synthetic layer set with known
//! geometry, drawn programmatically as pixels in memory (the
//! same shapes the fixture PNGs on the MCP side carry):
//! canvas 200x200; face ellipse-ish plate x 40..160, y 30..170;
//! eye_L box x 105..135, y 75..95; eye_R box x 65..95, y 75..95
//! (character's left at positive x, per the side convention);
//! iris boxes 10x10 centred in the eyes; mouth box x 88..112,
//! y 125..140 with a dark interior rect x 94..106, y 130..136;
//! hair_front band across the top of the face; body below.

use ardor_rig::measure::Layer;
use ardor_rig::model::*;
use ardor_rig::png::RgbaImage;
use ardor_rig::{check_layers, measure_layers, probe, render_pose, rig_layers, validate};
use std::collections::BTreeMap;

const W: u32 = 200;
const H: u32 = 200;

fn blank() -> RgbaImage {
    RgbaImage {
        width: W,
        height: H,
        rgba: vec![0; (W * H * 4) as usize],
    }
}

fn fill(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, rgba: [u8; 4]) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = ((y * W + x) * 4) as usize;
            img.rgba[i..i + 4].copy_from_slice(&rgba);
        }
    }
}

fn layer(role: &str, img: RgbaImage) -> Layer {
    Layer {
        role: role.to_string(),
        image: img,
    }
}

/// The planted specimen.
fn specimen() -> Vec<Layer> {
    let mut face = blank();
    fill(&mut face, 40, 30, 160, 170, [240, 210, 180, 255]);
    let mut eye_l = blank();
    fill(&mut eye_l, 105, 75, 135, 95, [255, 255, 255, 255]);
    let mut eye_r = blank();
    fill(&mut eye_r, 65, 75, 95, 95, [255, 255, 255, 255]);
    let mut iris_l = blank();
    fill(&mut iris_l, 115, 80, 125, 90, [40, 80, 200, 255]);
    let mut iris_r = blank();
    fill(&mut iris_r, 75, 80, 85, 90, [40, 80, 200, 255]);
    let mut mouth = blank();
    fill(&mut mouth, 88, 125, 112, 140, [200, 90, 90, 255]);
    fill(&mut mouth, 94, 130, 106, 136, [30, 10, 10, 255]);
    let mut hair = blank();
    fill(&mut hair, 40, 20, 160, 45, [90, 60, 140, 255]);
    let mut body = blank();
    fill(&mut body, 60, 165, 140, 199, [70, 110, 180, 255]);
    vec![
        layer("face", face),
        layer("eye_L", eye_l),
        layer("eye_R", eye_r),
        layer("iris_L", iris_l),
        layer("iris_R", iris_r),
        layer("mouth", mouth),
        layer("hair_front", hair),
        layer("body", body),
    ]
}

fn measure_of<'a>(report: &'a ardor_rig::MeasureReport, role: &str) -> &'a ardor_rig::measure::LayerMeasure {
    report.layers.iter().find(|m| m.role == role).unwrap()
}

// ---------- validation half ----------

#[test]
fn planted_measurements_are_exact() {
    let report = measure_layers(&specimen());
    let face = measure_of(&report, "face").bbox.unwrap();
    assert_eq!((face.x, face.y, face.width, face.height), (40, 30, 121, 141));
    let eye_l = measure_of(&report, "eye_L").bbox.unwrap();
    assert_eq!((eye_l.x, eye_l.y, eye_l.width, eye_l.height), (105, 75, 31, 21));
    // Head half-width at the eye row: the face spans 40..=160
    // across the whole band, so half = 121/2.
    let head = report.head.as_ref().unwrap();
    assert_eq!(head.half_width_at_eye_row, 60.5);
    assert_eq!(head.centre_x, 100.5);
    // Mouth dark interior: 13 wide, 7 tall, runs exact.
    let mouth = report.mouth.as_ref().unwrap();
    assert_eq!(mouth.dark_run_width, 13);
    assert_eq!(mouth.dark_run_height, 7);
    assert_eq!(mouth.dark_pixels, 13 * 7);
    let dark = mouth.dark_bbox.unwrap();
    assert_eq!((dark.x, dark.y, dark.width, dark.height), (94, 130, 13, 7));
    // Iris fit: 11x11 inside 31x21 — no findings.
    assert!(report.iris_findings.is_empty(), "{:?}", report.iris_findings);
    // Turn fits: eye_L centroid x = 120 -> (120-100.5)/60.5.
    let fit = report.turn_fits.iter().find(|f| f.role == "eye_L").unwrap();
    assert!((fit.measured_fraction - 19.5 / 60.5).abs() < 1e-9);
    assert!(!fit.clamped);
}

#[test]
fn layers_rig_validate_render_end_to_end() {
    let (model, _) = rig_layers("specimen", &specimen()).unwrap();
    validate(&model).unwrap();
    assert_eq!(model.format, "estate-rig/1");
    assert_eq!(
        model.generator.as_ref().unwrap().tool,
        format!("ardor-rig@{}", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(model.expressions.len(), 11);
    assert_eq!(model.motions.len(), 10);
    assert_eq!(model.loops.len(), 3);

    let rest = render_pose(&model, &BTreeMap::new()).unwrap();
    let drawn = |f: &RgbaImage| f.rgba.iter().skip(3).step_by(4).filter(|&&a| a > 0).count();
    assert!(drawn(&rest) > 10_000, "rest pose draws the character");

    let mut blink = BTreeMap::new();
    blink.insert("ParamEyeLOpen".to_string(), 0.0);
    blink.insert("ParamEyeROpen".to_string(), 0.0);
    let blinked = render_pose(&model, &blink).unwrap();
    assert_ne!(rest.rgba, blinked.rgba, "blink changes the frame");
    // The fold, measured where it acts: near-white eye pixels
    // inside the eye boxes (the face plate beneath keeps the
    // total drawn count, so the fold is read on the whites).
    let whites = |f: &RgbaImage| -> usize {
        let mut n = 0;
        for y in 75..=95 {
            for x in 65..=135 {
                let [r, g, b, a] = f.pixel(x, y);
                if a > 0 && r > 240 && g > 240 && b > 240 {
                    n += 1;
                }
            }
        }
        n
    };
    assert!(whites(&rest) > 1000, "rest eyes are white: {}", whites(&rest));
    assert!(
        whites(&blinked) < whites(&rest) / 4,
        "blink folds the eye whites away: {} vs {}",
        whites(&blinked),
        whites(&rest)
    );

    let mut open = BTreeMap::new();
    open.insert("ParamMouthOpenY".to_string(), 1.0);
    let opened = render_pose(&model, &open).unwrap();
    assert_ne!(rest.rgba, opened.rgba, "mouth open changes the frame");

    let mut turn = BTreeMap::new();
    turn.insert("ParamAngleX".to_string(), 30.0);
    let turned = render_pose(&model, &turn).unwrap();
    assert_ne!(rest.rgba, turned.rgba, "head turn changes the frame");

    // Re-render is byte-stable.
    let rest2 = render_pose(&model, &BTreeMap::new()).unwrap();
    assert_eq!(rest.rgba, rest2.rgba);
}

#[test]
fn double_run_is_byte_identical() {
    let (a, _) = rig_layers("specimen", &specimen()).unwrap();
    let (b, _) = rig_layers("specimen", &specimen()).unwrap();
    assert_eq!(a.to_json(), b.to_json());
}

#[test]
fn round_trip_is_byte_identical() {
    let (model, _) = rig_layers("specimen", &specimen()).unwrap();
    let text = model.to_json();
    let back = Model::from_json(&text).unwrap();
    assert_eq!(back.to_json(), text);
    validate(&back).unwrap();
}

#[test]
fn probe_renders_and_reports() {
    let (model, _) = rig_layers("specimen", &specimen()).unwrap();
    let report = probe(&model).unwrap();
    assert!(report.rest_draws);
    assert_eq!(report.poses_rendered, 1 + model.parameters.len() * 2);
    // The eyelid fold collapses triangles at EyeOpen=0 — the
    // probe names degenerate triangles there; nothing may be
    // reported out of canvas.
    assert!(
        report
            .findings
            .iter()
            .all(|f| !f.contains("out of canvas")),
        "{:?}",
        report.findings
    );
}

// ---------- adversarial half ----------

fn valid_model() -> Model {
    rig_layers("specimen", &specimen()).unwrap().0
}

fn refused(model: &Model) -> String {
    validate(model).expect_err("must refuse")
}

#[test]
fn planted_bad_rigs_refuse_by_name() {
    // Undeclared parameter in a binding.
    let mut m = valid_model();
    m.parts[0].bindings.push(Binding {
        parameter: "ParamNope".to_string(),
        channel: Channel::Rotate,
        from: 0.0,
        to: 1.0,
    });
    assert!(refused(&m).contains("parts[0].bindings"), "{}", refused(&m));

    // Keyform value out of the parameter's range.
    let mut m = valid_model();
    let eye = m.parts.iter_mut().find(|p| p.id == "eye_L").unwrap();
    eye.warps[0].keyforms[1].value = 2.0;
    let e = refused(&m);
    assert!(e.contains("outside the parameter's range"), "{e}");

    // Warp grid written bottom-row-first.
    let mut m = valid_model();
    let warp = m.deformers.iter_mut().find(|d| d.id == "faceWarp").unwrap();
    let grid = warp.grid.as_mut().unwrap();
    let cols = (grid.cols + 1) as usize;
    let mut rows: Vec<Vec<f64>> = grid.points.chunks(cols * 2).map(|c| c.to_vec()).collect();
    rows.reverse();
    grid.points = rows.concat();
    let e = refused(&m);
    assert!(e.contains("bottom-row-first"), "{e}");

    // Warp-under-warp: a second warp deformer parented on the
    // first.
    let mut m = valid_model();
    let mut second = m.deformers.iter().find(|d| d.id == "faceWarp").unwrap().clone();
    second.id = "faceWarp2".to_string();
    second.parent = Some("faceWarp".to_string());
    m.deformers.push(second);
    let e = refused(&m);
    assert!(e.contains("warp-under-warp"), "{e}");

    // Clipped mask without a mesh.
    let mut m = valid_model();
    m.parts.push(Part {
        id: "plain".to_string(),
        color: [1.0, 1.0, 1.0, 1.0],
        width: 10.0,
        height: 10.0,
        transform: Transform {
            x: 0.0,
            y: 0.0,
            rotation: None,
            scale_x: None,
            scale_y: None,
            opacity: None,
        },
        order: 99,
        bindings: Vec::new(),
        texture: None,
        deformer: None,
        mesh: None,
        warps: Vec::new(),
        warp2d: None,
        warps2d: Vec::new(),
        clip: None,
        occlusion: None,
    });
    let iris = m.parts.iter_mut().find(|p| p.id == "iris_L").unwrap();
    iris.clip = Some(Clip {
        masks: vec!["plain".to_string()],
    });
    let e = refused(&m);
    assert!(e.contains("carries no mesh"), "{e}");

    // Physics input == output.
    let mut m = valid_model();
    m.physics[0].input.as_mut().unwrap().parameter = "ParamHairSwayX".to_string();
    let e = refused(&m);
    assert!(e.contains("equals the output parameter"), "{e}");

    // Wrong format marker.
    let mut m = valid_model();
    m.format = "iki/1".to_string();
    let e = refused(&m);
    assert!(e.contains("format must be"), "{e}");
}

#[test]
fn adversarial_layer_sets_refuse_by_name() {
    // Empty layer set.
    assert!(check_layers(&[]).unwrap_err().contains("empty layer set"));
    // Missing required role.
    let mut set = specimen();
    set.retain(|l| l.role != "face");
    assert!(check_layers(&set).unwrap_err().contains("missing required role 'face'"));
    // Partial lip set.
    let mut set = specimen();
    set.retain(|l| l.role != "mouth");
    set.push(layer("lip_upper", blank_filled()));
    let e = check_layers(&set).unwrap_err();
    assert!(e.contains("partial lip set"), "{e}");
    // Mixed mouth + lip set.
    let mut set = specimen();
    set.push(layer("mouth_inner", blank_filled()));
    set.push(layer("lip_lower", blank_filled()));
    set.push(layer("lip_upper", blank_filled()));
    let e = check_layers(&set).unwrap_err();
    assert!(e.contains("must not be mixed"), "{e}");
    // Zero-alpha layer.
    let mut set = specimen();
    set.push(Layer {
        role: "nose".to_string(),
        image: blank(),
    });
    let e = check_layers(&set).unwrap_err();
    assert!(e.contains("zero-alpha"), "{e}");
    // Size mismatch.
    let mut set = specimen();
    set.push(Layer {
        role: "nose".to_string(),
        image: RgbaImage {
            width: 10,
            height: 10,
            rgba: vec![255; 400],
        },
    });
    let e = check_layers(&set).unwrap_err();
    assert!(e.contains("expected 200x200"), "{e}");
    // Malformed JSON + corrupt texture marker.
    assert!(Model::from_json("{nope").unwrap_err().contains("malformed JSON"));
    let mut m = valid_model();
    m.textures[0].source = "https://example.invalid/atlas.png".to_string();
    assert!(refused(&m).contains("data:image/"));
}

fn blank_filled() -> RgbaImage {
    let mut img = blank();
    fill(&mut img, 90, 128, 110, 138, [200, 90, 90, 255]);
    img
}
