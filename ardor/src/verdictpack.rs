//! Verdict-pack assembly (MoonDeep lessons mapping M-7): compose
//! the group-11 media tools into the D-629 verdict-pack format —
//! a written SHOULD-be-seen statement, one section per item with
//! its verdict and measured basis, an honest FAIL exemplar beside
//! each failing item where one exists (never fabricated), a
//! one-sentence stakes line, and frames captioned with their
//! Rule-9 class. Generalized: no game, cast, or project names live
//! here; a pack is whatever its caller measures.
//!
//! The anti-fraud core: an item whose verdict comes from a
//! `verify` block has that verdict DERIVED from the clip_verify
//! outcome's `ok` flag. Asserting a verdict alongside a verify
//! block is refused — a caller cannot override a failing
//! verification with a claimed pass. All refusals happen before
//! anything is written.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::clipverify;
use crate::pngcodec::{decode_png_rgba, encode_png_rgba};
use crate::sheet::compose_caption;

#[derive(Debug, Clone)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone)]
pub struct VerifySpec {
    /// One of: freeze, bind, corpus.
    pub kind: String,
    pub paths: Vec<String>,
    pub claim: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PackItem {
    pub name: String,
    /// Judged frame for this item (PNG or JPEG).
    pub frame: String,
    /// Rule-9 class of the frame (fixture/construction/finished/...).
    pub frame_class: String,
    /// The measured basis for the verdict (instrument + values).
    pub basis: String,
    /// Asserted verdict ("pass"/"fail"); only for items WITHOUT a
    /// verify block. Refused when a verify block is present.
    pub verdict: Option<String>,
    pub verify: Option<VerifySpec>,
    /// Honest FAIL exemplar, when one exists. Never fabricated:
    /// a failing item without one says so in the pack.
    pub fail_frame: Option<String>,
    /// Decision-region crop applied to `frame` (PNG frames only).
    pub crop: Option<Crop>,
}

#[derive(Debug, Clone)]
pub struct PackRequest {
    pub title: String,
    pub should: String,
    pub stakes: String,
    pub out_dir: String,
    pub items: Vec<PackItem>,
}

#[derive(Debug)]
pub struct PackRefused(pub String);

fn refused(msg: impl Into<String>) -> PackRefused {
    PackRefused(msg.into())
}

/// One prepared frame: final bytes + the extension to write them
/// under. Preparation (read, decode, crop) happens entirely in
/// the validation phase so a refusal never leaves a half pack.
struct PreparedFrame {
    bytes: Vec<u8>,
    ext: String,
}

fn frame_ext(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" => Some(ext),
        _ => None,
    }
}

fn prepare_frame(
    path_str: &str,
    crop: &Option<Crop>,
    role: &str,
) -> Result<PreparedFrame, PackRefused> {
    let path = Path::new(path_str);
    let bytes = std::fs::read(path)
        .map_err(|e| refused(format!("{role} frame {} unreadable: {e}", path.display())))?;
    let ext = frame_ext(path)
        .ok_or_else(|| refused(format!("{role} frame {} must be PNG or JPEG", path.display())))?;
    let Some(crop) = crop else {
        return Ok(PreparedFrame { bytes, ext });
    };
    // Cropping needs decoded pixels: PNG only, said out loud.
    if !bytes.starts_with(b"\x89PNG") {
        return Err(refused(format!(
            "{role} frame {}: crop requires a PNG frame",
            path.display()
        )));
    }
    if crop.w == 0 || crop.h == 0 {
        return Err(refused(format!(
            "{role} frame {}: crop w/h must be >= 1",
            path.display()
        )));
    }
    let img = decode_png_rgba(&bytes)
        .map_err(|e| refused(format!("{role} frame {} cannot decode: {e}", path.display())))?;
    let x1 = crop
        .x
        .checked_add(crop.w)
        .ok_or_else(|| refused("crop overflows"))?;
    let y1 = crop
        .y
        .checked_add(crop.h)
        .ok_or_else(|| refused("crop overflows"))?;
    if x1 > img.width || y1 > img.height {
        return Err(refused(format!(
            "{role} frame {}: crop ({},{}) {}x{} exceeds frame {}x{}",
            path.display(),
            crop.x,
            crop.y,
            crop.w,
            crop.h,
            img.width,
            img.height
        )));
    }
    let mut out = Vec::with_capacity((crop.w * crop.h * 4) as usize);
    for y in crop.y..y1 {
        let row = ((y * img.width + crop.x) * 4) as usize;
        let len = (crop.w * 4) as usize;
        out.extend_from_slice(&img.rgba[row..row + len]);
    }
    Ok(PreparedFrame {
        bytes: encode_png_rgba(crop.w, crop.h, &out),
        ext: "png".to_string(),
    })
}

