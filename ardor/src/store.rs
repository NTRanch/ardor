//! Authored project state on disk.
//!
//! One directory per project under the server home; one JSON
//! document per concern inside it (`project.json`, `cast.json`,
//! `canon.json`, `census.json`, `chains.json`, `graph.json`, `systems.json`,
//! `story.json`, `levels.json`, `safety.json`, `assets.json`, `portraits.json`,
//! `qa.json`, `releases.json`, `sprites.json`). Documents load fully
//! into memory; a canonical write replaces exactly the documents an
//! operation touched, via
//! write-temp-then-rename so a crash never leaves a torn file.
//! Nothing is written before the gate (see `gate.rs`) approves the
//! operation — a refused write leaves every file byte-identical.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::model::{canonical, empty_object, sha256_hex};

/// Document names (also the in-memory field keys), alphabetical.
pub const DOCS: [&str; 16] = [
    "assets",
    "canon",
    "cast",
    "census",
    "chains",
    "genesis",
    "graph",
    "levels",
    "portraits",
    "project",
    "qa",
    "releases",
    "safety",
    "sprites",
    "story",
    "systems",
];

/// A store failure (I/O or corrupt state). Carried as a stable
/// code + message, like the tool layer's domain failures.
#[derive(Debug)]
pub struct StoreError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for StoreError {}

fn io_error(context: &str, e: std::io::Error) -> StoreError {
    StoreError {
        code: "io",
        message: format!("{context}: {e}"),
    }
}

/// The whole state of one project, documents as JSON values.
#[derive(Debug, Clone)]
pub struct ProjectState {
    pub slug: String,
    pub docs: serde_json::Map<String, Value>,
}

impl ProjectState {
    pub fn doc(&self, name: &str) -> &Value {
        self.docs.get(name).expect("all documents loaded")
    }

    pub fn doc_mut(&mut self, name: &str) -> &mut Value {
        self.docs.get_mut(name).expect("all documents loaded")
    }

    /// The project metadata document (`project.json` itself).
    pub fn meta(&self) -> &Value {
        self.doc("project")
    }
}

fn target_seed_exists(dir: &Path) -> bool {
    dir.join("genesis.json").exists()
}

