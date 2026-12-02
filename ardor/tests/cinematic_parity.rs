//! Parity gate for the vendored `cinematic-core` crate (SPEC §7):
//! the vendored copy must be byte-identical to the crate of record,
//! proven by (a) its tree hash under the PINS method and (b)/(c) the
//! parity fixture's frozen hash and manifest hash — the same pins
//! the meister (SFW) tree carries, so any divergence between the two
//! vendored copies or surfaces fails exactly one side's pins.

use std::path::{Path, PathBuf};

use cinematic_core::{freeze_document, manifest_document};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Crate-of-record tree hash (PINS.txt, cinematic-crate-20261202).
const CRATE_TREE_HASH: &str = "7836963fafdb0192456328244490d0bb713c8df25263de4045713146fae8cbfb";
/// Frozen hash of `fixtures/parity-shot.json`.
const PARITY_FROZEN_HASH: &str = "cbcf0cb6a092ea162f43b43b1f4fed3719dcbf4243035e47722ba0dbcdebb239";
/// Manifest hash of the parity fixture.
const PARITY_MANIFEST_HASH: &str =
    "2e3df3ea61103d19292aadc10f7d52f6ad444a18cb75db909a0e8c7f15e7286f";

fn crate_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/cinematic-core")
}

fn collect(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("vendored crate dir readable")
        .map(|e| e.expect("dir entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().expect("file name").to_string_lossy();
        if path.is_dir() {
            if name != "target" {
                collect(&path, base, out);
            }
        } else if path != base.join("PINS.txt") {
            out.push(path);
        }
    }
}

/// Tree hash by the PINS method: SHA-256 over every file under the
/// crate directory, sorted by relative path (POSIX separators),
/// excluding `target/` and `PINS.txt`; per file feed the relative
/// path as UTF-8, one NUL byte, the raw bytes, one NUL byte.
fn tree_hash(root: &Path) -> String {
    let mut files = Vec::new();
    collect(root, root, &mut files);
    let mut rels: Vec<String> = files
        .iter()
        .map(|p| {
            p.strip_prefix(root)
                .expect("under root")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    rels.sort();
    let mut hasher = Sha256::new();
    for rel in &rels {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(std::fs::read(root.join(rel)).expect("crate file readable"));
        hasher.update([0u8]);
    }
    format!("{:x}", hasher.finalize())
}

fn parity_fixture() -> Value {
    let path = crate_dir().join("fixtures/parity-shot.json");
    let text = std::fs::read_to_string(&path).expect("parity fixture readable");
    serde_json::from_str(&text).expect("parity fixture parses")
}

#[test]
fn vendored_crate_tree_hash_matches_the_crate_of_record() {
    assert_eq!(tree_hash(&crate_dir()), CRATE_TREE_HASH);
}

#[test]
fn parity_fixture_freezes_to_the_pinned_hash() {
    let frozen = freeze_document(&parity_fixture()).expect("parity fixture freezes");
    assert_eq!(
        frozen["freeze"]["hash"].as_str().expect("freeze hash"),
        PARITY_FROZEN_HASH
    );
}

#[test]
fn parity_fixture_manifest_matches_the_pinned_hash() {
    let manifest = manifest_document(&parity_fixture()).expect("parity manifest builds");
    assert_eq!(
        manifest["freeze"]["hash"].as_str().expect("manifest hash"),
        PARITY_MANIFEST_HASH
    );
}