struct PreparedItem {
    name: String,
    verdict: String,
    basis: String,
    caption: String,
    frame: PreparedFrame,
    frame_name: String,
    fail: Option<(PreparedFrame, String)>,
    verify_note: Option<String>,
    verify_summary: Option<Value>,
    verify_kind: Option<String>,
}

/// Assemble the pack. Returns a summary Value; every refusal is
/// raised before the output directory is created.
pub fn build_pack(req: &PackRequest) -> Result<Value, PackRefused> {
    // ---------- validation + preparation (nothing written) ----------
    if req.title.trim().is_empty() {
        return Err(refused("title must not be empty"));
    }
    if req.should.trim().is_empty() {
        return Err(refused(
            "should must not be empty: a verdict pack without a SHOULD-be-seen statement carries no verdicts",
        ));
    }
    if req.stakes.trim().is_empty() {
        return Err(refused("stakes must not be empty"));
    }
    if req.items.is_empty() {
        return Err(refused("items must not be empty"));
    }
    if req.items.len() > 64 {
        return Err(refused("items exceeds the 64-item bound"));
    }

    let mut prepared: Vec<PreparedItem> = Vec::with_capacity(req.items.len());
    for (i, item) in req.items.iter().enumerate() {
        let n = i + 1;
        if item.name.trim().is_empty() {
            return Err(refused(format!("items[{i}]: name must not be empty")));
        }
        if item.frame_class.trim().is_empty() {
            return Err(refused(format!(
                "items[{i}] ({}): frame_class must not be empty (Rule 9)",
                item.name
            )));
        }
        if item.basis.trim().is_empty() {
            return Err(refused(format!(
                "items[{i}] ({}): basis must not be empty — a verdict names its measurement",
                item.name
            )));
        }
        // Verdict source: exactly one of asserted / verified.
        let (verdict, verify_note, verify_summary, verify_kind) =
            match (&item.verdict, &item.verify) {
                (Some(_), Some(_)) => {
                    return Err(refused(format!(
                        "items[{i}] ({}): verdict is derived from the verify block; do not also assert one",
                        item.name
                    )));
                }
                (Some(v), None) => {
                    let v = v.to_lowercase();
                    if v != "pass" && v != "fail" {
                        return Err(refused(format!(
                            "items[{i}] ({}): verdict must be \"pass\" or \"fail\"",
                            item.name
                        )));
                    }
                    (v, None, None, None)
                }
                (None, Some(spec)) => {
                    if spec.paths.is_empty() {
                        return Err(refused(format!(
                            "items[{i}] ({}): verify.paths must not be empty",
                            item.name
                        )));
                    }
                    let outcome = match spec.kind.as_str() {
                        "freeze" => clipverify::run_freeze(&spec.paths, spec.claim.as_deref()),
                        "bind" => clipverify::run_bind(&spec.paths),
                        "corpus" => clipverify::run_corpus(&spec.paths, spec.claim.as_deref()),
                        other => {
                            return Err(refused(format!(
                                "items[{i}] ({}): unknown verify kind \"{other}\" (freeze/bind/corpus)",
                                item.name
                            )));
                        }
                    };
                    let ok = outcome["ok"].as_bool().unwrap_or(false);
                    let summary = outcome["summary"].clone();
                    let note = format!(
                        "verify {}: ok={} (passed {}, mismatched {}, skipped {}, unreadable {})",
                        spec.kind,
                        ok,
                        summary["passed"].as_u64().unwrap_or(0),
                        summary["mismatched"].as_u64().unwrap_or(0),
                        summary["skipped"].as_u64().unwrap_or(0),
                        summary["unreadable"].as_u64().unwrap_or(0),
                    );
                    (
                        if ok { "pass" } else { "fail" }.to_string(),
                        Some(note),
                        Some(summary),
                        Some(spec.kind.clone()),
                    )
                }
                (None, None) => {
                    return Err(refused(format!(
                        "items[{i}] ({}): give a verdict or a verify block — an item without a verdict source is not a verdict",
                        item.name
                    )));
                }
            };

        let frame = prepare_frame(&item.frame, &item.crop, "item")?;
        let frame_name = format!("item-{n:02}-frame.{}", frame.ext);
        let fail = match &item.fail_frame {
            Some(f) => {
                let pf = prepare_frame(f, &None, "fail-exemplar")?;
                let name = format!("item-{n:02}-fail.{}", pf.ext);
                Some((pf, name))
            }
            None => None,
        };
        prepared.push(PreparedItem {
            name: item.name.clone(),
            verdict,
            basis: item.basis.clone(),
            caption: compose_caption(&item.name, &item.frame_class),
            frame,
            frame_name,
            fail,
            verify_note,
            verify_summary,
            verify_kind,
        });
    }

    // ---------- write ----------
    let out_dir = PathBuf::from(&req.out_dir);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| refused(format!("cannot create {}: {e}", out_dir.display())))?;
    let mut passed = 0u64;
    let mut failed = 0u64;
    let mut sections = String::new();
    let mut json_items: Vec<Value> = Vec::with_capacity(prepared.len());
    for (i, item) in prepared.iter().enumerate() {
        let n = i + 1;
        if item.verdict == "pass" {
            passed += 1;
        } else {
            failed += 1;
        }
        std::fs::write(out_dir.join(&item.frame_name), &item.frame.bytes)
            .map_err(|e| refused(format!("cannot write {}: {e}", item.frame_name)))?;
        if let Some((pf, name)) = &item.fail {
            std::fs::write(out_dir.join(name), &pf.bytes)
                .map_err(|e| refused(format!("cannot write {name}: {e}")))?;
        }
        sections.push_str(&format!(
            "## {n}. {} — {}\n\n",
            item.name,
            item.verdict.to_uppercase()
        ));
        sections.push_str(&format!("Basis: {}\n\n", item.basis));
        if let Some(note) = &item.verify_note {
            sections.push_str(&format!("{note}\n\n"));
        }
        sections.push_str(&format!("![{}]({})\n\n", item.caption, item.frame_name));
        sections.push_str(&format!("Caption: {}\n\n", item.caption));
        if item.verdict == "fail" {
            match &item.fail {
                Some((_, name)) => {
                    sections.push_str(&format!("FAIL exemplar: ![]({name})\n\n"));
                }
                None => {
                    sections.push_str("FAIL exemplar: none supplied (never fabricated).\n\n");
                }
            }
        }
        json_items.push(json!({
            "name": item.name,
            "verdict": item.verdict,
            "basis": item.basis,
            "frame": item.frame_name,
            "fail_frame": item.fail.as_ref().map(|(_, name)| name.clone()),
            "verify": item.verify_kind.as_ref().map(|kind| json!({
                "kind": kind,
                "summary": item.verify_summary,
            })),
        }));
    }
    let mut full = String::new();
    full.push_str(&format!("# {}\n\n", req.title.trim()));
    full.push_str(&format!("**SHOULD:** {}\n\n", req.should.trim()));
    full.push_str(&format!("**Stakes:** {}\n\n", req.stakes.trim()));
    full.push_str(&format!(
        "**Verdict:** {passed} pass / {failed} fail of {} items\n\n",
        prepared.len()
    ));
    full.push_str(&sections);
    std::fs::write(out_dir.join("PACK.md"), &full)
        .map_err(|e| refused(format!("cannot write PACK.md: {e}")))?;
    let verdicts = json!({
        "title": req.title.trim(),
        "should": req.should.trim(),
        "stakes": req.stakes.trim(),
        "passed": passed,
        "failed": failed,
        "items": json_items,
    });
    std::fs::write(
        out_dir.join("verdict.json"),
        serde_json::to_string_pretty(&verdicts).expect("verdict json"),
    )
    .map_err(|e| refused(format!("cannot write verdict.json: {e}")))?;
    Ok(json!({
        "pack": out_dir.join("PACK.md").display().to_string(),
        "verdicts": out_dir.join("verdict.json").display().to_string(),
        "items": prepared.len(),
        "passed": passed,
        "failed": failed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_PNG: &[u8] = include_bytes!("../tests/fixtures/tiny_rgba2x2.png");
    const CLIP: &str = include_str!("../tests/fixtures/frozen_clip.json");

    fn tempdir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ardor-verdictpack-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("tempdir");
        dir
    }

    fn write_frame(dir: &Path) -> String {
        let p = dir.join("frame.png");
        std::fs::write(&p, TINY_PNG).expect("frame");
        p.display().to_string()
    }

    fn write_clip(dir: &Path) -> String {
        let p = dir.join("clip.json");
        std::fs::write(&p, CLIP).expect("clip");
        p.display().to_string()
    }

    fn base_item(frame: String) -> PackItem {
        PackItem {
            name: "widget alignment".to_string(),
            frame,
            frame_class: "finished".to_string(),
            basis: "probe: centroid offset 0.3 mm, band gate 1.0 mm".to_string(),
            verdict: Some("pass".to_string()),
            verify: None,
            fail_frame: None,
            crop: None,
        }
    }

    fn request(dir: &Path, items: Vec<PackItem>) -> PackRequest {
        PackRequest {
            title: "Widget verdict pack".to_string(),
            should: "The widget sits centred on its mount in every frame.".to_string(),
            stakes: "A decentred widget fails the Step-0 identity gate.".to_string(),
            out_dir: dir.join("pack").display().to_string(),
            items,
        }
    }

    #[test]
    fn pack_assembles_with_asserted_and_verified_items() {
        let dir = tempdir("assemble");
        let frame = write_frame(&dir);
        let clip = write_clip(&dir);
        let mut verified = base_item(frame.clone());
        verified.name = "freeze integrity".to_string();
        verified.verdict = None;
        verified.basis = "clip_verify_freeze over the frozen clip".to_string();
        verified.verify = Some(VerifySpec {
            kind: "freeze".to_string(),
            paths: vec![clip],
            claim: None,
        });
        let out = build_pack(&request(&dir, vec![base_item(frame.clone()), verified]))
            .expect("pack builds");
        assert_eq!(out["passed"], 2);
        assert_eq!(out["failed"], 0);
        let pack_dir = dir.join("pack");
        let md = std::fs::read_to_string(pack_dir.join("PACK.md")).expect("PACK.md");
        assert!(md.contains("**SHOULD:** The widget sits centred"));
        assert!(md.contains("**Stakes:** A decentred widget"));
        assert!(
            md.contains("widget alignment - finished"),
            "Rule-9 caption: {md}"
        );
        assert!(md.contains("verify freeze: ok=true"));
        // Frame copied byte-identical (no crop requested).
        assert_eq!(
            std::fs::read(pack_dir.join("item-01-frame.png")).expect("copied frame"),
            TINY_PNG
        );
        let verdicts: Value =
            serde_json::from_str(&std::fs::read_to_string(pack_dir.join("verdict.json")).unwrap())
                .unwrap();
        assert_eq!(verdicts["items"][1]["verify"]["kind"], "freeze");
    }

    #[test]
    fn fail_item_without_exemplar_says_so() {
        let dir = tempdir("noexemplar");
        let frame = write_frame(&dir);
        let mut item = base_item(frame);
        item.verdict = Some("fail".to_string());
        build_pack(&request(&dir, vec![item])).expect("pack builds");
        let md = std::fs::read_to_string(dir.join("pack/PACK.md")).unwrap();
        assert!(md.contains("FAIL exemplar: none supplied (never fabricated)."));
    }

    #[test]
    fn fail_item_with_exemplar_copies_it() {
        let dir = tempdir("exemplar");
        let frame = write_frame(&dir);
        let mut item = base_item(frame.clone());
        item.verdict = Some("fail".to_string());
        item.fail_frame = Some(frame);
        build_pack(&request(&dir, vec![item])).expect("pack builds");
        assert!(dir.join("pack/item-01-fail.png").exists());
        let md = std::fs::read_to_string(dir.join("pack/PACK.md")).unwrap();
        assert!(md.contains("FAIL exemplar: ![](item-01-fail.png)"));
    }

    #[test]
    fn crop_produces_cropped_png() {
        let dir = tempdir("crop");
        let frame = write_frame(&dir);
        let mut item = base_item(frame);
        item.crop = Some(Crop {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
        });
        build_pack(&request(&dir, vec![item])).expect("pack builds");
        let bytes = std::fs::read(dir.join("pack/item-01-frame.png")).unwrap();
        let decoded = decode_png_rgba(&bytes).expect("cropped png decodes");
        assert_eq!((decoded.width, decoded.height), (1, 1));
    }

    #[test]
    fn empty_should_refused_and_writes_nothing() {
        let dir = tempdir("should");
        let frame = write_frame(&dir);
        let mut req = request(&dir, vec![base_item(frame)]);
        req.should = "  ".to_string();
        let err = build_pack(&req).expect_err("must refuse");
        assert!(err.0.contains("SHOULD"), "{}", err.0);
        assert!(!dir.join("pack").exists(), "nothing written on refusal");
    }

    #[test]
    fn asserted_verdict_beside_verify_refused() {
        let dir = tempdir("both");
        let frame = write_frame(&dir);
        let clip = write_clip(&dir);
        let mut item = base_item(frame);
        item.verify = Some(VerifySpec {
            kind: "freeze".to_string(),
            paths: vec![clip],
            claim: None,
        });
        let err = build_pack(&request(&dir, vec![item])).expect_err("must refuse");
        assert!(err.0.contains("derived"), "{}", err.0);
        assert!(!dir.join("pack").exists());
    }

    #[test]
    fn missing_frame_refused_and_writes_nothing() {
        let dir = tempdir("missing");
        let item = base_item("/nonexistent/frame.png".to_string());
        let err = build_pack(&request(&dir, vec![item])).expect_err("must refuse");
        assert!(err.0.contains("unreadable"), "{}", err.0);
        assert!(!dir.join("pack").exists());
    }

    #[test]
    fn verify_claim_mismatch_derives_fail() {
        // Adversarial composition control: the verify outcome, not
        // the caller, decides — a wrong freeze claim yields FAIL.
        let dir = tempdir("derivefail");
        let frame = write_frame(&dir);
        let clip = write_clip(&dir);
        let mut item = base_item(frame);
        item.verdict = None;
        item.verify = Some(VerifySpec {
            kind: "freeze".to_string(),
            paths: vec![clip],
            claim: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            ),
        });
        let out = build_pack(&request(&dir, vec![item])).expect("pack builds");
        assert_eq!(out["failed"], 1);
        assert_eq!(out["passed"], 0);
    }

    #[test]
    fn crop_out_of_bounds_refused() {
        let dir = tempdir("cropbounds");
        let frame = write_frame(&dir);
        let mut item = base_item(frame);
        item.crop = Some(Crop {
            x: 1,
            y: 1,
            w: 5,
            h: 5,
        });
        let err = build_pack(&request(&dir, vec![item])).expect_err("must refuse");
        assert!(err.0.contains("exceeds"), "{}", err.0);
        assert!(!dir.join("pack").exists());
    }
}