/// The server home: a root directory holding project directories.
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Store, StoreError> {
        fs::create_dir_all(root).map_err(|e| io_error("cannot create server home", e))?;
        Ok(Store {
            root: root.to_path_buf(),
        })
    }

    /// The server home this store was opened at.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The schisma proving store's directory: `proving/` under
    /// the server home (see `prove.rs`).
    pub fn proving_dir(&self) -> PathBuf {
        self.root.join("proving")
    }

    fn project_dir(&self, slug: &str) -> PathBuf {
        self.root.join(slug)
    }

    pub fn project_exists(&self, slug: &str) -> bool {
        self.project_dir(slug).join("project.json").is_file()
    }

    /// Slugs of all projects present, sorted.
    pub fn list_projects(&self) -> Vec<String> {
        let mut slugs = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir()
                    && path.join("project.json").is_file()
                    && let Some(name) = path.file_name().and_then(|n| n.to_str())
                {
                    slugs.push(name.to_string());
                }
            }
        }
        slugs.sort();
        slugs
    }

    /// Load every document of a project. Missing documents (a
    /// project directory written by an older build) load as empty
    /// objects; a malformed one is a hard error, never a guess.
    pub fn load(&self, slug: &str) -> Result<ProjectState, StoreError> {
        let dir = self.project_dir(slug);
        if !dir.join("project.json").is_file() {
            return Err(StoreError {
                code: "project_not_found",
                message: format!("no project named {slug}"),
            });
        }
        let mut docs = serde_json::Map::new();
        for name in DOCS {
            let path = dir.join(format!("{name}.json"));
            let value = if path.is_file() {
                let text = fs::read_to_string(&path)
                    .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
                let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
                    code: "corrupt_state",
                    message: format!("{} is not valid JSON: {e}", path.display()),
                })?;
                if !parsed.is_object() {
                    return Err(StoreError {
                        code: "corrupt_state",
                        message: format!("{} must hold a JSON object", path.display()),
                    });
                }
                parsed
            } else {
                empty_object()
            };
            docs.insert(name.to_string(), value);
        }
        let state = ProjectState {
            slug: slug.to_string(),
            docs,
        };
        Ok(state)
    }

    /// Verify genesis seed artifacts only at the genesis boundary. A broken
    /// seed must never prevent inspecting or repairing safety surfaces.
    pub fn verify_seed(&self, state: &ProjectState) -> Result<(), StoreError> {
        let dir = self.project_dir(&state.slug);
        if state.doc("genesis")["schema"] == crate::genesis::VERSION {
            for file in crate::model::arr(state.doc("genesis"), "seed_manifest") {
                let name = file["path"].as_str().unwrap_or("");
                if !crate::genesis::SEED_PATHS.contains(&name) {
                    return Err(StoreError {
                        code: "seed_manifest_mismatch",
                        message: "unknown seed path".to_string(),
                    });
                }
                let bytes = fs::read(dir.join("repo-seed").join(name)).map_err(|_| StoreError {
                    code: "seed_manifest_mismatch",
                    message: format!("missing or unreadable seed: {name}"),
                })?;
                let text = String::from_utf8(bytes).map_err(|_| StoreError {
                    code: "seed_manifest_mismatch",
                    message: format!("non-UTF8 seed: {name}"),
                })?;
                if file["sha256"] != sha256_hex(&text) {
                    return Err(StoreError {
                        code: "seed_manifest_mismatch",
                        message: format!("seed changed: {name}"),
                    });
                }
            }
        }
        Ok(())
    }

    /// Persist the named documents of a state, each atomically.
    /// Callers pass exactly the documents the operation changed.
    pub fn save(&self, state: &ProjectState, changed: &[&str]) -> Result<(), StoreError> {
        let dir = self.project_dir(&state.slug);
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create project dir", e))?;
        for name in changed {
            let value = state.doc(name);
            let text = if *name == "genesis" {
                canonical(value)
            } else {
                serde_json::to_string_pretty(value).expect("values serialize")
            };
            // The seed is immutable material authored at project creation. Paths
            // come from initialize(), never from a caller-provided manifest.
            if *name == "genesis" && !target_seed_exists(&dir) {
                for file in crate::model::arr(value, "seed_manifest") {
                    let path = dir
                        .join("repo-seed")
                        .join(file["path"].as_str().expect("seed path"));
                    fs::create_dir_all(path.parent().expect("seed parent"))
                        .map_err(|e| io_error("create seed directory", e))?;
                    fs::write(&path, file["content"].as_str().expect("seed text"))
                        .map_err(|e| io_error("write seed file", e))?;
                }
            }
            let tmp = dir.join(format!(".{name}.json.tmp"));
            let target = dir.join(format!("{name}.json"));
            fs::write(&tmp, format!("{text}\n"))
                .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
            fs::rename(&tmp, &target)
                .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        }
        Ok(())
    }

    /// The studio-level channel-account document (`accounts.json`
    /// in the server home): credential REFERENCES and status for
    /// group 10 — never values (the gate enforces that). Loads as
    /// an empty registry when absent.
    pub fn load_accounts(&self) -> Result<Value, StoreError> {
        let path = self.root.join("accounts.json");
        if !path.is_file() {
            return Ok(json!({"accounts": []}));
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        if !parsed.is_object() {
            return Err(StoreError {
                code: "corrupt_state",
                message: format!("{} must hold a JSON object", path.display()),
            });
        }
        Ok(parsed)
    }

    /// Persist the channel-account document atomically.
    pub fn save_accounts(&self, accounts: &Value) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(accounts).expect("values serialize");
        let tmp = self.root.join(".accounts.json.tmp");
        let target = self.root.join("accounts.json");
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    // ---------- localization workspaces + task store ----------
    // Group 21 state, following the accounts precedent: JSON
    // documents in the server home, written atomically
    // (write-temp-then-rename). Workspaces live under
    // `localization/<id>.json`; the Tasks store is the single
    // `tasks.json` document; the engines config is the
    // operator-owned `loc-engines.json`, read fresh per call.

    fn loc_dir(&self) -> PathBuf {
        self.root.join("localization")
    }

    /// Load one localization workspace document by id.
    pub fn load_loc_workspace(&self, id: &str) -> Result<Value, StoreError> {
        let path = self.loc_dir().join(format!("{id}.json"));
        if !path.is_file() {
            return Err(StoreError {
                code: "loc_workspace_not_found",
                message: format!("no localization workspace named {id}"),
            });
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        if !parsed.is_object() {
            return Err(StoreError {
                code: "corrupt_state",
                message: format!("{} must hold a JSON object", path.display()),
            });
        }
        Ok(parsed)
    }

    /// Persist one localization workspace document atomically.
    pub fn save_loc_workspace(&self, workspace: &Value) -> Result<(), StoreError> {
        let Some(id) = workspace.get("id").and_then(Value::as_str) else {
            return Err(StoreError {
                code: "corrupt_state",
                message: "localization workspace has no 'id'".to_string(),
            });
        };
        let dir = self.loc_dir();
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create localization dir", e))?;
        let text = serde_json::to_string_pretty(workspace).expect("values serialize");
        let tmp = dir.join(format!(".{id}.json.tmp"));
        let target = dir.join(format!("{id}.json"));
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    /// Ids of all localization workspaces present, sorted.
    pub fn list_loc_workspaces(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if let Ok(entries) = fs::read_dir(self.loc_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "json")
                    && let Some(stem) = path.file_stem().and_then(|n| n.to_str())
                {
                    ids.push(stem.to_string());
                }
            }
        }
        ids.sort();
        ids
    }

    fn shotplan_dir(&self) -> PathBuf {
        self.root.join("shotplans")
    }

    /// Load one shotplan production document by id (group 23).
    pub fn load_shotplan(&self, id: &str) -> Result<Value, StoreError> {
        let path = self.shotplan_dir().join(format!("{id}.json"));
        if !path.is_file() {
            return Err(StoreError {
                code: "shotplan_not_found",
                message: format!("no shotplan production named {id}"),
            });
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        if !parsed.is_object() {
            return Err(StoreError {
                code: "corrupt_state",
                message: format!("{} must hold a JSON object", path.display()),
            });
        }
        Ok(parsed)
    }

    /// Persist one shotplan production document atomically.
    pub fn save_shotplan(&self, production: &Value) -> Result<(), StoreError> {
        let Some(id) = production.get("id").and_then(Value::as_str) else {
            return Err(StoreError {
                code: "corrupt_state",
                message: "shotplan production has no 'id'".to_string(),
            });
        };
        let dir = self.shotplan_dir();
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create shotplans dir", e))?;
        let text = serde_json::to_string_pretty(production).expect("values serialize");
        let tmp = dir.join(format!(".{id}.json.tmp"));
        let target = dir.join(format!("{id}.json"));
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    /// Ids of all shotplan productions present, sorted.
    pub fn list_shotplans(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if let Ok(entries) = fs::read_dir(self.shotplan_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "json")
                    && let Some(stem) = path.file_stem().and_then(|n| n.to_str())
                {
                    ids.push(stem.to_string());
                }
            }
        }
        ids.sort();
        ids
    }

    fn production_dir(&self) -> PathBuf {
        self.root.join("productions")
    }

    /// Load one character-production document by id (group 24).
    pub fn load_production(&self, id: &str) -> Result<Value, StoreError> {
        let path = self.production_dir().join(format!("{id}.json"));
        if !path.is_file() {
            return Err(StoreError {
                code: "production_not_found",
                message: format!("no character production named {id}"),
            });
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        if !parsed.is_object() {
            return Err(StoreError {
                code: "corrupt_state",
                message: format!("{} must hold a JSON object", path.display()),
            });
        }
        Ok(parsed)
    }

    /// Persist one character-production document atomically.
    pub fn save_production(&self, production: &Value) -> Result<(), StoreError> {
        let Some(id) = production.get("id").and_then(Value::as_str) else {
            return Err(StoreError {
                code: "corrupt_state",
                message: "character production has no 'id'".to_string(),
            });
        };
        let dir = self.production_dir();
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create productions dir", e))?;
        let text = serde_json::to_string_pretty(production).expect("values serialize");
        let tmp = dir.join(format!(".{id}.json.tmp"));
        let target = dir.join(format!("{id}.json"));
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    /// Ids of all character productions present, sorted.
    pub fn list_productions(&self) -> Vec<String> {
        let mut ids = Vec::new();
        if let Ok(entries) = fs::read_dir(self.production_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "json")
                    && let Some(stem) = path.file_stem().and_then(|n| n.to_str())
                {
                    ids.push(stem.to_string());
                }
            }
        }
        ids.sort();
        ids
    }

    /// The raw text of the operator's engines config
    /// (`loc-engines.json` in the server home), or None when no
    /// config exists — every engine unconfigured. Parsing and
    /// the http(s) fence live in `loc::parse_engines`.
    pub fn load_loc_engines_text(&self) -> Result<Option<String>, StoreError> {
        let path = self.root.join("loc-engines.json");
        if !path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        Ok(Some(text))
    }

    /// Load the persisted Tasks store (`tasks.json`); an absent
    /// document is an empty store.
    pub fn load_task_store(&self) -> Result<crate::tasks::Store, StoreError> {
        let path = self.root.join("tasks.json");
        if !path.is_file() {
            return Ok(crate::tasks::Store::new());
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        Ok(crate::tasks::Store::from_json(&parsed))
    }

    /// Persist the Tasks store atomically.
    pub fn save_task_store(&self, tasks: &crate::tasks::Store) -> Result<(), StoreError> {
        let text = serde_json::to_string_pretty(&tasks.to_json()).expect("values serialize");
        let tmp = self.root.join(".tasks.json.tmp");
        let target = self.root.join("tasks.json");
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    // ---------- scene-building documents (group 22) ----------
    // Scene-3d/1 documents in the server home under
    // `scene-builds/<id>.json`, same atomic discipline; the
    // still-renderer config is the operator-owned
    // `scene-engines.json`, read fresh per call.

    fn scene_dir(&self) -> PathBuf {
        self.root.join("scene-builds")
    }

    /// Load one scene document by id.
    pub fn load_scene_doc(&self, id: &str) -> Result<Value, StoreError> {
        let path = self.scene_dir().join(format!("{id}.json"));
        if !path.is_file() {
            return Err(StoreError {
                code: "scene_not_found",
                message: format!("no scene named {id}"),
            });
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| StoreError {
            code: "corrupt_state",
            message: format!("{} is not valid JSON: {e}", path.display()),
        })?;
        if !parsed.is_object() {
            return Err(StoreError {
                code: "corrupt_state",
                message: format!("{} must hold a JSON object", path.display()),
            });
        }
        Ok(parsed)
    }

    /// Persist one scene document atomically.
    pub fn save_scene_doc(&self, doc: &Value) -> Result<(), StoreError> {
        let Some(id) = doc.get("id").and_then(Value::as_str) else {
            return Err(StoreError {
                code: "corrupt_state",
                message: "scene document has no 'id'".to_string(),
            });
        };
        let dir = self.scene_dir();
        fs::create_dir_all(&dir).map_err(|e| io_error("cannot create scene-builds dir", e))?;
        let text = serde_json::to_string_pretty(doc).expect("values serialize");
        let tmp = dir.join(format!(".{id}.json.tmp"));
        let target = dir.join(format!("{id}.json"));
        fs::write(&tmp, format!("{text}\n"))
            .map_err(|e| io_error(&format!("cannot write {}", tmp.display()), e))?;
        fs::rename(&tmp, &target)
            .map_err(|e| io_error(&format!("cannot replace {}", target.display()), e))?;
        Ok(())
    }

    /// The path a scene document exports to for a still render
    /// (`scene-builds/<id>.scene.json` beside the held document
    /// is avoided: exports live under `scene-builds/exports/`).
    pub fn scene_export_path(&self, id: &str) -> PathBuf {
        self.scene_dir()
            .join("exports")
            .join(format!("{id}.scene.json"))
    }

    /// The raw text of the operator's scene renderer config
    /// (`scene-engines.json` in the server home), or None when
    /// no config exists — the renderer is unconfigured and
    /// render steps degrade in-band. Parsing and the http(s)
    /// fence live in `scenebuild::parse_render_config`.
    pub fn load_scene_engines_text(&self) -> Result<Option<String>, StoreError> {
        let path = self.root.join("scene-engines.json");
        if !path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| io_error(&format!("cannot read {}", path.display()), e))?;
        Ok(Some(text))
    }

    /// Fresh document set for a new project (everything empty
    /// except what the caller fills in before the first save).
    pub fn blank_state(slug: &str) -> ProjectState {
        let mut docs = serde_json::Map::new();
        for name in DOCS {
            docs.insert(name.to_string(), json!({}));
        }
        ProjectState {
            slug: slug.to_string(),
            docs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ardor-store-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn save_load_round_trip() {
        let root = temp_root("roundtrip");
        let store = Store::open(&root).unwrap();
        let mut state = Store::blank_state("demo");
        state
            .doc_mut("project")
            .as_object_mut()
            .unwrap()
            .insert("name".to_string(), json!("Demo"));
        store.save(&state, &["project"]).unwrap();
        let loaded = store.load("demo").unwrap();
        assert_eq!(loaded.meta()["name"], "Demo");
        assert_eq!(store.list_projects(), vec!["demo".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_project_is_a_typed_error() {
        let root = temp_root("missing");
        let store = Store::open(&root).unwrap();
        let err = store.load("nope").unwrap_err();
        assert_eq!(err.code, "project_not_found");
        let _ = fs::remove_dir_all(&root);
    }
}
