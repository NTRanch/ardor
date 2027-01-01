//! Tool contracts: the single source of truth for the ardor
//! tool surface.
//!
//! Each entry carries a tool's name, description, and JSON
//! schema (hand-written raw schemas, no schemars). Two consumers
//! derive from this one table:
//!
//! - `server::tool_definitions_in` projects the table into the
//!   advertised MCP surface (`tools/list`);
//! - `tools::dispatch` validates every call's argument keys
//!   against the same schema before routing to the handler.
//!
//! Before this table existed, the schemas were hand-written in
//! server.rs while each handler hand-wrote its own accepted-key
//! list for `strict_object` -- parity between the advertised and
//! enforced surfaces was maintained by hand. Handlers now read
//! the pre-validated argument object (`args_object` in tools.rs)
//! and keep only their typed extraction (`req_str`, `req_obj`,
//! ...): required-ness and value shapes stay per-handler, the
//! key set lives here alone. The parity gate is
//! tests/contract_parity.rs.

use serde_json::{Map, Value, json};

/// One tool's contract: name, human description, input schema.
pub struct ToolContract {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Map<String, Value>,
    /// The tool's true annotation profile (capability doc §3),
    /// derived per tool from what its handler does and projected
    /// into `tools/list` by `server::tool_definitions_in`.
    pub annotations: AnnotationProfile,
    /// The declared output schema (capability doc §5), present
    /// only where the shape is pinned from the handler's actual
    /// return value; `None` everywhere else — no speculative
    /// schemas.
    pub output_schema: Option<Map<String, Value>>,
}

/// The four MCP annotation hints as one profile (readOnly /
/// destructive / idempotent / openWorld). Values are per tool,
/// from the handler's behaviour — see `annotation_profile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotationProfile {
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
    pub open_world: bool,
}

/// Pure read over server-held state or a deterministic
/// computation over named inputs: T / F / T / F.
pub const PROFILE_READ: AnnotationProfile = AnnotationProfile {
    read_only: true,
    destructive: false,
    idempotent: true,
    open_world: false,
};

/// Declarative write: sets a named record to the supplied
/// document; re-applying it converges: F / F / T / F.
pub const PROFILE_DECLARATIVE_WRITE: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: false,
    idempotent: true,
    open_world: false,
};

/// Append / record write: each call adds a new record, so a
/// blind retry is a second record: F / F / F / F.
pub const PROFILE_APPEND_WRITE: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: false,
    idempotent: false,
    open_world: false,
};

/// Output build: writes an output artefact that rebuilding from
/// the same inputs reproduces: F / F / T / F.
pub const PROFILE_OUTPUT_BUILD: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: false,
    idempotent: true,
    open_world: false,
};

/// Replace / patch write: overwrites stored data (the spec's
/// destructive case) but re-applying the same patch converges:
/// F / T / T / F. (`update_project_meta`, `record_denylist`.)
pub const PROFILE_DESTRUCTIVE_IDEMPOTENT: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: true,
    idempotent: true,
    open_world: false,
};

/// Destructive editor write: applies named commands — including
/// deletions — to a live editor session, once: F / T / F / F.
/// (`editor_session_execute`.)
pub const PROFILE_DESTRUCTIVE_WRITE: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: true,
    idempotent: false,
    open_world: false,
};

/// Session rewind: undo / redo restore or re-apply the next
/// batch and move the stack cursor — additive in effect, and a
/// repeat call moves the cursor again: F / F / F / F.
pub const PROFILE_SESSION_REWIND: AnnotationProfile = AnnotationProfile {
    read_only: false,
    destructive: false,
    idempotent: false,
    open_world: false,
};

impl ToolContract {
    /// The argument keys this tool accepts: the schema's
    /// property names. Dispatch refuses any other key.
    pub fn allowed(&self) -> Vec<&str> {
        self.schema
            .get("properties")
            .and_then(Value::as_object)
            .map(|props| props.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }
}

/// The contract table, built once.
pub fn contracts() -> &'static [ToolContract] {
    static CONTRACTS: std::sync::OnceLock<Vec<ToolContract>> = std::sync::OnceLock::new();
    CONTRACTS.get_or_init(build_contracts)
}

/// Look one contract up by tool name.
pub fn by_name(name: &str) -> Option<&'static ToolContract> {
    contracts().iter().find(|c| c.name == name)
}

/// A served tool profile: which slice of the contract table a
/// server session advertises and answers. The full table is the
/// census of record (205 tools); `Core` is the default session
/// surface -- the tools the estate's skills actually drive,
/// derived from the skill corpus (derivation of record: the
/// ponytail audit follow-on, 2026-12-25). The full surface is
/// one `--profile full` flag away; the table itself never
/// changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolProfile {
    Core,
    Full,
}

impl ToolProfile {
    /// Parse the `--profile` flag's value.
    pub fn parse(value: &str) -> Option<ToolProfile> {
        match value {
            "core" => Some(ToolProfile::Core),
            "full" => Some(ToolProfile::Full),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ToolProfile::Core => "core",
            ToolProfile::Full => "full",
        }
    }

    /// Whether this profile serves the named tool. Full serves
    /// the whole table; Core serves exactly `CORE_TOOLS`.
    pub fn includes(&self, name: &str) -> bool {
        match self {
            ToolProfile::Full => by_name(name).is_some(),
            ToolProfile::Core => CORE_TOOLS.contains(&name),
        }
    }
}

/// The core profile's tool names, in contract-table order.
/// Pinned by the tests at the end of this file: every name
/// exists in the table, exactly once, in table order.
pub const CORE_TOOLS: &[&str] = &[
    // group 1: project scaffolding + Genesis
    "get_genesis_state",
    "record_default_ruling",
    "record_clearance_sheet",
    "record_denylist",
    "create_project",
    "get_project",
    "list_projects",
    "update_project_meta",
    // group 2: cast and canon + census
    "upsert_character",
    "get_character",
    "list_characters",
    "add_canon_rule",
    "list_canon",
    "check_canon",
    "declare_canon_table",
    "declare_cast_pair",
    "run_canon_census",
    "get_canon_census",
    // group 3: one trigger-named declaration
    "declare_battle_table",
    // group 5: deterministic playtest generation
    "generate_playtest",
    // group 6: content and safety
    "get_safety",
    "set_safety_surface",
    "audit_safety",
    // group 7: asset routing, provenance, keeper chains
    "register_asset",
    "list_assets",
    "record_asset_handoff",
    "register_chain",
    "list_chains",
    "get_chain",
    "run_chain_validation",
    "intake_session_record",
    "activate_chain",
    "record_custody_refusal",
    // group 7b: portrait-lock registry
    "register_portrait",
    "lock_portrait",
    "get_portrait_lock",
    "list_portrait_locks",
    "list_portrait_history",
    // group 8: playtest and QA
    "run_playtest",
    "verify_replay",
    "add_screenshot_spec",
    "record_defect",
    "list_defects",
    // group 9: channel registry + release handoff
    "list_channels",
    "get_channel",
    "prepare_handoff",
    "list_handoffs",
    // group 10: credential status + release preflight
    "credential_status",
    "publish_preflight",
    // group 11: colour measurement
    "colour_sample",
    "colour_drift",
    "pupil_screen",
    // group 12: sheet building
    "sheet_build",
    // group 14: verdict-pack assembly
    "verdict_pack_build",
    // group 17: one trigger-named VN surface
    "vn_case_mode",
    // group 20: editor session brokering
    "editor_session_describe",
    "editor_session_query",
    "editor_session_execute",
    "editor_session_undo",
    "editor_session_redo",
    "editor_session_stack",
    // group 21: localization
    "loc_open",
    "loc_intake_cue",
    "loc_intake_scan",
    "loc_census",
    "loc_inventory_import",
    "loc_inventory",
    "loc_glossary_set",
    "loc_glossary_check",
    "loc_translate_job",
    "loc_job_status",
    "loc_job_result",
    "loc_translation_set",
    "loc_translations_import",
    "loc_ocr_image",
    "loc_image_pipeline_job",
    "loc_artifact_register",
    "loc_pack_xunity",
    "loc_coverage",
    // group 22: scene building (3D) + sprite panel
    "scene_build_open",
    "scene_build_apply",
    "scene_build_check",
    "scene_build_job",
    "scene_build_job_status",
    "scene_build_job_result",
    "scene_cel_census",
    "avatar_transfer",
    "sprite_preset_dump",
    "sprite_clip_sample",
    "sprite_guide_eval",
    "sprite_clip_inspect",
    "sprite_register",
    "sprite_get",
    // group 23: shot planning
    "shotplan_create",
    "shotplan_shots_set",
    "shotplan_step_advance",
    "shotplan_review",
    // group 24: character-production coordination
    "production_create",
    "production_branch_submit",
    "production_review",
    "production_resume",
];

/// The annotation profile of record for one tool (capability
/// doc §3): every tool on the surface appears in exactly one
/// arm, grouped by the family whose write shape it shares;
/// each family's justification is the doc's §3 row. A name with
/// no arm returns `None` — `build_contracts` refuses to build
/// the table without a profile, so a new tool cannot ship
/// unannotated by accident.
pub fn annotation_profile(name: &str) -> Option<AnnotationProfile> {
    let profile = match name {
        // Reads (81): pure reads over server-held state or
        // deterministic computations over named inputs.
        "get_genesis_state"
        | "get_project"
        | "list_projects"
        | "get_character"
        | "list_characters"
        | "list_canon"
        | "check_canon"
        | "get_canon_census"
        | "get_node"
        | "list_nodes"
        | "list_systems"
        | "validate_conversation_graph"
        | "validate_story"
        | "preview_reaction"
        | "generate_playtest"
        | "get_safety"
        | "audit_safety"
        | "list_levels"
        | "list_assets"
        | "list_chains"
        | "get_chain"
        | "get_portrait_lock"
        | "list_portrait_locks"
        | "list_portrait_history"
        | "verify_replay"
        | "list_defects"
        | "list_channels"
        | "get_channel"
        | "list_handoffs"
        | "list_channel_accounts"
        | "get_channel_account"
        | "credential_status"
        | "probe_channel_auth"
        | "publish_preflight"
        | "colour_sample"
        | "colour_drift"
        | "pupil_screen"
        | "clip_verify_freeze"
        | "clip_verify_bind"
        | "clip_verify_corpus"
        | "clip_verify_faceparams"
        | "rig_bend_battery"
        | "rig_zone_census"
        | "rig_measure_bands"
        | "paint_check_gaps"
        | "paint_check_unpainted"
        | "paint_check_alpha"
        | "paint_check_edit_locality"
        | "vector_check_styles"
        | "vn_chapter_summary"
        | "vn_episode_entry"
        | "vn_branch_flowchart"
        | "vn_case_mode"
        | "vn_evidence_present"
        | "vn_deduction_assemble"
        | "vn_relationship_define"
        | "vn_key_phrase_use"
        | "photo_score_submission"
        | "exploration_economy_plan"
        | "race_run_sequence"
        | "conversion_plan"
        | "minigame_autoclear"
        | "editor_session_describe"
        | "editor_session_query"
        | "editor_session_stack"
        | "loc_inventory"
        | "loc_glossary_check"
        | "loc_job_status"
        | "loc_job_result"
        | "loc_coverage"
        | "scene_build_check"
        | "scene_build_job_status"
        | "scene_build_job_result"
        | "scene_cel_census"
        | "avatar_transfer"
        | "sprite_preset_dump"
        | "sprite_clip_sample"
        | "sprite_guide_eval"
        | "sprite_clip_inspect"
        | "sprite_get"
        | "production_resume"
        | "sprite_set_check"
        | "fx_jiggle_author"
        | "fx_staging_author"
        | "fx_shake_author"
        | "fx_particles_author"
        | "fx_postfx_author"
        | "drive_profile_author"
        | "drive_profile_validate"
        | "slide_deck_validate"
        | "slide_deck_run"
        | "emotion_translate"
        | "estate_rig_validate"
        | "estate_rig_describe"
        | "estate_rig_measure_layers"
        | "estate_rig_render_poses"
        | "estate_rig_probe" => PROFILE_READ,
        | "persona_arkit_map"
        | "persona_phoneme_bake"
        | "persona_emotion_spec_author"
        | "persona_emotion_spec_validate"
        | "persona_emotion_map" => PROFILE_READ,
        // Declarative writes (65): set a named record to the
        // supplied, gate-validated document; re-declaring the
        // identical document has no additional effect.
        "upsert_character"
        | "upsert_scene"
        | "upsert_dialogue"
        | "upsert_system"
        | "upsert_conversation_graph"
        | "upsert_arc"
        | "upsert_level"
        | "upsert_quest"
        | "declare_flag"
        | "declare_conditional_dialogue"
        | "register_scene_command"
        | "bind_reaction_item"
        | "set_reaction_profile"
        | "declare_canon_table"
        | "declare_cast_pair"
        | "declare_stat_block"
        | "upsert_timetable"
        | "upsert_schedule"
        | "declare_minigame"
        | "declare_threshold_events"
        | "declare_run_config"
        | "declare_wave_table"
        | "declare_card_offer"
        | "declare_text_table"
        | "declare_card_table"
        | "declare_chapter_hand"
        | "declare_unlock_gate"
        | "declare_gallery"
        | "declare_unlock_chain"
        | "declare_age_gate"
        | "declare_stage_gate"
        | "declare_difficulty_table"
        | "declare_skill_table"
        | "declare_combo_table"
        | "declare_buff_table"
        | "declare_effect_table"
        | "declare_battle_table"
        | "declare_enemy_table"
        | "declare_client_generator"
        | "declare_settlement"
        | "declare_scene_table"
        | "declare_deduction_board"
        | "declare_gauge_game"
        | "declare_timeline"
        | "declare_skill_tree"
        | "declare_stage_sequence"
        | "set_safety_surface"
        | "register_chain"
        | "lock_portrait"
        | "sprite_register"
        | "loc_open"
        | "loc_intake_cue"
        | "loc_intake_scan"
        | "loc_census"
        | "loc_inventory_import"
        | "loc_glossary_set"
        | "loc_translation_set"
        | "loc_translations_import"
        | "loc_artifact_register"
        | "loc_ocr_image"
        | "shotplan_shots_set"
        | "production_branch_submit"
        | "sprite_set_register" => PROFILE_DECLARATIVE_WRITE,
        "scene_build_open" | "scene_build_apply" => PROFILE_DECLARATIVE_WRITE,
        // Append / record writes (26): each call births a new
        // ledger entry, registration, prepared record, or
        // recorded run.
        "record_default_ruling"
        | "record_clearance_sheet"
        | "create_project"
        | "register_asset"
        | "register_portrait"
        | "register_channel_account"
        | "add_canon_rule"
        | "add_screenshot_spec"
        | "record_defect"
        | "record_asset_handoff"
        | "record_custody_refusal"
        | "record_auth_verification"
        | "prepare_handoff"
        | "intake_session_record"
        | "activate_chain"
        | "run_canon_census"
        | "run_chain_validation"
        | "run_playtest"
        | "loc_translate_job"
        | "loc_image_pipeline_job"
        | "shotplan_create"
        | "shotplan_step_advance"
        | "shotplan_review"
        | "production_create"
        | "production_review" => PROFILE_APPEND_WRITE,
        "scene_build_job" => PROFILE_APPEND_WRITE,
        // Output builds (8): an artefact rebuilt from the same
        // inputs is reproduced, nothing else changes.
        "sheet_build"
        | "verdict_pack_build"
        | "paint_fill"
        | "loc_pack_xunity"
        | "web_package"
        | "osf_decode_take"
        | "colour_lock"
        | "estate_rig_auto_from_layers" => PROFILE_OUTPUT_BUILD,
        // Specials, individually profiled in doc §3.
        "update_project_meta" | "record_denylist" | "sprite_set_resync" => {
            PROFILE_DESTRUCTIVE_IDEMPOTENT
        }
        "editor_session_execute" => PROFILE_DESTRUCTIVE_WRITE,
        "editor_session_undo" | "editor_session_redo" => PROFILE_SESSION_REWIND,
        _ => return None,
    };
    Some(profile)
}

/// The declared output schema for one tool (capability doc §5),
/// pinned from the handler's actual return value. Only the
/// doc's named candidates carry one — reads and receipts first;
/// every other tool returns `structuredContent` (wired in
/// `server::call_tool`) without a declared schema, rather than
/// a speculative one.
pub fn output_schema_for(name: &str) -> Option<Map<String, Value>> {
    let value = match name {
        // accounts::publish_preflight returns
        // {ok, channel, executor, checks[{check, ok, detail}]}.
        "publish_preflight" => json!({
            "type": "object",
            "properties": {
                "ok": {"type": "boolean"},
                "channel": {"type": "string"},
                "executor": {"type": ["string", "null"]},
                "checks": {"type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "check": {"type": "string"},
                        "ok": {"type": "boolean"},
                        "detail": {"type": "string"}
                    },
                    "required": ["check", "ok", "detail"]
                }}
            },
            "required": ["ok", "channel", "executor", "checks"]
        }),
        // tools::list_projects returns
        // {projects: [{slug, name, engine, rating}], count}.
        "list_projects" => json!({
            "type": "object",
            "properties": {
                "projects": {"type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "slug": {"type": "string"},
                        "name": {"type": ["string", "null"]},
                        "engine": {"type": ["string", "null"]},
                        "rating": {"type": ["string", "null"]}
                    },
                    "required": ["slug"]
                }},
                "count": {"type": "integer"}
            },
            "required": ["projects", "count"]
        }),
        // tools::get_project returns
        // {project, meta, counts{...}, safety_audit_ok}.
        "get_project" => json!({
            "type": "object",
            "properties": {
                "project": {"type": "string"},
                "meta": {"type": "object"},
                "counts": {"type": "object", "properties": {
                    "characters": {"type": "integer"},
                    "canon_rules": {"type": "integer"},
                    "flags": {"type": "integer"},
                    "nodes": {"type": "integer"},
                    "systems": {"type": "integer"},
                    "arcs": {"type": "integer"},
                    "levels": {"type": "integer"},
                    "assets": {"type": "integer"},
                    "chains": {"type": "integer"},
                    "playtest_runs": {"type": "integer"},
                    "defects": {"type": "integer"},
                    "handoffs": {"type": "integer"}
                }},
                "safety_audit_ok": {"type": "boolean"}
            },
            "required": ["project", "meta", "counts", "safety_audit_ok"]
        }),
        // tools::run_playtest returns {project, run{...}} where
        // the run record is the replay contract.
        "run_playtest" => json!({
            "type": "object",
            "properties": {
                "project": {"type": "string"},
                "run": {"type": "object", "properties": {
                    "id": {"type": "string"},
                    "seed": {"type": "integer"},
                    "max_steps": {"type": "integer"},
                    "steps_count": {"type": "integer"},
                    "truncated": {"type": "boolean"},
                    "stop_reason": {"type": "string"},
                    "hash": {"type": "string"}
                }, "required": ["id", "seed", "max_steps", "steps_count", "truncated", "stop_reason", "hash"]}
            },
            "required": ["project", "run"]
        }),
        // tools::verify_replay returns {project, run, match,
        // recorded_hash, current_hash, note}.
        "verify_replay" => json!({
            "type": "object",
            "properties": {
                "project": {"type": "string"},
                "run": {"type": "string"},
                "match": {"type": "boolean"},
                "recorded_hash": {"type": "string"},
                "current_hash": {"type": "string"},
                "note": {"type": "string"}
            },
            "required": ["project", "run", "match", "recorded_hash", "current_hash", "note"]
        }),
        // canon::get_state (via tools::get_canon_census) returns
        // {project, gate, census, status{verified, code,
        // message}, runs_recorded, latest_run}.
        "get_canon_census" => json!({
            "type": "object",
            "properties": {
                "project": {"type": "string"},
                "gate": {"type": "string"},
                "census": {"type": "object"},
                "status": {"type": "object", "properties": {
                    "verified": {"type": "boolean"},
                    "code": {"type": ["string", "null"]},
                    "message": {"type": ["string", "null"]}
                }, "required": ["verified"]},
                "runs_recorded": {"type": "integer"},
                "latest_run": {"type": ["object", "null"]}
            },
            "required": ["project", "gate", "census", "status", "runs_recorded", "latest_run"]
        }),
        // tools::credential_status returns
        // {channels: [{channel, auth_kind, status, accounts}],
        // count} — a rollup over the whole channel registry.
        "credential_status" => json!({
            "type": "object",
            "properties": {
                "channels": {"type": "array", "items": {
                    "type": "object",
                    "properties": {
                        "channel": {"type": "string"},
                        "auth_kind": {"type": ["string", "null"]},
                        "status": {"type": "string", "enum": ["verified", "unverified", "expired", "missing"]},
                        "accounts": {"type": "array"}
                    },
                    "required": ["channel", "auth_kind", "status", "accounts"]
                }},
                "count": {"type": "integer"}
            },
            "required": ["channels", "count"]
        }),
        _ => return None,
    };
    value.as_object().cloned()
}

fn s() -> Value {
    json!({"type": "string"})
}

fn s_max(max_len: usize) -> Value {
    json!({"type": "string", "maxLength": max_len})
}

fn o() -> Value {
    json!({"type": "object"})
}

fn a() -> Value {
    json!({"type": "array"})
}

fn i64() -> Value {
    json!({"type": "integer", "minimum": 0})
}

fn en(values: &[&str]) -> Value {
    json!({"type": "string", "enum": values})
}

/// Build one schema object from (name, schema) pairs + required.
fn schema(props: &[(&str, Value)], required: &[&str]) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    map.insert("type".to_string(), json!("object"));
    let mut properties = serde_json::Map::new();
    for (name, prop) in props {
        properties.insert((*name).to_string(), prop.clone());
    }
    map.insert("properties".to_string(), Value::Object(properties));
    if !required.is_empty() {
        map.insert(
            "required".to_string(),
            Value::Array(required.iter().map(|r| json!(r)).collect()),
        );
    }
    map.insert("additionalProperties".to_string(), json!(false));
    map
}

fn build_contracts() -> Vec<ToolContract> {
    // Each schema needs its own copy of the common project prop.
    let project = || ("project", s_max(64));
    // Colour tools (group 11): patch-region and centre-list props.
    let region_list = || {
        (
            "regions",
            json!({"type":"array","maxItems":64,"items":{"type":"object","properties":{"name":{"type":"string"},"at":{"type":"array","items":{"type":"integer"},"minItems":2,"maxItems":2},"size":{"type":"integer","minimum":1,"maximum":1024}},"required":["name","at"],"additionalProperties":false}}),
        )
    };
    let centre_list = |name: &'static str| {
        (
            name,
            json!({"type":"array","maxItems":64,"items":{"type":"array","items":{"type":"integer"},"minItems":2,"maxItems":2}}),
        )
    };
    let specs: Vec<(&str, &str, serde_json::Map<String, Value>)> = vec![
        // group 1: project scaffolding
        (
            "get_genesis_state",
            "Read the versioned genesis sheet, ledger, seed manifest, census and conformance runs without writing.",
            schema(&[project()], &["project"]),
        ),
        (
            "record_default_ruling",
            "Record an Owner block or individual ruling. Items start inherited. Confirmed preserves the profile value; re-ruled changes it. Append-only ledger.",
            schema(
                &[
                    project(),
                    (
                        "rulings",
                        json!({"type":"array","minItems":1,"maxItems":7,"items":crate::genesis::schema_definition("ruling")}),
                    ),
                    ("ruling_ref", s()),
                ],
                &["project", "rulings", "ruling_ref"],
            ),
        ),
        (
            "record_clearance_sheet",
            "Record skill-produced clearance evidence, with exact leg coverage and evidence grades. Adoption requires an Owner ruling accepting any notes; collisions refuse adoption.",
            schema(
                &[
                    project(),
                    ("sheet", crate::genesis::schema_definition("clearance")),
                    ("ruling_ref", s()),
                    ("adopt", json!({"type":"boolean"})),
                ],
                &["project", "sheet", "ruling_ref"],
            ),
        ),
        (
            "record_denylist",
            "Replace the project's denylist (studio names, real persons, real projects) as genesis state: one ledger entry per change, Owner ruling reference required. The canon census sweeps shippable text against it.",
            schema(
                &[
                    project(),
                    (
                        "terms",
                        json!({"type":"array","maxItems":1024,"items":{"type":"string","minLength":1,"maxLength":4000}}),
                    ),
                    ("ruling_ref", s()),
                ],
                &["project", "terms", "ruling_ref"],
            ),
        ),
        (
            "create_project",
            "Scaffold a new project (name, engine, rating, age gate) with its safety surfaces seeded enabled and ungated. Adult-rated projects require an age gate — the gate refuses otherwise.",
            schema(
                &[
                    ("name", s_max(200)),
                    ("slug", s_max(64)),
                    ("engine", s_max(80)),
                    ("rating", en(&["adult", "mature", "all_ages"])),
                    ("age_gate", s_max(500)),
                    ("content_tags", a()),
                    ("channel_targets", a()),
                ],
                &["name"],
            ),
        ),
        (
            "get_project",
            "Project summary: metadata, per-document counts, and whether the safety audit passes.",
            schema(&[project()], &["project"]),
        ),
        (
            "list_projects",
            "Every project in the server home, with name, engine and rating.",
            schema(&[], &[]),
        ),
        (
            "update_project_meta",
            "Patch project metadata (name, engine, rating, age_gate, content_tags, start_node) through the gate: an adult rating still requires an age gate, and start_node must exist.",
            schema(
                &[
                    project(),
                    ("name", s_max(200)),
                    ("engine", s_max(80)),
                    ("rating", en(&["adult", "mature", "all_ages"])),
                    ("age_gate", s_max(500)),
                    ("content_tags", a()),
                    ("start_node", s()),
                ],
                &["project"],
            ),
        ),
        // group 2: cast and canon
        (
            "upsert_character",
            "Create or update a cast member through the canon gate: locked fields and stated facts refuse the write unless an amendment with a reason is attached (amendments are recorded in the cast history).",
            schema(
                &[project(), ("character", o()), ("amendment", o())],
                &["project", "character"],
            ),
        ),
        (
            "get_character",
            "One cast member's full record, including version and reaction profile.",
            schema(
                &[project(), ("character", s_max(64))],
                &["project", "character"],
            ),
        ),
        (
            "list_characters",
            "The full cast plus the amendment history.",
            schema(&[project()], &["project"]),
        ),
        (
            "add_canon_rule",
            "Add a canon rule: kind lock (fields frozen for a character), fact (a field's canonical value), or note. Rules must reference existing characters.",
            schema(&[project(), ("rule", o())], &["project", "rule"]),
        ),
        (
            "list_canon",
            "All canon rules for a project.",
            schema(&[project()], &["project"]),
        ),
        (
            "check_canon",
            "Dry-run a proposed character/scene/dialogue/level write against the gate and report the verdict — allowed, or refused with the gate's code — without writing anything.",
            schema(&[project(), ("proposal", o())], &["project", "proposal"]),
        ),
        (
            "declare_canon_table",
            "Declare a canon table as data (canon-census 1.0): typed columns, one row per fact with a ruling reference, optional frozen cells, a declared row total, and whether every character must appear. Changing or unfreezing a frozen cell requires an amendment with a reason.",
            schema(
                &[project(), ("table", o()), ("amendment", o())],
                &["project", "table"],
            ),
        ),
        (
            "declare_cast_pair",
            "Declare a foreign cast for differentiation: members with descriptor fields, a source reference, and optionally the Owner's overlap threshold (per-mille) with its ruling. Names may never match; overlap is reported for the Owner to rule.",
            schema(&[project(), ("pair", o())], &["project", "pair"]),
        ),
        (
            "run_canon_census",
            "Run canon-census 1.0 over current canon and record the run (input state hash, census artifact hash, verdict, refusal codes). Counts, orphans, differentiation, denylist sweep of shippable text. Never touches safety surfaces.",
            schema(&[project()], &["project"]),
        ),
        (
            "get_canon_census",
            "Read the census of current canon and whether it is verified now (canon_unverified, census_stale, or the latest run's refusal) without writing.",
            schema(&[project()], &["project"]),
        ),
        // group 3: scenes and systems
        (
            "declare_flag",
            "Declare a named flag (story, relationship, progression or system). Dialogue prerequisites and level gates may only reference declared flags.",
            schema(&[project(), ("flag", o())], &["project", "flag"]),
        ),
        (
            "upsert_scene",
            "Create or update a scene node (next, choices, triggers, cues). Referenced nodes and flags must exist or be declared; safety surfaces may never appear as progression gates.",
            schema(&[project(), ("node", o())], &["project", "node"]),
        ),
        (
            "upsert_dialogue",
            "Create or update a dialogue node: participants, lines, kink-legitimate actions with affirmative consent state and coverage, intensity 0-10, choices, prerequisites, continuity effects, and animation/voice/sound/haptic cues — all gate-checked.",
            schema(&[project(), ("node", o())], &["project", "node"]),
        ),
        (
            "get_node",
            "One graph node's full record.",
            schema(&[project(), ("node", s_max(64))], &["project", "node"]),
        ),
        (
            "list_nodes",
            "Graph nodes, optionally filtered by kind (scene or dialogue).",
            schema(
                &[project(), ("kind", en(&["scene", "dialogue"]))],
                &["project"],
            ),
        ),
        (
            "upsert_system",
            "Create or update a game system (schedule, economy, state_machine, minigame, progression). A system id may not collide with a safety surface.",
            schema(&[project(), ("system", o())], &["project", "system"]),
        ),
        (
            "list_systems",
            "All declared systems.",
            schema(&[project()], &["project"]),
        ),
        (
            "upsert_conversation_graph",
            "Create or replace one conversation-graph/1 document (shared-core spec conversation-graph/1.0): validated by the bundled spec validator (CG-* codes, spec order) before any write; the channel argument must agree with the document's channel. Stored in canonical serialisation; re-upserting the byte-identical document is a no-op.",
            schema(
                &[
                    project(),
                    ("graph_id", s_max(64)),
                    ("channel", en(&["face_to_face", "texting"])),
                    ("graph", o()),
                ],
                &["project", "graph_id", "channel", "graph"],
            ),
        ),
        (
            "validate_conversation_graph",
            "Read-only conformance check of a conversation-graph/1 document: pass graph_id to validate the stored graph, or graph to validate a candidate without storing. Returns valid plus refusals [{code, detail}] in spec validator order.",
            schema(
                &[project(), ("graph_id", s_max(64)), ("graph", o())],
                &["project"],
            ),
        ),
        (
            "register_scene_command",
            "Register one scene command (id, description, args_shape as data) in the project's scene-command registry — the registry conversation-graph invocations name. Re-registering the identical command is a no-op; the same id with a different shape is refused (scene_command_conflict).",
            schema(&[project(), ("command", o())], &["project", "command"]),
        ),
        (
            "declare_conditional_dialogue",
            "Declare one conditional dialogue set: a character, the declared state-kind set (config, carried with the record), and entries keyed by state kind with optional life_band and skill, a repeat_count (-1 = repeatable) and a trigger probability in (0, 1]. An entry naming an undeclared state kind is refused (undeclared_state_kind).",
            schema(&[project(), ("dialogue", o())], &["project", "dialogue"]),
        ),
        (
            "upsert_timetable",
            "Create or update a timetable table (typed form, group 3): entries place cast characters at graph scene nodes by time slot. Character and scene references must resolve or the write is refused.",
            schema(&[project(), ("timetable", o())], &["project", "timetable"]),
        ),
        (
            "declare_stat_block",
            "Declare a stat block (typed form, group 3): named stats of closed kind (resource, counter, derived), each with min <= max and optional closed-shape growth/restore rules, plus optional traits. Stat names are unique within the block. M-27 extension: a stat may carry a percent block {upgraded_percent, buffed_percent} (battle/1 percent-multiplier stat block); the stored record derives total_percent as their sum. An optional cases list carries battle/1 statblock_cases rows, decided against the §7 transition algebra (floor-scaled maxima; on a total increase HP/SP currents rescale but the discipline current does not — RULE-RESCALE-ASYMMETRY), refused as rescale_discipline_scaled / stat_transition_mismatch.",
            schema(
                &[project(), ("stat_block", o())],
                &["project", "stat_block"],
            ),
        ),
        (
            "upsert_schedule",
            "Create or update a schedule (typed form, group 3): a calendar as data, entries, consumable one-shot events targeting graph nodes, and location gates whose requires_flag must be a declared flag.",
            schema(&[project(), ("schedule", o())], &["project", "schedule"]),
        ),
        (
            "declare_minigame",
            "Declare a minigame definition (typed form, group 3): win and fail outcomes, each carrying effect hooks whose flag targets must be declared flags and whose stat targets must be stats in a declared stat block.",
            schema(&[project(), ("minigame", o())], &["project", "minigame"]),
        ),
        (
            "declare_threshold_events",
            "Declare threshold events (typed form, group 3): events keyed on a meter that must be a stat in a declared stat block; threshold values must be strictly increasing.",
            schema(
                &[project(), ("threshold_events", o())],
                &["project", "threshold_events"],
            ),
        ),
        (
            "declare_run_config",
            "Declare a run economy config (typed form, group 3): base budget, growth rate, unit cap, defeat/refund/defection rates and placement step as data; rates must sit in their sane ranges or the write is refused.",
            schema(
                &[project(), ("run_config", o())],
                &["project", "run_config"],
            ),
        ),
        (
            "declare_wave_table",
            "Declare a wave tier table (typed form, group 3): tier intervals over wave numbers with optional bonuses; intervals must be ordered and non-overlapping.",
            schema(
                &[project(), ("wave_table", o())],
                &["project", "wave_table"],
            ),
        ),
        (
            "declare_card_offer",
            "Declare a card offer rule (typed form, group 3): every k waves, offer a number of cards, choose n of them (choose_n <= offered), with a skip payout.",
            schema(
                &[project(), ("card_offer", o())],
                &["project", "card_offer"],
            ),
        ),
        (
            "declare_text_table",
            "Declare a text table (typed form, group 3): keyed text rows across one or more languages with an ordered fallback list. A row missing the primary (first fallback) language is refused; missing non-primary cells are reported as fallback gaps. Format and machinery only.",
            schema(
                &[project(), ("text_table", o())],
                &["project", "text_table"],
            ),
        ),
        (
            "declare_card_table",
            "Declare a card table (typed form, group 3): rarity tiers and cards carrying a point value, a rarity in the tiers, a type, and a scene binding that must resolve to a graph node.",
            schema(
                &[project(), ("card_table", o())],
                &["project", "card_table"],
            ),
        ),
        (
            "declare_chapter_hand",
            "Declare a chapter hand (typed form, group 3): a fixed hand of cards from a declared card table, gated by a declared flag, with a played-ids persistence list drawn from the hand.",
            schema(
                &[project(), ("chapter_hand", o())],
                &["project", "chapter_hand"],
            ),
        ),
        (
            "declare_unlock_gate",
            "Declare an unlock gate (typed form, group 3): a closed membership list of subjects gated by conditions over declared state fields — a condition names a declared flag (is_true / is_false) or a stat in a declared stat block (at_least / at_most / equals with a numeric value). A condition naming an undeclared state field is refused (undeclared_state_field). This is the gate shape galleries and unlock chains compose.",
            schema(
                &[project(), ("unlock_gate", o())],
                &["project", "unlock_gate"],
            ),
        ),
        (
            "declare_gallery",
            "Declare a condition-gated collection gallery (typed form, group 3): entries each carrying conditions in the unlock-gate shape over declared state fields, plus an optional gate naming a declared unlock gate that applies to the whole gallery. A condition naming an undeclared state field is refused (undeclared_state_field); an undeclared composed gate is refused (unknown_unlock_gate).",
            schema(&[project(), ("gallery", o())], &["project", "gallery"]),
        ),
        (
            "declare_unlock_chain",
            "Declare a sequential unlock chain (typed form, group 3): one shared lock key and at least two stages in sequence, each with its own unlock key and an optional destination resolving to a graph node. Lock and unlock keys must be declared flags — a stage whose key is missing breaks the chain and is refused (chain_key_missing). An optional gate composes a declared unlock gate.",
            schema(
                &[project(), ("unlock_chain", o())],
                &["project", "unlock_chain"],
            ),
        ),
        (
            "declare_age_gate",
            "Declare a character-level age gate (typed form, group 3): the character-level counterpart to the project age-gate invariant. Carries a birthdate (a real calendar date, leap years honoured; omitted birthdate defaults to as_of minus 21 years), an optional as_of date (default today), and a min_age (default 21) that may not be set below the floor of 18 (age_floor_below_minimum). A character younger than min_age at as_of is refused (age_below_gate).",
            schema(&[project(), ("age_gate", o())], &["project", "age_gate"]),
        ),
        (
            "declare_stage_gate",
            "Declare a per-character stage gate (typed form, group 3): a character's level variable — a stat in a declared stat block — gates stage switches through a level-to-stage mapping whose min_level values are strictly increasing and whose stage targets resolve to graph nodes.",
            schema(
                &[project(), ("stage_gate", o())],
                &["project", "stage_gate"],
            ),
        ),
        (
            "declare_difficulty_table",
            "Declare a difficulty table (typed form, group 3; battle/1 difficulty kind): rows of multiplicative milli-unit fixes over base stats, each row carrying its combined product — a row whose fixes do not multiply out to its declared combined_milli is refused (fix_product_mismatch); a non-positive fix is refused (fix_nonpositive).",
            schema(
                &[project(), ("difficulty_table", o())],
                &["project", "difficulty_table"],
            ),
        ),
        (
            "declare_skill_table",
            "Declare a skill table (typed form, group 3; battle/1 skill kind): rows of cost type (sp, hp, none), cost amount, cast/need/cooldown ticks and range, all integers. A negative field is refused (skill_negative_field); a 'none' cost type with a non-zero amount is refused (skill_cost_invalid).",
            schema(
                &[project(), ("skill_table", o())],
                &["project", "skill_table"],
            ),
        ),
        (
            "declare_combo_table",
            "Declare a combo table (typed form, group 3; battle/1 combo kind): timed chains whose steps name skills from a declared skill table (optionally one named table) inside closed tick windows that must be non-empty and strictly ordered. An unknown skill is refused (combo_unknown_skill); an empty or misordered window is refused (combo_window_invalid, combo_window_order).",
            schema(
                &[project(), ("combo_table", o())],
                &["project", "combo_table"],
            ),
        ),
        (
            "declare_buff_table",
            "Declare a buff table (typed form, group 3; battle/1 buff kind): series with one shared max-stack, per-stack integer contributions, trigger/tick timepoints, required/blocked buff gates, and per-user absorb dictionaries over hp/sp/discipline percents. Series max conflicts, unknown or contradictory gates, and out-of-range absorb percents are refused (buff_series_max_conflict, buff_gate_unknown, buff_gate_contradiction, buff_absorb_range).",
            schema(
                &[project(), ("buff_table", o())],
                &["project", "buff_table"],
            ),
        ),
        (
            "declare_effect_table",
            "Declare an elite-effect table (typed form, group 3; battle/1 elite_effect kind): named modifier rows applying a declared buff at a declared stack. An unknown buff is refused (effect_unknown_buff); a stack above the buff's series max-stack is refused (buff_stack_exceeds_series_max).",
            schema(
                &[project(), ("effect_table", o())],
                &["project", "effect_table"],
            ),
        ),
        (
            "declare_battle_table",
            "Declare a battle-as-subsystem table (typed form, group 3; battle/1 subsystem + phase_fsm kinds): the seam naming the host's shared cast and economy (shares_cast and shares_economy must be true — battle references them, never copies them), reward/entry currencies in the host economy, the fixed battle/1 phase order, and judge-after-removal ordering. A copied seam, a reordered phase list, or verdict-before-removal is refused (subsystem_seam_invalid, phase_order_invalid, judge_order_invalid).",
            schema(
                &[project(), ("battle_table", o())],
                &["project", "battle_table"],
            ),
        ),
        (
            "declare_enemy_table",
            "Declare an enemy frame-timer table (typed form, group 3; battle/1 frame_row kind): rows of damage, hit-stun frames, post-hit invincibility frames and knockback milli-units driving the deterministic frame sim. Negative frame fields are refused (negative_frames); other negative fields are refused (frame_row_negative).",
            schema(
                &[project(), ("enemy_table", o())],
                &["project", "enemy_table"],
            ),
        ),
        (
            "declare_client_generator",
            "Declare a client/issue generator (typed form, group 3): a work-preference-gated issue pool (each issue may name a declared flag it requires), a second-issue draw of 1-in-N distinct issues, and trait grants with an optional emotion condition. An undeclared gate flag is refused (undeclared_flag); a denominator below 1 is refused (client_generator_invalid).",
            schema(
                &[project(), ("client_generator", o())],
                &["project", "client_generator"],
            ),
        ),
        (
            "declare_settlement",
            "Declare an end-of-day settlement rule (typed form, group 3): skill points are per-issue points times issues fixed; the reputation delta is a fixed amount plus care divided by care_divisor minus a careless penalty. A care_divisor below 1 is refused (settlement_divisor_invalid).",
            schema(
                &[project(), ("settlement", o())],
                &["project", "settlement"],
            ),
        ),
        (
            "declare_scene_table",
            "Declare a scene table (typed form, group 3): scene entries in folders, each belonging to a chapter of the table's chapter chain; chapter next links and entry chapters must name declared chapters (scene_chapter_unknown).",
            schema(
                &[project(), ("scene_table", o())],
                &["project", "scene_table"],
            ),
        ),
        (
            "declare_deduction_board",
            "Declare a deduction board (typed form, group 3): clues and deductions, each deduction requiring clues from the same board and stating its conclusion. A deduction requiring an undeclared clue is refused (deduction_clue_unknown).",
            schema(
                &[project(), ("deduction_board", o())],
                &["project", "deduction_board"],
            ),
        ),
        (
            "declare_gauge_game",
            "Declare a banded gauge game (typed form, group 3; with the minigame family): bands with strictly increasing thresholds and per-band values, a per-cycle stamina cost, and the wrap rule — a gauge wrap increments the cycle counter (wrap_effect counter_increment). Misordered bands or negative values are refused (gauge_band_order, gauge_value_invalid).",
            schema(
                &[project(), ("gauge_game", o())],
                &["project", "gauge_game"],
            ),
        ),
        // group 4: reaction profiles
        (
            "set_reaction_profile",
            "Set a character's reaction profile: base_receptivity, sensitivity, conditioning, stamina (each 0-100), optional per-action modifiers and notes. Previews and playtests key on this.",
            schema(
                &[project(), ("character", s_max(64)), ("profile", o())],
                &["project", "character", "profile"],
            ),
        ),
        (
            "preview_reaction",
            "Deterministically preview a character's reaction under a context (relationship, arousal, fatigue, scene_history, prior_choices, action): score 0-100 and band (guarded/warming/engaged/ardent).",
            schema(
                &[project(), ("character", s_max(64)), ("context", o())],
                &["project", "character", "context"],
            ),
        ),
        (
            "bind_reaction_item",
            "Bind a reaction item (typed form, group 4): an emoji/emotion reaction item attached to a cast character and fired by named timeline/UI events — a binding shape beside the reaction profiles, not a facial morph. The character must be in the cast (unknown_character).",
            schema(
                &[project(), ("reaction_item", o())],
                &["project", "reaction_item"],
            ),
        ),
        // group 5: story, plot, levels
        (
            "upsert_arc",
            "Create or update a story arc with beats referencing graph nodes; mark ending arcs with ending=true.",
            schema(&[project(), ("arc", o())], &["project", "arc"]),
        ),
        (
            "validate_story",
            "Read-only story audit: beats referencing unknown nodes, nodes unreachable from the start node, declared endings.",
            schema(&[project()], &["project"]),
        ),
        (
            "upsert_level",
            "Create or update a level: node placements, minigame placements (must reference declared minigame systems), and progression gates whose target node exists and whose condition flag is declared. Safety surfaces can never be gate targets.",
            schema(&[project(), ("level", o())], &["project", "level"]),
        ),
        (
            "list_levels",
            "All levels.",
            schema(&[project()], &["project"]),
        ),
        (
            "generate_playtest",
            "Generate a deterministic playthrough of the authored graph under a seed (default seed 1) without recording it. The run hash is the replay contract.",
            schema(
                &[project(), ("seed", i64()), ("max_steps", i64())],
                &["project"],
            ),
        ),
        (
            "declare_timeline",
            "Declare a timeline (typed form, group 5; scheduler/1 schedule kind): typed tracks of one-shot events at integer ticks, in strictly increasing tick order, at least the track's declared cooldown apart, plus optional fan-buff rows (base + per-fan milli-units against a cap) and optional scheduler/1 evaluation cases (eval_cases, buff_cases) checked against the declared schedule and buff algebra at declaration time. Out-of-order events, cooldown violations, and negative fields are refused (timeline_event_order, timeline_cooldown_violation, timeline_negative_field); a fan buff whose base exceeds its cap is refused (fan_buff_cap_violation).",
            schema(&[project(), ("timeline", o())], &["project", "timeline"]),
        ),
        (
            "declare_skill_tree",
            "Declare a skill tree (typed form, group 5): nodes bought with points, each with a non-negative cost and requirements naming nodes of the same tree. An unknown requirement is refused (skill_node_requirement_unknown); a negative cost is refused (skill_node_cost_invalid).",
            schema(
                &[project(), ("skill_tree", o())],
                &["project", "skill_tree"],
            ),
        ),
        (
            "upsert_quest",
            "Create or update a quest (typed form, group 5): a named quest with an optional cast character, an optional declared flag it requires, an optional calendar gate (min/max ticks), and an optional one-shot scene-unlock grant whose target must be a graph node. Unknown references are refused (unknown_character, undeclared_flag, unknown_node).",
            schema(&[project(), ("quest", o())], &["project", "quest"]),
        ),
        (
            "declare_stage_sequence",
            "Declare a per-character stage sequence (typed form, group 5): a fixed sequence of stages numbered consecutively from 1, each split into exactly two scene-script classes, ending in branching good/fall endings whose targets resolve to graph nodes. A numbering break is refused (stage_sequence_order); an unknown character or ending target is refused (unknown_character, unknown_node).",
            schema(
                &[project(), ("stage_sequence", o())],
                &["project", "stage_sequence"],
            ),
        ),
        // group 6: content and safety systems
        (
            "get_safety",
            "The project's safety document: rating, age gate, content tags, all five surfaces, and the audit result.",
            schema(&[project()], &["project"]),
        ),
        (
            "set_safety_surface",
            "Configure one safety surface (stop, safeword, accessibility, aftercare, purge): presentation, wording, behaviour. Enabled and ungated are managed invariants — the gate refuses any attempt to disable a surface or progression-gate it.",
            schema(
                &[
                    project(),
                    (
                        "surface",
                        en(&["stop", "safeword", "accessibility", "aftercare", "purge"]),
                    ),
                    ("config", o()),
                ],
                &["project", "surface", "config"],
            ),
        ),
        (
            "audit_safety",
            "Run the safety audit alone: every surface present, enabled and ungated, plus the age-gate check for adult ratings.",
            schema(&[project()], &["project"]),
        ),
        // group 7: asset routing and provenance
        (
            "register_asset",
            "Register an asset record: id, kind, SHA-256 content hash, provenance (source required), lane stamp (origin_lane ntranch|qompassai and content_label sfw|nsfw, both required from birth — unlabelled assets are refused), and route_to naming its specialist owner (lumen, torori, ache, neemu, local, unassigned). Records only — Ardor never processes the asset. Kind blueprint_image (M-34, picture-is-the-save) additionally requires palette_groups in the character/1 palette-group shape: groups of exactly {name, base, shade_1, shade_2} with canonical #RRGGBB uppercase hexes, pairwise distinct within a group, group names unique.",
            schema(&[project(), ("asset", o())], &["project", "asset"]),
        ),
        (
            "list_assets",
            "All asset records and asset handoffs.",
            schema(&[project()], &["project"]),
        ),
        (
            "record_asset_handoff",
            "Record that an asset was handed to a specialist (lumen, torori, ache, neemu, slipway) or a registry channel. The asset must be registered first.",
            schema(
                &[project(), ("asset", s_max(64)), ("target", s_max(64))],
                &["project", "asset", "target"],
            ),
        ),
        (
            "register_chain",
            "Register (or update) a keeper chain (keeper-chain 1.0) for a registered asset: the ART-BIBLE field set generalized to Ardor — canon references with hashes, the verbatim prompt pair, model checkpoint + sampler parameters, conditioning entries, seed, ordered finish operations, final-file SHA-256, and the verdict with its ruling reference. New chains register in manual-intake form (session_record state absent-unverified). The asset must exist, of the same kind; a named record_id must be a cast character.",
            schema(&[project(), ("chain", o())], &["project", "chain"]),
        ),
        (
            "list_chains",
            "All keeper chains for a project, with the keeper-chain run count.",
            schema(&[project()], &["project"]),
        ),
        (
            "get_chain",
            "One keeper chain: its stored record, the current completeness validation, and its keeper-chain run records (validation and activation).",
            schema(&[project(), ("chain", s_max(64))], &["project", "chain"]),
        ),
        (
            "run_chain_validation",
            "Run the keeper-chain 1.0 validator over a stored chain and record the run (section 7 conformance): completeness findings, keeper state, refusal codes. Pure reporting — a refused validation is recorded, never hidden.",
            schema(&[project(), ("chain", s_max(64))], &["project", "chain"]),
        ),
        (
            "intake_session_record",
            "Intake a torogao-scene-record/1 session record (JSON wire form) plus the conditioning record Ardor holds for that generation request. The chain's session-record field moves to present-unverified and the record is held by its SHA-256. No Torogao code is linked or consulted; activation is the check.",
            schema(
                &[
                    project(),
                    ("chain", s_max(64)),
                    ("record", o()),
                    ("conditioning", o()),
                ],
                &["project", "chain", "record", "conditioning"],
            ),
        ),
        (
            "activate_chain",
            "Activate a keeper chain (Amendment A1: Ardor-side). The keeper-chain 1.0 validator runs its four legs over what Ardor holds: (a) the session record validates whole against the published torogao-scene-record/1 schema, (b) the recipe's conditioning hash equals the hash derived from the conditioning record on file — never a transcribed value, (c) the chain's final-file hash equals the registered asset's hash, (d) the custody map is well-formed. Pass: the chain is active, its session-record field reads verified with the record's SHA-256, and a conformance run record exists. Any leg failing is a typed refusal and the chain stays in manual-intake form. custody_refusals, when supplied, are recorded verbatim in the chain.",
            schema(
                &[project(), ("chain", s_max(64)), ("custody_refusals", a())],
                &["project", "chain"],
            ),
        ),
        (
            "record_custody_refusal",
            "Record a custody refusal Torogao has issued against a chain's asset, verbatim, in the chain. Ardor records the refusal; no Ardor verb overrides a custody freeze.",
            schema(
                &[project(), ("chain", s_max(64)), ("refusal", s())],
                &["project", "chain", "refusal"],
            ),
        ),
        // group 7b: portrait-lock registry
        (
            "register_portrait",
            "Register a portrait frame in the project's portrait-lock registry (portrait-registry/1). The frame's SHA-256 is recomputed from its bytes on disk — never taken from the caller — an asset record is born with its lane stamp, and the lock-state entry records character, set, status (candidate, working-set or defective), supersedes links, ruling and note. The character must be a cast member. Locked is not a registration status: see lock_portrait.",
            schema(&[project(), ("portrait", o())], &["project", "portrait"]),
        ),
        (
            "lock_portrait",
            "Lock a registered portrait as a character's frame of record, by portrait id or by path. The gate requires the Owner ruling that sets the lock (a ruling object with date and quote) — a lock without one is refused — and refuses defective or already-superseded frames. The character's standing locked/working-set frames are superseded by the locked one.",
            schema(
                &[
                    project(),
                    ("character", s_max(64)),
                    ("portrait", s_max(64)),
                    ("path", s()),
                    ("ruling", o()),
                ],
                &["project", "character"],
            ),
        ),
        (
            "get_portrait_lock",
            "One character's portrait-lock state: her current frame (locked if one stands, else working-set) and every registered frame, each pin re-verified against the file on disk. Given a path instead, the registry's verdict for that frame: current, superseded (naming the successor), defective, or unknown; a byte-identical copy at another path resolves by content.",
            schema(
                &[project(), ("character", s_max(64)), ("path", s())],
                &["project"],
            ),
        ),
        (
            "list_portrait_locks",
            "The portrait-lock manifest: every cast member's current frame (locked if one stands, else working-set) with SHA-256 pins re-verified against the files on disk, plus registry counts by status and the set vocabulary.",
            schema(&[project()], &["project"]),
        ),
        (
            "list_portrait_history",
            "A character's full portrait registry: every registered frame in registration order with its supersession links, rulings, notes, and pins re-verified against the files on disk.",
            schema(
                &[project(), ("character", s_max(64))],
                &["project", "character"],
            ),
        ),
        // group 8: playtest and QA
        (
            "run_playtest",
            "Generate a playthrough under a seed AND record the run (hash, step count, stop reason) in the project's QA document for later replay verification.",
            schema(
                &[project(), ("seed", i64()), ("max_steps", i64())],
                &["project"],
            ),
        ),
        (
            "verify_replay",
            "Regenerate a recorded run from its seed and compare hashes: proof the authored graph still replays byte-identically.",
            schema(&[project(), ("run", s_max(64))], &["project", "run"]),
        ),
        (
            "add_screenshot_spec",
            "Record a screenshot specification (id, node, viewport, notes) for store/listing capture. The node must exist.",
            schema(&[project(), ("spec", o())], &["project", "spec"]),
        ),
        (
            "record_defect",
            "Record a QA defect (id, title, severity low/medium/high/critical, optional node and detail).",
            schema(&[project(), ("defect", o())], &["project", "defect"]),
        ),
        (
            "list_defects",
            "Defect records, optionally filtered by status (open matches records with no status yet).",
            schema(&[project(), ("status", s_max(32))], &["project"]),
        ),
        // group 9: channel registry + release handoff
        (
            "list_channels",
            "The channel-target registry: every English-language adult distribution channel with platforms, content policy, automation class, artifact requirements, handoff executor, auth kind, and live-verification status.",
            schema(&[], &[]),
        ),
        (
            "get_channel",
            "One channel's full registry record, including its credential/auth record.",
            schema(&[("channel", s_max(64))], &["channel"]),
        ),
        (
            "prepare_handoff",
            "Prepare a release handoff record for a channel. The gate refuses when: the channel is unknown or flagged, artifacts are missing or lack SHA-256 digests, no verified channel account exists (group 10), or the safety audit fails. Ardor prepares the record; the channel's executor performs the release.",
            schema(
                &[project(), ("channel", s_max(64)), ("artifacts", a())],
                &["project", "channel", "artifacts"],
            ),
        ),
        (
            "list_handoffs",
            "All prepared release handoffs for a project.",
            schema(&[project()], &["project"]),
        ),
        (
            "web_package",
            "Package a web bundle (estate-web-bundle/1) for a project: validate the hero GLB and the game directory (game.js + level.json), drive the in-tree packager (web/kit/package-game.mjs -- the estate WebGPU kit folded into this tree, Owner ruling 2026-12-27; the kit argument overrides its directory), and return its manifest. An output build: the project record is not modified. Refusals: web_kit_missing (no packager at the kit directory), web_input_missing (a named input does not exist), web_package_failed (node failed to start, or the packager exited non-zero with its stderr carried), web_manifest_invalid (the packager's stdout was not its manifest JSON).",
            schema(
                &[
                    project(),
                    ("glb", s()),
                    ("game", s()),
                    ("out", s()),
                    ("title", s_max(200)),
                    ("kit", s()),
                    ("force", json!({"type": "boolean"})),
                ],
                &["project", "glb", "game", "out"],
            ),
        ),
        // group 10: channel credentials and sessions
        (
            "register_channel_account",
            "Register a channel account as a credential REFERENCE: channel, account identity, the channel's real credential kind, and store_ref naming where the value lives (primo pass path or Secure Vault entry). Values are refused — anything shaped like a raw secret, or under a secret-named field, fails the gate.",
            schema(&[("record", o())], &["record"]),
        ),
        (
            "list_channel_accounts",
            "All channel account records (references and status only), optionally filtered by channel. Pass now (ISO timestamp) to evaluate expiry.",
            schema(&[("channel", s_max(64)), ("now", s_max(40))], &[]),
        ),
        (
            "get_channel_account",
            "A channel's registry + auth record together with its account records and statuses.",
            schema(&[("channel", s_max(64)), ("now", s_max(40))], &["channel"]),
        ),
        (
            "record_auth_verification",
            "Record a verification attestation for an account: result (verified/failed), method, verified_at (ISO timestamp), optional detail. The probe itself runs on the value holder's side; Ardor records the outcome, never the value.",
            schema(
                &[
                    ("account_id", s_max(160)),
                    ("result", en(&["verified", "failed"])),
                    ("method", s_max(200)),
                    ("verified_at", s_max(40)),
                    ("detail", s_max(500)),
                ],
                &["account_id", "result", "method", "verified_at"],
            ),
        ),
        (
            "credential_status",
            "Per-channel credential rollup over the whole registry: auth kind, best status (verified/unverified/expired/missing), and the account records. Pass now (ISO timestamp) to evaluate expiry and rotation.",
            schema(&[("channel", s_max(64)), ("now", s_max(40))], &[]),
        ),
        (
            "probe_channel_auth",
            "Describe a channel's verification probe (e.g. itch.io key validation, Patreon token validation) and its current attested status. Ardor holds no value, so the probe executes on the estate-store side; this tool returns the specification, not a value.",
            schema(&[("channel", s_max(64))], &["channel"]),
        ),
        (
            "publish_preflight",
            "The publish preflight for a project + channel: channel known and verified, safety audit green, auth registered, verified, and (when now is supplied) unexpired — each as a named check.",
            schema(
                &[project(), ("channel", s_max(64)), ("now", s_max(40))],
                &["project", "channel"],
            ),
        ),
        // group 11: colour measurement (M-2)
        (
            "colour_sample",
            "Measure one frame's colour (read-only): background corner RGB, per-region patch HSV (mean per-pixel HSV, the judged-picks method), and iris annulus readings (circular-median hue, median saturation, median R-B — the separation axis is saturation/blue-share, not hue). Geometry is per-game config: inline regions/iris_centres, a config presets document, or a built-in preset (moondeep) + character + set names (patch_set default judged, iris_set default c1). Numbers replicate the ardor-colour CLI so cross-set tables compare.",
            schema(
                &[
                    ("image", s()),
                    region_list(),
                    centre_list("iris_centres"),
                    ("preset", s()),
                    ("character", s()),
                    ("patch_set", s()),
                    ("iris_set", s()),
                    ("config", o()),
                    ("iris_rule", o()),
                ],
                &["image"],
            ),
        ),
        (
            "colour_drift",
            "Signed colour drift between a judged base frame and a candidate (read-only): per-region d_hue wrapped to [-180, 180), d_sat, d_val, and iris drift with amber_ward (hue moved toward the 35-degree candle-amber pole), each flagged against thresholds — {warn_hue_deg, warn_sat, warn_val}: a number to set, null to disable; defaults are the 2026-11-27 screen values (hue 15, sat 0.25, val off). Same geometry config as colour_sample.",
            schema(
                &[
                    ("base", s()),
                    ("candidate", s()),
                    region_list(),
                    centre_list("iris_centres"),
                    ("preset", s()),
                    ("character", s()),
                    ("patch_set", s()),
                    ("iris_set", s()),
                    ("config", o()),
                    ("iris_rule", o()),
                    ("thresholds", o()),
                ],
                &["base", "candidate"],
            ),
        ),
        (
            "colour_lock",
            "Colour correction beside the colour_drift ruler (sprite-forge M07): shift a candidate frame's per-region patch colours onto a judged base frame's, using the same preset geometry as colour_sample/colour_drift, and write the corrected frame to output. The report carries each region's mean-RGB distance before and after, in the ruler's own terms. A candidate already on the base's colours is written back unchanged.",
            schema(
                &[
                    ("base", s()),
                    ("candidate", s()),
                    ("output", s()),
                    region_list(),
                    centre_list("iris_centres"),
                    ("preset", s()),
                    ("character", s()),
                    ("patch_set", s()),
                    ("iris_set", s()),
                    ("config", o()),
                ],
                &["base", "candidate", "output"],
            ),
        ),
        (
            "pupil_screen",
            "The glowing-pupil screen (read-only): per-eye pupil-disc median V and dark-core fraction (share of disc pixels with V <= dark_v_max). Verdict GLOWING iff every eye's dark fraction <= dark_fraction_max AND the mean median-V >= mean_median_val_min; rule overrides the calibrated defaults (disc_radius 8, dark_v_max 0.25, dark_fraction_max 0.01, mean_median_val_min 0.66). Centres inline via pupil_centres or via preset/config + character (+ pupil_set, default c1). A screen, not a verdict — the Owner's eye decides.",
            schema(
                &[
                    ("image", s()),
                    centre_list("pupil_centres"),
                    ("preset", s()),
                    ("character", s()),
                    ("pupil_set", s()),
                    ("config", o()),
                    ("rule", o()),
                ],
                &["image"],
            ),
        ),
        // group 12: sheet building + clip verification (media files)
        (
            "sheet_build",
            "Build a contact sheet from panel stills: every panel sits under a caption band naming it and its Rule-9 class (fixture/construction/finished/candidate...). Modes: row (one native-resolution strip) and cast (grid upscaled by the preset's cast scale). Layout constants come from a named per-game preset (default moondeep). Writes a PNG master plus the preset's chat and phone JPEG derivatives (moondeep: 4800px q90 and 2600px q90), and returns their paths, dimensions and sha256; sidecar=true also writes the kit-compatible provenance JSON. Refusals (empty class/label, missing panel, oversized spec) happen before anything is written.",
            schema(
                &[
                    ("mode", en(&["row", "cast"])),
                    (
                        "panels",
                        json!({
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 64,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "path": s(),
                                    "class": s(),
                                    "label": s(),
                                },
                                "required": ["path", "class", "label"],
                                "additionalProperties": false,
                            },
                        }),
                    ),
                    ("out", s()),
                    ("dir", s()),
                    ("preset", s()),
                    ("cols", i64()),
                    ("scale", i64()),
                    ("pad", i64()),
                    ("gap", i64()),
                    ("band", i64()),
                    ("font_size", i64()),
                    ("sidecar", json!({"type": "boolean"})),
                ],
                &["mode", "panels", "out"],
            ),
        ),
        (
            "clip_verify_freeze",
            "Recompute frozen clips' freeze hashes and compare with the recorded freeze.sha256. The canonical form is torogao-format's h0 canonicalisation (spec of record): the raw clip text with the whole \"freeze\":{...} member removed (preceding comma, or trailing comma when freeze is the first member) and at most one trailing newline stripped. Files are named directly or discovered by walking directories for .json. Pass claim to also check the recomputed hash against an expected value. Per-file pass/mismatch/no_freeze/unreadable plus a summary and ok.",
            schema(
                &[
                    (
                        "paths",
                        json!({"type": "array", "minItems": 1, "items": s()}),
                    ),
                    ("claim", s()),
                ],
                &["paths"],
            ),
        ),
        (
            "clip_verify_bind",
            "Verify bind reports (bind_report.json, named directly or discovered by walking directories): each report's twin frames and loop-closure frames are pixel-diffed and compared against the gates.json claims for the clip (gates.json is searched in the report's directory, its parent, and its grandparent). Unclaimed pairs, missing frames, and reports with no checkable pairs are reported as skipped/unclaimed, never as passes.",
            schema(
                &[(
                    "paths",
                    json!({"type": "array", "minItems": 1, "items": s()}),
                )],
                &["paths"],
            ),
        ),
        (
            "clip_verify_corpus",
            "Run the full clip corpus sweep over files or directories: the freeze check over every .json found plus the bind check over every bind_report.json, with a combined summary and ok. This is the corpus gate a tranche must reproduce (e.g. 33/33 freeze, 64/64 bind).",
            schema(
                &[
                    (
                        "paths",
                        json!({"type": "array", "minItems": 1, "items": s()}),
                    ),
                    ("claim", s()),
                ],
                &["paths"],
            ),
        ),
        (
            "clip_verify_faceparams",
            "Verify estate-faceparams/1 EXTENDED takes (JSONL files named directly): the header's flat face params and its declared groups are checked against the spec of record (the 11 face ids and GROUP_SPEC — pose 33 landmarks x X/Y/Z/V = 132 channels, hand_left/hand_right 21 x X/Y/Z = 63 each; ids, ranges, defaults), every frame's p values and g group channels are range-checked (an absent group is a block not present, never a defect), and gesture events are checked against the closed Gesture Recognizer set (Closed_Fist, Open_Palm, Pointing_Up, Thumb_Down, Thumb_Up, Victory, ILoveYou; hand L/R; score 0..1) — the category \"None\" is never an event and is refused by name (gesture_none_not_event). Returns per-file pass/defects/unreadable with every defect named by code and frame, a summary, and ok. A clean take verifies clean. Verify only: no driving, registry, or injection. Read-only; no store state.",
            schema(
                &[(
                    "paths",
                    json!({"type": "array", "minItems": 1, "items": s()}),
                )],
                &["paths"],
            ),
        ),
        // group 13: rig measurement instruments (M-6)
        (
            "rig_bend_battery",
            "A10.1 bend battery + Step 0 measures on an exported GLB rig, run under the official Blender build. The skeletal instrument is primary; the centroid instrument is reported, never gated (L-01). Flexion is reported anatomically with rest included angles stated (L-02). A direction column (evaluated joint world positions, rest and posed) ships with the magnitudes, and the hinge poses are gated on the sagittal plane, which a mis-axed bone cannot satisfy (L-29). Every primary measure is read by name; a pose whose primary is unreadable fails loudly (L-60). Read-only; mode=measure skips the battery poses.",
            schema(
                &[
                    ("artefact", s()),
                    ("mode", en(&["full", "measure"])),
                    ("frames_dir", s()),
                    ("blender", s()),
                    ("timeout_s", i64()),
                ],
                &["artefact"],
            ),
        ),
        (
            "rig_zone_census",
            "Face-zone and structural census of a rig artefact (.glb or .blend), with an optional pair for the A10.2 one-body proof. Zones derive from the artefact's own rings, never from a morph's name (L-34/L-40, Rule 10). On a .blend the zone truth is read from the artefact's own shape-key deltas by exact ring-slot membership (L-41); the GLB zone census replicates the builder's position frame and is citable for shipped/uncured artefacts. Colour differences compare raw bytes per vertex (L-25). A spec (build record) is required for zone readings. Read-only.",
            schema(
                &[
                    ("artefact", s()),
                    ("pair", s()),
                    ("spec", s()),
                    ("blender", s()),
                    ("timeout_s", i64()),
                ],
                &["artefact"],
            ),
        ),
        (
            "rig_measure_bands",
            "Torso band circumferences at the artefact's true section rows on a GLB: the battery's band_circ replicated exactly (same torso population, window and ellipse) with band centres at row_z x the build record's z_scale. Requires z_scale (argument) or a spec carrying one; it refuses rather than recover a scale from height, which is biased and misplaces the bands (L-27). Default rows are the Fleet-A bust/waist/hip sections; every row ships neighbouring-window population probes so an empty band reads as an instrument miss with evidence (L-44). Read-only.",
            schema(
                &[
                    ("artefact", s()),
                    ("z_scale", json!({"type": "number", "exclusiveMinimum": 0})),
                    ("spec", s()),
                    ("rows", a()),
                    ("blender", s()),
                    ("timeout_s", i64()),
                ],
                &["artefact"],
            ),
        ),
        // group 14: verdict-pack assembly (M-7)
        (
            "verdict_pack_build",
            "Assemble a verdict pack (D-629 format) into out_dir: PACK.md carrying the SHOULD-be-seen statement, the one-sentence stakes line, and one section per item — verdict, measured basis, the item frame under its Rule-9 class caption, and an honest FAIL exemplar beside a failing item where one exists (never fabricated; a failing item without one says so) — plus a machine-readable verdict.json. An item verdict is either asserted (verdict) or derived from a clip_verify run (verify: freeze/bind/corpus over paths, optional claim); asserting a verdict beside a verify block is refused, as are an empty should/stakes/basis, a missing frame, and an out-of-bounds crop (crop is PNG frames only). All refusals happen before anything is written.",
            schema(
                &[
                    ("title", s_max(200)),
                    ("should", s_max(4000)),
                    ("stakes", s_max(500)),
                    ("out_dir", s_max(1000)),
                    (
                        "items",
                        json!({
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 64,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": s(),
                                    "frame": s(),
                                    "frame_class": s(),
                                    "basis": s(),
                                    "verdict": en(&["pass", "fail"]),
                                    "fail_frame": s(),
                                    "verify": {
                                        "type": "object",
                                        "properties": {
                                            "kind": en(&["freeze", "bind", "corpus"]),
                                            "paths": {"type": "array", "minItems": 1, "items": s()},
                                            "claim": s(),
                                        },
                                        "required": ["kind", "paths"],
                                        "additionalProperties": false,
                                    },
                                    "crop": {
                                        "type": "object",
                                        "properties": {
                                            "x": {"type": "integer", "minimum": 0},
                                            "y": {"type": "integer", "minimum": 0},
                                            "w": {"type": "integer", "minimum": 1},
                                            "h": {"type": "integer", "minimum": 1},
                                        },
                                        "required": ["x", "y", "w", "h"],
                                        "additionalProperties": false,
                                    },
                                },
                                "required": ["name", "frame", "frame_class", "basis"],
                                "additionalProperties": false,
                            },
                        }),
                    ),
                ],
                &["title", "should", "stakes", "out_dir", "items"],
            ),
        ),
        // group 15: paint fill + gap census (OpenToonz §2.4)
        (
            "paint_fill",
            "Flood-fill line art with a gap census (write: one output PNG). A pixel of the line image is a barrier when alpha >= 128 and integer luminance <= barrier_max_luminance (default 128). Each point's region is the 4-connected non-barrier set containing it: enclosed regions are painted (in point order) onto the base image (or a transparent canvas), the line art is composited over, and the result is written to out — deterministically, byte-identical for identical inputs. A region that reaches the image edge is NEVER painted; its census entry reports status unclosed with the exact escape points and the gap points (region pixels pinched between barrier pixels on opposing sides — where the fill passed through the line). A point may name a palette style instead of a direct color; a style the palette does not carry is reported as unresolved_style, never defaulted. The result carries the per-point census and the output's sha256.",
            schema(
                &[
                    ("line", s()),
                    ("base", s()),
                    (
                        "points",
                        json!({
                            "type": "array",
                            "minItems": 1,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "x": {"type": "integer", "minimum": 0},
                                    "y": {"type": "integer", "minimum": 0},
                                    "style": s(),
                                    "color": {
                                        "type": "array",
                                        "items": {"type": "integer", "minimum": 0, "maximum": 255},
                                        "minItems": 3,
                                        "maxItems": 4,
                                    },
                                },
                                "required": ["x", "y"],
                                "additionalProperties": false,
                            },
                        }),
                    ),
                    ("palette", o()),
                    ("out", s()),
                    (
                        "barrier_max_luminance",
                        json!({"type": "integer", "minimum": 0, "maximum": 255}),
                    ),
                ],
                &["line", "points", "out"],
            ),
        ),
        // group 16: 2D scene checks (OpenToonz §2.13)
        (
            "paint_check_gaps",
            "Gap check over a paint document's line layer (read: PNG on the server host). A pixel is a barrier when alpha >= 128 and integer luminance <= barrier_max_luminance (default 128) — the §2.4 census contract shared with paint_fill; a region is the 4-connected non-barrier set containing a point, unclosed when it reaches the image edge. Without points, the whole image is surveyed: every region is censused (size, bounding box, escape points, and gap points — region pixels pinched between barrier pixels on opposing sides, where a fill passes through the line), and the verdict fails when a region that reaches the edge carries gap points (a leak through the line, as opposed to the merely open exterior). With points, each point's region is censused exactly as paint_fill would survey it (status enclosed / unclosed / seed_on_line / seed_outside) and the verdict fails when any point is not enclosed. Nothing is painted; nothing is written. A line image that cannot be read is refused (check_refused), never passed.",
            schema(
                &[
                    ("line", s()),
                    (
                        "points",
                        json!({
                            "type": "array",
                            "minItems": 1,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "x": {"type": "integer", "minimum": 0},
                                    "y": {"type": "integer", "minimum": 0},
                                },
                                "required": ["x", "y"],
                                "additionalProperties": false,
                            },
                        }),
                    ),
                    (
                        "barrier_max_luminance",
                        json!({"type": "integer", "minimum": 0, "maximum": 255}),
                    ),
                ],
                &["line"],
            ),
        ),
        (
            "paint_check_unpainted",
            "Paint check over a paint document's layers (read: line and paint PNGs on the server host). The line image's enclosed regions — 4-connected non-barrier sets that do not reach the image edge, under the §2.4 barrier rule (barrier_max_luminance default 128) — are painting obligations: every pixel inside them whose paint alpha is below min_alpha (default 1, i.e. fully transparent) is censused with its coordinates, per region. The exterior is not an obligation and is never censused; paint under the line is not censused. Line and paint must share dimensions. The verdict fails when any enclosed region holds an unpainted pixel. An image that cannot be read is refused (check_refused), never passed.",
            schema(
                &[
                    ("line", s()),
                    ("paint", s()),
                    (
                        "barrier_max_luminance",
                        json!({"type": "integer", "minimum": 0, "maximum": 255}),
                    ),
                    (
                        "min_alpha",
                        json!({"type": "integer", "minimum": 0, "maximum": 255}),
                    ),
                ],
                &["line", "paint"],
            ),
        ),
        (
            "paint_check_alpha",
            "Transparency check over an image (read: PNG on the server host). Two stray-alpha kinds, each counted exactly and listed with coordinates: partial alpha (0 < alpha < 255 — neither cleanly transparent nor cleanly opaque) and dirty transparency (alpha 0 with non-zero colour, which bleeds the moment anything composites without premultiplying). The verdict fails when either kind is present. An image that cannot be read is refused (check_refused), never passed.",
            schema(&[("image", s())], &["image"]),
        ),
        (
            "paint_check_edit_locality",
            "Edit-locality check over a plate variant (read: base, variant and mask PNGs on the server host; sprite-forge M35). The mask marks the allowed region (alpha >= 128); every pixel where the variant differs from the base is censused as inside or outside the mask, with the out-of-region points listed exactly (capped list, exact count). The verdict fails when any changed pixel lies outside the allowed region — the deterministic proof that a canvas edit stayed where it was allowed to go. Images that cannot be read, or that disagree on dimensions, are refused (check_refused), never passed.",
            schema(
                &[("base", s()), ("variant", s()), ("mask", s())],
                &["base", "variant", "mask"],
            ),
        ),
        (
            "vector_check_styles",
            "Style-reference check over a lumen-vector-level/1 document (read: JSON on the server host). Every stroke's style binding is censused against the palette the level defines: duplicate style ids (the format's LVL-202 defect) and every unresolved reference — stroke index and style id — are listed, not just the first (the format loader's LVL-201 refusal stops at one). The verdict fails when either census is non-empty. A document the check cannot read — missing, not JSON, a different format stamp, a misshapen palette or stroke list — is refused (check_refused), never passed.",
            schema(&[("level", s())], &["level"]),
        ),
        // group 17: VN / investigation authoring (AGW P3-2)
        (
            "vn_chapter_summary",
            "Chapter-end decision summary (read-only): build one chapter's player-facing recap from the choices recorded for it — choice ids, prompts, and taken branches in authored order. The verdict fails naming duplicate choice ids, a choice belonging to a different chapter, and any choice with no taken branch recorded.",
            schema(
                &[("chapter", s()), ("choices", a())],
                &["chapter", "choices"],
            ),
        ),
        (
            "vn_episode_entry",
            "Episode-entry start (read-only): compute the start state for entering a serially published VN at target_episode — route-state entry_defaults merged in episode order from every episode up to the target, with the applied and skipped episodes listed. Episode orders must be contiguous from 1 and ids unique, or the call is refused: a gap would silently lose a missing episode's defaults.",
            schema(
                &[("episodes", a()), ("target_episode", s()), ("route", s())],
                &["episodes", "target_episode"],
            ),
        ),
        (
            "vn_branch_flowchart",
            "Branching flowchart census (read-only): over an authored node graph and the nodes a player has visited, list the missed branches (edges from visited into unvisited nodes, optionally filtered to one chapter) and the chapters holding them, as the chapter-replay list. The verdict fails naming edges to undeclared nodes, visited ids that are not nodes, duplicate nodes, and a chapter filter that matches nothing.",
            schema(
                &[("nodes", a()), ("visited", a()), ("chapter", s())],
                &["nodes"],
            ),
        ),
        (
            "vn_case_mode",
            "Dual solve modes over the same case data (read-only). Story mode returns the authored solution walk (every required fact in order). Detective mode scores the player's deductions against the case: the verdict fails naming every required fact not deduced and every deduced fact the case does not contain.",
            schema(
                &[
                    ("mode", en(&["story", "detective"])),
                    ("case", o()),
                    ("deductions", a()),
                ],
                &["mode", "case"],
            ),
        ),
        (
            "vn_evidence_present",
            "Evidence-presentation interrogation (read-only): present one clue object to one character — the clue carries its scene unlock and that character's reaction. Interrogation is threshold-gated: with pressure below threshold the verdict is blocked and nothing is extracted. Unknown evidence, or a character the clue holds no reaction for, is refused.",
            schema(
                &[
                    ("evidence", a()),
                    ("present", o()),
                    ("pressure", i64()),
                    ("threshold", i64()),
                ],
                &["evidence", "present", "pressure", "threshold"],
            ),
        ),
        (
            "vn_deduction_assemble",
            "Assembled-deduction finale over tripartite clue links (read-only): nodes are typed person/event/place, each link between two nodes renders as a reconstruction vignette, and the player's proof (an ordered list of node ids asserted as proven) is checked — every proof node must be linked at least once and the proof must cover every required kind. The verdict fails naming undeclared link targets, self-links, unlinked proof nodes, and missing required kinds.",
            schema(
                &[
                    ("nodes", a()),
                    ("links", a()),
                    ("proof", a()),
                    ("required_kinds", a()),
                ],
                &["nodes", "proof"],
            ),
        ),
        (
            "vn_relationship_define",
            "Relationship-definition parameter (read-only): generate scene framing from the relationship the player declared up front. Scene templates use {label}, {address}, and {reference} placeholders filled from the declared terms; a template using a term the declaration does not supply, or any placeholder left unresolved, fails by name — framing is never silently half-generated.",
            schema(
                &[("relationship", o()), ("scenes", a())],
                &["relationship", "scenes"],
            ),
        ),
        (
            "vn_key_phrase_use",
            "Key-phrase inventory (read-only): spend one overheard key phrase from the player's inventory to open its character-specific line. Phrases are consumable — a phrase already spent, not held, or not keyed to the named character fails by name, and the remaining inventory rides back either way. Unknown phrase ids are refused.",
            schema(
                &[
                    ("phrases", a()),
                    ("inventory", a()),
                    ("spent", a()),
                    ("use", o()),
                ],
                &["phrases", "use"],
            ),
        ),
        // group 18: game-system pattern evaluators (AGW P3-3,
        // origin_lane agw-review-20261201). Read-only pure
        // evaluators: the whole game configuration is arguments.
        (
            "photo_score_submission",
            "Photography scoring + encyclopaedia submission loop (read-only, SFW mechanism): score one shot (sharpness, subject fraction, distance, natural behaviour; occlusion -25) against min_score (default 60), judge suitability, and fold a suitable shot into the catalogue, returning exact completion counts. A shot of a species outside the catalogue is refused (unknown_species).",
            schema(
                &[
                    ("shot", o()),
                    ("catalogue_species", a()),
                    ("submitted_species", a()),
                    ("min_score", i64()),
                ],
                &["shot", "catalogue_species"],
            ),
        ),
        (
            "exploration_economy_plan",
            "Exploration-economy gating loop (read-only, SFW mechanism): sell the artifact haul, then deterministically craft traversal tools (ascending id order, prerequisites first) while funds last, and report which areas unlock, which stay locked, and exactly which tools each locked area is missing.",
            schema(
                &[
                    ("currency", i64()),
                    ("artifacts", a()),
                    ("tools", a()),
                    ("areas", a()),
                ],
                &["tools"],
            ),
        ),
        (
            "race_run_sequence",
            "Race as a timed choice sequence (read-only): per segment a correct decision inside its window scores 50 and a shift scores up to 50 by distance from the ideal shift point within tolerance; standings and winner are computed against rival scores, and an optional bet (stake, odds_bp) pays out only when the backed entrant wins.",
            schema(
                &[
                    ("segments", a()),
                    ("inputs", a()),
                    ("rivals", a()),
                    ("bet", o()),
                ],
                &["segments", "inputs"],
            ),
        ),
        (
            "conversion_plan",
            "Two-phase resource conversion (read-only): apply conversion recipes in authored order against the phase-1 inventory (e.g. combat loot); each recipe runs as many full times as its inputs allow, consumes them, and adds outputs that may feed later recipes. Returns per-recipe runs, remaining inventory, and revenue.",
            schema(
                &[("inventory", o()), ("recipes", a())],
                &["inventory", "recipes"],
            ),
        ),
        (
            "minigame_autoclear",
            "Minigame auto-clear at best record (read-only anti-grind rule): after at least one manual completion, auto-clear pays best_record * rate (optionally capped); with no manual completion it is unavailable and pays 0. The payout basis is the best record only — a later worse run never lowers it.",
            schema(
                &[
                    ("minigame", s_max(64)),
                    ("manual_plays", i64()),
                    ("best_record", i64()),
                    ("rate", i64()),
                    ("cap", i64()),
                ],
                &["minigame", "manual_plays", "best_record"],
            ),
        ),
        // group 20: editor session brokering (ardor T2) — ardor
        // reaches into a live Godot editor session for one of its
        // titles: the read-only query surface of
        // estate-editor-session/1 plus the named-command surface
        // of estate-editor-command/1 (the only mutation path; see
        // ardor/contracts/ and ardor/godot/). editor_session_execute
        // runs ardor's write gate first: a canon-touching batch
        // without a ruling_ref is refused canon_gate_required
        // before anything is forwarded.
        (
            "editor_session_describe",
            "Describe a live Godot editor session for a title: returns both bindings' describe results (the read-only estate-editor-session/1 query surface and the estate-editor-command/1 named-command surface, with contract freeze hashes and the command vocabulary). project_dir is the Godot project directory; the editor must be open with the ardor session plugins enabled. Read-only.",
            schema(&[("project_dir", s())], &["project_dir"]),
        ),
        (
            "editor_session_query",
            "Run one read-only query op against the live editor session (estate-editor-session/1: session.describe, session.ping, godot.scenes.list, godot.scene.current, godot.nodes.tree, godot.node.properties, godot.resources.list, godot.resource.properties, godot.project.settings). Any other op is refused unknown_op here — mutations exist only as named commands via editor_session_execute.",
            schema(
                &[("project_dir", s()), ("op", s()), ("args", o())],
                &["project_dir", "op"],
            ),
        ),
        (
            "editor_session_execute",
            "Execute a batch of named commands (estate-editor-command/1) against the live editor session: node.set_property, node.add_child, node.remove, node.rename, node.reparent, project.set_setting. Each command is an object {name, args} exactly as the contract defines (for example {\"name\": \"node.set_property\", \"args\": {\"path\": ..., \"property\": ..., \"value\": ...}}). The batch is transactional and lands as ONE composite entry on the editor's inspectable command stack (one undo step). dry_run validates and reports before/after values without applying. Canon gate: a batch touching canon (a project.set_setting command, or a node at/under a canon root from the project's ardor_command/canon_roots setting) requires ruling_ref or is refused canon_gate_required at ardor's gate before forwarding; the binding enforces the same rule at its own gate.",
            schema(
                &[
                    ("project_dir", s()),
                    ("commands", a()),
                    ("dry_run", json!({"type": "boolean"})),
                    ("ruling_ref", s()),
                ],
                &["project_dir", "commands"],
            ),
        ),
        (
            "editor_session_undo",
            "Undo the most recent applied command batch on the editor session's command stack (one composite entry, exact before-values restored). Refused nothing_to_undo at the bottom of the stack.",
            schema(&[("project_dir", s())], &["project_dir"]),
        ),
        (
            "editor_session_redo",
            "Redo the next undone command batch on the editor session's command stack. Refused nothing_to_redo at the top of the stack.",
            schema(&[("project_dir", s())], &["project_dir"]),
        ),
        (
            "editor_session_stack",
            "Read the editor session's command stack: every entry (batch name, ruling reference, full command data with captured before/after values) plus the undo/redo cursor. Read-only; the stack is the session's edit-history artefact.",
            schema(&[("project_dir", s())], &["project_dir"]),
        ),
        // group 21: localization — server-held workspaces over
        // a game build root: carrier census, string inventory,
        // glossary, local-engine translation/OCR jobs on the
        // Tasks store, XUnity pack assembly, coverage. Engines
        // are configured LOCAL commands only (design §1.4 fence).
        (
            "loc_open",
            "Open a localization workspace over a game build root: records the engine fingerprint (Unity Mono / Unity IL2CPP / Unity / other) from build evidence and holds census, inventory, glossary, translations, image and artifact ledgers, and jobs server-side under the workspace id. Reopening an existing workspace refreshes the root and fingerprint and keeps its ledgers.",
            schema(
                &[("workspace", s_max(64)), ("build_root", s())],
                &["build_root"],
            ),
        ),
        (
            "loc_intake_cue",
            "Register a fathom extraction-close cue as a census-pending work item in the workspace (design §2.4): programme, line, slug, placed_path, census summary, engine fingerprint, s3_status. Idempotent per (programme, line) — a replay returns the existing item unchanged. Backed by the Tasks store; NEVER auto-starts census, translation, or any job.",
            schema(
                &[
                    ("workspace", s_max(64)),
                    ("programme", s()),
                    ("line", i64()),
                    ("slug", s()),
                    ("placed_path", s()),
                    ("census", o()),
                    ("engine", s()),
                    ("s3_status", s()),
                ],
                &[
                    "workspace",
                    "programme",
                    "line",
                    "slug",
                    "placed_path",
                    "census",
                    "engine",
                    "s3_status",
                ],
            ),
        ),
        (
            "loc_intake_scan",
            "Scan the fathom translation-cue spool ($XDG_DATA_HOME/ardor/translation-cues/ by default, cue-<line>-<slug>.json files) and materialize one ardor-translation-work/1 work item per valid cue (format fathom-translation-cue/1 exact, required fields present, s3_status CLEARED, cue_id recomputed and matched -- an integrity failure is refused by name). Work items land in the shared translation-work store at intake/census-pending; the intake NEVER auto-starts translation. Optional spool_dir / work_dir override the defaults under the server home. Returns ingested, already_present, conflicts, and refused (file + code + message each); same cue_id is already_present and a different cue_id for a slug is a conflict -- existing work items are never overwritten.",
            schema(&[("spool_dir", s()), ("work_dir", s())], &[]),
        ),
        (
            "loc_census",
            "Filesystem text-carrier census over a build root (the workspace's root, an explicit root, or a cue's placed_path — which advances that cue's stage to censused): Managed/*.dll assemblies, *_Data/*.assets + .resS serialized assets, loose text files, texture-bearing files — classified, counted, and totalled in bytes, with the engine fingerprint. Classifies and counts only; it does not parse Unity serialization.",
            schema(
                &[("workspace", s_max(64)), ("root", s()), ("cue_id", s())],
                &["workspace"],
            ),
        ),
        (
            "loc_inventory_import",
            "Import a string-inventory workbook (script-produced JSON): entries {id, source, carrier, scope, object_path, occurrences}. The whole workbook validates before anything lands; re-import refreshes source-side fields and keeps each entry's translation state. Returns reconciling totals by carrier, scope and status.",
            schema(
                &[("workspace", s_max(64)), ("entries", a())],
                &["workspace", "entries"],
            ),
        ),
        (
            "loc_inventory",
            "Inventory totals plus a slice of the entries, optionally filtered by carrier, scope, or translation status (missing / draft / reviewed).",
            schema(
                &[
                    ("workspace", s_max(64)),
                    ("carrier", s()),
                    ("scope", s()),
                    ("status", en(&["missing", "draft", "reviewed"])),
                ],
                &["workspace"],
            ),
        ),
        (
            "loc_glossary_set",
            "Lock glossary entries into the workspace: {source, target, note} — the source term's one sanctioned target rendering. Upserts by source term.",
            schema(
                &[("workspace", s_max(64)), ("entries", a())],
                &["workspace", "entries"],
            ),
        ),
        (
            "loc_glossary_check",
            "Scan translated inventory entries against the locked glossary: every entry whose source contains a glossary term but whose target lacks the sanctioned rendering is a named violation. Verdict pass/fail rides back with the violations.",
            schema(&[("workspace", s_max(64))], &["workspace"]),
        ),
        (
            "loc_translate_job",
            "Translation job over the workspace's untranslated entries (optionally one scope) via a configured LOCAL engine command (stdin/stdout line protocol: id<TAB>source -> id<TAB>target). A Tasks handle is created before the work runs and the job id rides in the ordinary result (in-band degradation). Engine output lands as DRAFT only — never reviewed. An unconfigured or non-translate engine is a named refusal.",
            schema(
                &[("workspace", s_max(64)), ("engine", s()), ("scope", s())],
                &["workspace", "engine"],
            ),
        ),
        (
            "loc_job_status",
            "In-band status view of one job in the Tasks store (any client, Tasks-negotiating or not): status, stage, terminal flag. The workspace argument also searches that workspace's own job and cue records.",
            schema(&[("workspace", s_max(64)), ("job_id", s())], &["job_id"]),
        ),
        (
            "loc_job_result",
            "In-band result of one job in the Tasks store: the completed job's result payload, or its error, or its live status while it runs.",
            schema(&[("workspace", s_max(64)), ("job_id", s())], &["job_id"]),
        ),
        (
            "loc_translation_set",
            "Set one inventory entry's translation. reviewed=true marks it REVIEWED — review marking lives here (and in loc_translations_import); engine jobs can never produce it. Without the flag the entry lands as draft.",
            schema(
                &[
                    ("workspace", s_max(64)),
                    ("id", s_max(64)),
                    ("target", s()),
                    ("reviewed", json!({"type": "boolean"})),
                ],
                &["workspace", "id", "target"],
            ),
        ),
        (
            "loc_translations_import",
            "Import a reviewed-translation workbook: entries {id, target} land REVIEWED (a review path, design §1.3). Unknown ids are reported back as rejected, never silently dropped.",
            schema(
                &[("workspace", s_max(64)), ("entries", a())],
                &["workspace", "entries"],
            ),
        ),
        (
            "loc_ocr_image",
            "OCR one image via a configured local OCR command (the named engine, or the first ocr-kind engine). The image's SHA-256 is recomputed from its bytes and ledgered in the workspace; the reading lands UNVERIFIED under the hallucination gate — the tooling never feeds it into a translation job silently.",
            schema(
                &[("workspace", s_max(64)), ("image", s()), ("engine", s())],
                &["workspace", "image"],
            ),
        ),
        (
            "loc_image_pipeline_job",
            "Batch image pipeline over a directory (Tasks-augmented, handle created before work): the configured stage commands run in order — detect, ocr, translate, inpaint, typeset — each stage an operator-configured local command; translation consumes the image's own OCR text by name. Every image is ledgered by SHA-256 with its stages and stays needs_review until a human-facing review clears it.",
            schema(
                &[("workspace", s_max(64)), ("dir", s())],
                &["workspace", "dir"],
            ),
        ),
        (
            "loc_artifact_register",
            "Ledger an artifact (extracted texture, override texture, pack, workbook) in the workspace by path + kind, with its SHA-256 recomputed from the file's bytes — never taken from the caller.",
            schema(
                &[("workspace", s_max(64)), ("path", s()), ("kind", s())],
                &["workspace", "path", "kind"],
            ),
        ),
        (
            "loc_pack_xunity",
            "Assemble the XUnity pack from the translation store: the AutoTranslator translation file (exact source=target lines, {0} templates as extracted), a BepInEx config with live MT off (no endpoint, fallback disabled), and a pack manifest (counts by status, inventory SHA-256, gaps). Packs REVIEWED entries by default; drafts require include_drafts and the manifest states it. Refuses on incomplete player-facing coverage unless allow_partial — the manifest states the gap either way.",
            schema(
                &[
                    ("workspace", s_max(64)),
                    ("out_dir", s()),
                    ("include_drafts", json!({"type": "boolean"})),
                    ("allow_partial", json!({"type": "boolean"})),
                ],
                &["workspace", "out_dir"],
            ),
        ),
        (
            "loc_coverage",
            "Coverage verification over the workspace inventory: every entry accounted by status, carrier and scope; template integrity — {0} placeholders and TMP rich-text tags must match between source and target, a mismatch is a defect, not a warning; overflow flags for entries whose target/source character ratio exceeds overflow_ratio (default 1.5).",
            schema(
                &[
                    ("workspace", s_max(64)),
                    (
                        "overflow_ratio",
                        json!({"type": "number", "exclusiveMinimum": 0}),
                    ),
                ],
                &["workspace"],
            ),
        ),
        // group 22: scene building (3D) — server-held
        // scene-3d/1 documents: open, edit-as-data, fail-closed
        // validation, and Tasks-backed build jobs whose
        // render_still step runs a CONFIGURED local command
        // (scene-engines.json) and degrades in-band when none
        // is configured. Ardor builds the document; it does
        // not render.
        (
            "scene_build_open",
            "Open a scene-3d/1 document in the project store: create a blank scene, instantiate a shipped scaffold (staging-lounge, tutorial-overlay, cel-stage) with named parameter substitution, or author from an explicit document. The document validates fail-closed before it lands; a refused document leaves the store untouched. Returns the scene handle plus a summary. Reopening a held scene returns it unchanged.",
            schema(
                &[
                    ("scene", s_max(64)),
                    (
                        "scaffold",
                        en(&["staging-lounge", "tutorial-overlay", "cel-stage"]),
                    ),
                    ("title", s()),
                    ("params", o()),
                    ("document", o()),
                ],
                &[],
            ),
        ),
        (
            "scene_build_apply",
            "Apply one named edit to a held scene-3d/1 document, as data: add_node, remove_node, reparent, set_transform, set_light, set_camera, set_active_camera. The edit applies to a copy and commits only when the result validates clean — a refused edit (parent cycle, unknown node, invalid light/camera parameters) leaves the stored document byte-identical.",
            schema(&[("scene", s_max(64)), ("edit", o())], &["scene", "edit"]),
        ),
        (
            "scene_build_check",
            "Fail-closed validation of a held scene (by id) or an explicit document against the scene-3d/1 contract: unknown node kinds, duplicate ids, unknown parents, parent cycles, missing or non-camera active camera, out-of-range light and camera parameters. Returns structured findings, never panics.",
            schema(&[("scene", s_max(64)), ("document", o())], &[]),
        ),
        (
            "scene_build_job",
            "Submit a scene build as a job on the shared MCP Tasks store: a handle is created before the work runs and the job id rides in the ordinary result (in-band degradation). Steps as data: validate, then render_still via the configured local still-renderer command in scene-engines.json (the torogao scene3d-still/env-still path is configuration, not a dependency). With no renderer configured the render step degrades honestly in-band — the job completes marked degraded, never with a fake frame.",
            schema(&[("scene", s_max(64)), ("steps", a())], &["scene"]),
        ),
        (
            "scene_build_job_status",
            "In-band status view of one scene build job in the Tasks store (any client, Tasks-negotiating or not): status, stage, terminal flag.",
            schema(&[("job_id", s())], &["job_id"]),
        ),
        // group 28: OpenSeeFace face-parameter takes (item 2)
        (
            "osf_decode_take",
            "Decode a capture file of concatenated OpenSeeFace protocol frames (1785 bytes each, little-endian) into an estate-faceparams/1 take: header line (format id, OpenSeeFace source block with frame size and mapping gains, the 11-parameter spec) plus one JSON line per frame with the solved ParamAngle/ParamEye/ParamBrow/ParamMouth parameters and an aux block carrying all 14 raw sender features, the eye-open pair and the PnP error. Frames whose sender success flag is 0 emit face:false with the previous parameters held. A capture whose length is not a whole number of frames is refused. With out, the take is also written to that path and its SHA-256 returned; the take, not the camera, is the artefact. Read-only; no store state.",
            schema(
                &[
                    ("capture", s_max(1000)),
                    ("out", s_max(1000)),
                ],
                &["capture"],
            ),
        ),
        (
            "scene_build_job_result",
            "In-band result of one scene build job in the Tasks store: the completed job's step results, or its error, or its live status while it runs.",
            schema(&[("job_id", s())], &["job_id"]),
        ),
        (
            "scene_cel_census",
            "The SK-0702 §9 value census over a rendered PNG (native pngcodec; ardor measures, it does not render): distinct subject values, the top-8 share, and per-material band presence against the cel materials declared by a held scene or an explicit document. PASS = at most 40 distinct subject values, top-8 share at least 0.95, and at least 2 band colours present per declared cel material; a gradient melt is named in the findings. The subject is the pixels differing from the background (the caller's background, else the corners' majority colour). Returns the census with a pass/fail verdict — a failed census is a measurement, not a refusal; an unreadable or non-PNG file refuses.",
            schema(
                &[
                    ("path", s()),
                    ("scene", s_max(64)),
                    ("document", o()),
                    ("background", a()),
                ],
                &["path"],
            ),
        ),
        // Avatar transfer: the folded avatar-transfer-core, a pure
        // document transform — read-only, no decide() gate, no
        // store state (the group-18 pattern).
        (
            "avatar_transfer",
            "Transfer one avatar's setup onto another: hierarchy matching, component and blendshape copy, controller adaptation. Pure document transform over ardor's in-tree avatar-transfer-core; returns the transfer report, the adapted target, and the adapted asset table.",
            schema(
                &[
                    ("assets", json!({"type": "object"})),
                    ("source", json!({"type": "object"})),
                    ("target", json!({"type": "object"})),
                    ("options", json!({"type": "object"})),
                ],
                &["assets", "source", "target"],
            ),
        ),
        // Sprite-motion panel: ardor's in-tree sprite-motion-core
        // as pure document transforms (the group-18 pattern) —
        // the maker console's sprite-motion panel surface:
        // presets, clip sampling, guide evaluation, inspection.
        (
            "sprite_preset_dump",
            "Dump one built-in sprite-motion preset clip (Idle, Walk, Run, Jump, Attack) as a clips document: an array holding the single clip object, in the clip form the sampler and inspector consume.",
            schema(&[("preset", s())], &["preset"]),
        ),
        (
            "sprite_clip_sample",
            "Sample one clip of a clips document (a clip object or an array of clip objects) at a frame index and fractional progress in [0, 1] through the core's Fritsch-Butland between sampler; returns {clip, frame, progress, pose}. Loop wraparound is on unless `loop` is false; `clip_index` selects among clips (default 0).",
            schema(
                &[
                    ("clips", json!({"type": ["object", "array"]})),
                    ("frame", i64()),
                    (
                        "progress",
                        json!({"type": "number", "minimum": 0, "maximum": 1}),
                    ),
                    ("loop", json!({"type": "boolean"})),
                    ("clip_index", i64()),
                ],
                &["clips", "frame", "progress"],
            ),
        ),
        (
            "sprite_guide_eval",
            "Evaluate one channel of an OpenSprite motion-guide document (curves-1) at time `t` seconds through the core's open-track guide evaluation; returns {channel, t, value}.",
            schema(
                &[
                    ("guide", json!({"type": "object"})),
                    ("channel", i64()),
                    ("t", json!({"type": "number"})),
                ],
                &["guide", "channel", "t"],
            ),
        ),
        (
            "sprite_clip_inspect",
            "Summarize a clips document (a clip object or an array of clip objects): per clip its name, fps, frame and channel counts, trim window, and source tag; returns {clips, count}.",
            schema(
                &[("clips", json!({"type": ["object", "array"]}))],
                &["clips"],
            ),
        ),
        // Sprite-motion registry (DESIGN §7): the panel's
        // stateful half. Registrations persist on the project
        // spine through the decide() gate; the manifest is the
        // cross-lane §7 artefact verbatim, and this store is
        // its NSFW-lane home (an sfw entry's home is the
        // meister store; the gate refuses it lane_mismatch).
        (
            "sprite_register",
            "Register one DESIGN §7 sprite-motion manifest {kind, character_id, rig_hash, art_hashes, frozen_clip_hashes, content_label, provenance} for a character in the project's cast, persisted on the project spine as a candidate record: hashes must be sha256 digests, at least one art or frozen-clip hash is required, provenance is required, and the only content label admitted is nsfw (an sfw entry is refused lane_mismatch — its registry home is the meister store). Re-registering the identical manifest is idempotent; a changed one is a conflict, never an overwrite.",
            schema(
                &[("project", s()), ("manifest", json!({"type": "object"}))],
                &["project", "manifest"],
            ),
        ),
        (
            "sprite_get",
            "Read one character's DESIGN §7 sprite-motion registration back from the project spine: the manifest exactly as registered, with its record status; returns {project, character_id, status, manifest}.",
            schema(
                &[("project", s()), ("character_id", s())],
                &["project", "character_id"],
            ),
        ),
        // group 23: shot planning — the anime production
        // workflow spine (shotplan.rs): production state, the
        // step-3 shot table, gate records, and the review-loop
        // protocol, as server-held production documents.
        (
            "shotplan_create",
            "Open a shot-planning production (group 23, the anime production workflow spine): title, fps (default 24), and one identity block per hero — exactly 6 lines (age/build, hair, eyes, clothes top-to-bottom, one odd detail) plus exactly 5 #RRGGBB palette colours per block, refused by name and index when malformed (identity_lines_invalid / identity_palette_invalid). The block is carried byte-identical into every step; identity is never derived from a previous step's output. Optionally fixes the sound grid (bpm, audio_duration_s) before the edit step exists. Returns the production view: nine steps, gates after steps 3, 4, and 5.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("title", s()),
                    ("fps", i64()),
                    ("identity", a()),
                    ("bpm", json!({"type": "number", "exclusiveMinimum": 0})),
                    (
                        "audio_duration_s",
                        json!({"type": "number", "exclusiveMinimum": 0}),
                    ),
                ],
                &["production", "title", "identity"],
            ),
        ),
        (
            "shotplan_shots_set",
            "Set the step-3 shot table of a shot-planning production: shots with seconds, size, camera, novelty, an estate motion route, and hold spans. Routes are LayeredCode, SpecTimeline, and Stage3D only — any other route is refused NoRouteForShot, naming the shot and the route. Hold spans must be contiguous from frame 0 (hold_span_gap) and sum exactly to round(seconds x fps) (hold_sum_mismatch, with the arithmetic in the message). The table locks once step 3 is gated. Returns the per-shot frame accounting.",
            schema(
                &[("production", s_max(64)), ("shots", a())],
                &["production", "shots"],
            ),
        ),
        (
            "shotplan_step_advance",
            "Advance one step (1-9) of a shot-planning production to Approved, strictly in order (step_skip_refused names the earliest unapproved step). Gate steps 3, 4, and 5 approve only with the artefact_ref that was shown and a gate_note (gate_artefact_required / gate_note_required) and record a gate record; step 3 additionally requires the shot table (shots_missing). Step 9 is refused (review_only) — the review loop approves it.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("step", i64()),
                    ("artefact_ref", s()),
                    ("gate_note", s()),
                    ("decided_by", s()),
                ],
                &["production", "step"],
            ),
        ),
        (
            "shotplan_review",
            "Record one review round at step 9 of a shot-planning production: the 13-item checklist, each item Pass, Fail, or NotRun; the weakest things (at most 3); and the evidence strip (strip_ref). Verdict-pack and clip-verify outcomes ride as verdict_refs on the round. The production — and step 9 with it — is Approved only at round >= 3 with zero Fail and zero NotRun; a check not run blocks exactly as a check failed, and the answer names every blocking item.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("items", o()),
                    ("weakest", a()),
                    ("strip_ref", s()),
                    ("verdict_refs", a()),
                ],
                &["production", "items", "strip_ref"],
            ),
        ),
        // group 24: character production — the coordination
        // graph (production.rs): four specialist branches, one
        // writer at a time, per-branch submission and review
        // with matched comparison evidence, and resume from the
        // saved run, as server-held production documents.
        (
            "production_create",
            "Open a character production (group 24, the character-production coordination graph): a title and the character it builds, over the four specialist branches head, body, hair, and garments, all NotStarted, with no writer holding the production. Returns the production view.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("title", s()),
                    ("character", s()),
                ],
                &["production", "title", "character"],
            ),
        ),
        (
            "production_branch_submit",
            "Submit one branch's proposal (an object with a non-empty summary) for review, with the matched comparisons attached (comparison_refs, at least one — a submission without evidence is refused comparison_evidence_required). Branches accept proposals in parallel, but one writer at a time holds the production: while a writer's proposals await review, a write from any other writer is refused writer_conflict, naming the holding writer. An unknown branch is refused branch_unknown. Submission never approves; the branch stands Proposed until production_review decides it.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("branch", s()),
                    ("writer", s()),
                    ("proposal", o()),
                    ("comparison_refs", a()),
                ],
                &[
                    "production",
                    "branch",
                    "writer",
                    "proposal",
                    "comparison_refs",
                ],
            ),
        ),
        (
            "production_review",
            "Decide one Proposed branch of a character production: decision Approve or Reject, with the matched comparison evidence attached (comparison_refs, at least one — a review without evidence is refused comparison_evidence_required). This is the only approval path. A branch that is not Proposed is refused branch_not_proposed. Reject returns the branch to NotStarted; when no branch stands Proposed the writer's hold is released, and when all four branches are Approved the production is Approved. The answer names every branch still blocking approval.",
            schema(
                &[
                    ("production", s_max(64)),
                    ("branch", s()),
                    ("decision", s()),
                    ("comparison_refs", a()),
                    ("decided_by", s()),
                ],
                &["production", "branch", "decision", "comparison_refs"],
            ),
        ),
        (
            "production_resume",
            "Resume a saved character production: returns the persisted coordination graph exactly as saved (the full document as graph, with its status and current writer hold), so a run continues from its saved state. An unknown production is refused production_not_found.",
            schema(&[("production", s_max(64))], &["production"]),
        ),
        // group 25: sprite pipeline sync — the export →
        // register → re-sync loop over assembled sprite sets
        // (spriteship census C5): host file tools over the
        // assembler's manifest + sheet, with the project
        // registry (ardor-sprite-registry/1) as the record.
        (
            "sprite_set_check",
            "Readiness check for an assembled sprite set (group 25): the source directory must hold the assembler's manifest.json and the sheet PNG it names. Verifies the manifest parses, the sheet's SHA-256 and pixel dimensions match the manifest, frame ids are unique, and every frame's cell sits inside the grid with no cell claimed twice. Returns ready with the set id, the sheet record, and the animation list derived from the manifest's role/state groups (fps and loop joined from the frozen spec when a matching *.spec.json travels with the set, null when none does), or ready:false with every failure named. Read-only; writes nothing.",
            schema(&[("source_dir", s())], &["source_dir"]),
        ),
        (
            "sprite_set_register",
            "Export an assembled sprite set into a project and register it (group 25): runs the readiness check first and refuses sprite_set_not_ready — before writing anything — when the set is not ready. Copies the sheet and manifest into <project_dir>/sprites/<set_id>/, each copy hash-verified (a mismatch removes the partial copy and fails sprite_sync_copy_mismatch), and records the set in <project_dir>/sprites/registry.json (ardor-sprite-registry/1: spec and sheet hashes, animations, per-frame hashes, the recorded source_dir, and the file list). Re-registering the identical revision returns status unchanged and writes nothing (a drifted project copy is repaired and reported updated); a differing revision under the same set id is refused sprite_set_already_registered — revisions land through sprite_set_resync.",
            schema(
                &[("project_dir", s()), ("source_dir", s())],
                &["project_dir", "source_dir"],
            ),
        ),
        (
            "sprite_set_resync",
            "Re-sync a registered sprite set from its recorded source directory (group 25): re-checks the source, then copies only the files whose hashes changed (sheet, manifest), deletes files the previous revision recorded that the new revision no longer contains (a renamed sheet), and rewrites the registry entry. Every copy is hash-verified; only files the registry itself recorded are ever deleted. A source identical to the registered revision returns status unchanged and writes nothing. An unregistered set is refused sprite_set_not_registered; a source that fails readiness is refused sprite_set_not_ready with the failures named; a source whose spec_id no longer matches the registration is refused sprite_set_id_mismatch.",
            schema(
                &[("project_dir", s()), ("set_id", s_max(64))],
                &["project_dir", "set_id"],
            ),
        ),
        // group 26: animation-effect authoring — the effect
        // documents of record (animefx.rs): jiggle/1
        // paramblocks, game3d staging effect steps, segments
        // camera shake, the particles/1 spec, and the postfx
        // cue stack, each validated against torogao's own
        // loaders. Pure tools: no store state, no gate.
        (
            "fx_jiggle_author",
            "Author a torogao-jiggle/1 soft-tissue paramblock from its regions (group 26): each region names an anchor bone, its bones, and spring parameters (damping_ratio in (0, 2], response_seconds in [0.05, 10], mass_proxy > 0, amplitude_cap_m >= 0), validated rule-for-rule against torogao-render3d's JiggleSet loader (duplicate_region / empty_region / param_out_of_range refusals, unknown fields denied). Returns the validated document plus each region's derived spring constants (omega, stiffness, damping coefficient). Pure; writes nothing.",
            schema(&[("regions", a())], &["regions"]),
        ),
        (
            "fx_staging_author",
            "Author a game3d/1 staging document (group 26): an id, duration_ticks, and steps over torogao-game3d's closed verb set (play, hitbox_on, hitbox_off, camera, spawn, despawn, event, flag, unflag, hitstop), each step checked against the loader's strict per-verb field sets — an unknown verb is refused unknown_verb by name, and the B5 hitstop step {at, do: hitstop, ticks} freezes animation and staging advance for its ticks. Returns the document with step and hitstop accounting. Pure; writes nothing.",
            schema(
                &[("id", s()), ("duration_ticks", i64()), ("steps", a())],
                &["id", "duration_ticks", "steps"],
            ),
        ),
        (
            "fx_shake_author",
            "Author torogao-segments camera shake data for one segment (group 26): shake_intensity finite and >= 0 (shake_intensity_invalid) and shake_duration_frames within the segment's duration_frames (shake_duration_exceeds_segment), the segments validator's own rules. Shake is segments camera data; game3d staging has no shake verb. Returns the segment camera fragment. Pure; writes nothing.",
            schema(
                &[
                    ("intensity", json!({"type": "number"})),
                    ("duration_frames", i64()),
                    ("segment_duration_frames", i64()),
                ],
                &["intensity", "duration_frames", "segment_duration_frames"],
            ),
        ),
        (
            "fx_particles_author",
            "Author a torogao-particles/1 deterministic particle spec (group 26): the whole spec object, validated rule-for-rule against torogao-particles' loader with its own refusal codes — TG-PART-001 wrong format, TG-PART-002 numeric band, TG-PART-003 shape kind outside the built subset (Donut refused by name), TG-PART-004 any extensions module refused by name, TG-PART-005 malformed over-life key list, TG-PART-006 burst outside the cycle, TG-PART-007 zero direction, TG-PART-008 malformed document or unknown field. Returns the document with loader defaults filled and the shape direction normalised, plus a key/burst census. Pure; writes nothing.",
            schema(&[("spec", o())], &["spec"]),
        ),
        (
            "fx_postfx_author",
            "Author a torogao-postfx cue stack (group 26) from cue lines (name key=value ..., # comments and blank lines ignored): the fifteen named effects (blur, glitch, scanline, vignette_noise, low_res, noise, mosaic, monochrome, sepia, nega_posi_reverse, defocus, chromatic_aberration, darkness, transparency, fill) with the title defaults of record, percent channels in 0..=100 and fill channels in 0..=255; an unknown effect or parameter is refused postfx_cue_invalid with its line number. Returns the stack with every parameter explicit plus the canonical cue text. Pure; writes nothing.",
            schema(&[("lines", a())], &["lines"]),
        ),
        // group 27: param-inject drive profiles — the
        // authoring leg of param-inject/1 (parminject.rs):
        // profile authoring and whole-profile validation
        // against the spec's registry rules and named
        // refusals. Pure tools: no store state, no gate.
        (
            "drive_profile_author",
            "Author a param-inject/1 drive profile (group 27): the plugin manifest (plugin_name, plugin_developer), the granted capability set (create_parameters, inject_parameters, subscribe_events — an unknown capability refuses permission_denied), and custom parameter definitions validated against the spec registry (fixed estate-faceparams/1 built-ins; custom names [A-Za-z0-9_]{1,64} with min < max and default in range, else parameter_invalid; a collision refuses parameter_exists; caps 300 global / 100 per plugin refuse parameter_cap_exceeded), plus an optional declared injection sample (set/add mode, weight in 0..=1 else weight_out_of_range, unknown id refuses parameter_unknown, values clamped to range) under the 1000 ms watchdog. Returns the validated profile artefact plus the resolved default vector in estate-faceparams/1 shape. Pure; writes nothing.",
            schema(
                &[
                    ("plugin_name", s()),
                    ("plugin_developer", s()),
                    ("capabilities", a()),
                    ("custom_parameters", a()),
                    ("injection", o()),
                ],
                &["plugin_name", "plugin_developer", "capabilities"],
            ),
        ),
        (
            "drive_profile_validate",
            "Validate a whole param-inject/1 drive profile (group 27) against the spec: envelope fields, the fixed built-in set present and unaltered (an altered or missing built-in refuses parameter_invalid, a repeated id parameter_exists), custom registry rules and the 300/100 caps (parameter_cap_exceeded), the capability set (permission_denied), watchdog_ms exactly 1000, and any declared injection sample (parameter_unknown / weight_out_of_range). Returns the census and the resolved default vector in estate-faceparams/1 shape. Pure; writes nothing.",
            schema(&[("profile", o())], &["profile"]),
        ),
        // group 29: slide mode + aituber emotion-tag crosswalk —
        // the authoring leg of the aituber-kit mode layer
        // (slidemode.rs): deck validation, a full deck run over
        // the bounded prioritised speak queue, and text-level
        // translation between the aituber tag dialect and item
        // 5's [EMOTION:...] dialect. Pure tools: no store state,
        // no gate.
        (
            "slide_deck_validate",
            "Validate a slide deck (group 29) under the slide mode's load rules and report each slide's narration line (notes if non-empty, else title + body) without presenting it: an empty deck refuses empty_deck and a slide with title, body and notes all empty refuses empty_slide with its index. Pure; writes nothing.",
            schema(&[("slides", a())], &["slides"]),
        ),
        (
            "slide_deck_run",
            "Run a slide deck end to end (group 29): load it (empty deck refuses empty_deck, an all-empty slide refuses empty_slide), traverse strictly in order with each slide's narration enqueued at Normal priority on the bounded prioritised speak queue and popped in order, and finish with the mode's completion event. Returns the utterances in exact slide order with the queue drop count. Pure; writes nothing.",
            schema(&[("slides", a())], &["slides"]),
        ),
        (
            "emotion_translate",
            "Translate spoken text between the aituber emotion-tag dialect ([neutral] [happy] [sad] [angry] [relaxed] [surprised] inline tags) and item 5's [EMOTION:...] closed set (group 29): returns the clean text, the markers at clean-text character offsets with both dialect faces (expression + motion group each selects), and the text re-rendered in the target dialect, offsets preserved. A tag-shaped token outside the dialect's set refuses unknown_tag; an unpaired EMOTION tag on the emotion-to-aituber leg refuses no_counterpart. Pure; writes nothing.",
            schema(
                &[("text", s()), ("from", en(&["aituber", "emotion"]))],
                &["text", "from"],
            ),
        ),
        // group 30: estate-rig/1 rig authoring — the authoring
        // leg of the iki fold-in (estaterig.rs over the in-tree
        // ardor-rig crate): the estate-rig/1 format with its
        // fail-fast path-qualified validator, the deterministic
        // pixel-measurement auto-rigger over role-named PNG
        // layers (sumus C1 layersplit/1's output shape), and the
        // deterministic CPU driven render for pose gates. No
        // image-generation leg, no hosted/paid leg. Pure tools:
        // no store state, no gate; auto_from_layers writes only
        // the caller's named output_path.
        (
            "estate_rig_validate",
            "Validate an estate-rig/1 model (group 30): pass the model object or a model_path to its JSON file. Returns the census when valid; an invalid model refuses rig_invalid with the validator's one path-qualified error (missing role data, a binding/warp naming an undeclared parameter, a keyform value outside its parameter's range, a bottom-row-first warp grid, warp-under-warp, a clipless mask, physics input == output). Pure; writes nothing.",
            schema(&[("model", o()), ("model_path", s())], &[]),
        ),
        (
            "estate_rig_describe",
            "Describe a valid estate-rig/1 model (group 30): canvas, parameters with ranges/defaults, parts with rest boxes, warp stops, bindings, clip masks and deformer links, the deformer and physics census, and the expression/motion/loop summary — the patch-writer's view. A model that fails validation refuses rig_invalid. Pure; writes nothing.",
            schema(&[("model", o()), ("model_path", s())], &[]),
        ),
        (
            "estate_rig_measure_layers",
            "Measure a role-named PNG layer set (group 30) without building a rig: per-layer alpha boxes, alpha-weighted centroids, coverage and cropped-edge flags, the head half-width at the eye row, iris/eye fit findings, the mouth's dark-interior runs, and the fitted-then-clamped turn fits. Layers are {role, path} or {role, png_base64} entries; a bad set refuses rig_invalid by name (missing required role, partial or mixed lip set, size mismatch, zero-alpha layer) and an unreadable layer refuses rig_layer_unreadable. Pure; writes nothing.",
            schema(&[("layers", a())], &["layers"]),
        ),
        (
            "estate_rig_auto_from_layers",
            "Auto-rig an estate-rig/1 model from role-named PNG layers (group 30): deterministic pixel measurement builds triangle grid meshes, a headDeformer + face warp grid with a 2D ParamAngleX x ParamAngleY turn lattice fitted and clamped to the art, eyelid-fold blink warps, iris gaze clipped to the eyes, mouth warps from the measured dark interior, hair spring physics, and the declared expression/motion/loop tables. Returns the model plus a summary (with turn fits and iris findings); output_path also writes the model JSON there. The same layer set always produces byte-identical model JSON. Refusals by name: rig_invalid for a bad layer set, rig_layer_unreadable for an unreadable layer.",
            schema(
                &[("layers", a()), ("name", s()), ("output_path", s())],
                &["layers"],
            ),
        ),
        (
            "estate_rig_render_poses",
            "Render named poses of an estate-rig/1 model (group 30) with the deterministic CPU driven render (bindings, deformer hierarchy, warps, clipping, occlusion): each pose is {name, parameters?, expression?} — an expression name resolves through the model's expression table, explicit parameters win, and a parameter outside its declared range or an unknown expression refuses rig_pose_invalid. Returns one PNG frame per pose (base64) with its sha256 and drawn-pixel count; re-rendering a pose is byte-stable. Pure; writes nothing.",
            schema(
                &[("model", o()), ("model_path", s()), ("poses", a())],
                &["poses"],
            ),
        ),
        (
            "estate_rig_probe",
            "Probe an estate-rig/1 model (group 30): the driven self-check renders the rest pose plus both extremes of every declared parameter and reports folded or degenerate triangles and parts landing wholly out of canvas, by pose and part. A model that fails validation refuses rig_invalid. Pure; writes nothing.",
            schema(&[("model", o()), ("model_path", s())], &[]),
        ),
        // group 31: persona-engine authoring — the authoring
        // leg of the Persona Engine take (persona.rs): ARKit
        // conversion and phoneme baking for authored slices,
        // the frozen persona-emotion/1 spec, and the
        // [EMOTION:…] dialogue mapper. Pure tools.
        (
            "persona_arkit_map",
            "Map one ARKit-52 blendshape frame to the 17 VBridger/Live2D parameters (group 31, SPEC A1 formulas verbatim): exactly 52 finite weights, else arkit_frame_invalid. Returns the parameter vector in estate-faceparams/1 shape with each id's declared min/max/default. Pure; writes nothing.",
            schema(&[("weights", a())], &["weights"]),
        ),
        (
            "persona_phoneme_bake",
            "Bake timed VBridger mouth-pose frames for an authored dialogue slice (group 31, SPEC A2): tokens of {phonemes, start_ts, end_ts} are split char by char (stress marks skipped, unknown phonemes fall back to the Neutral pose), each token's duration split evenly, poses from the frozen 47-entry Misaki table consumed from ITEM5-SPEC.json. A reversed token refuses lipsync_invalid. Returns estate-faceparams/1 frames. Pure; writes nothing.",
            schema(&[("tokens", a())], &["tokens"]),
        ),
        (
            "persona_emotion_spec_author",
            "Author the frozen persona-emotion/1 spec (group 31, SPEC B): the closed 17-tag table (tag -> expression, motion_group), hold_seconds 3.0, neutral revert (neutral / Talking); an optional tags array selects a subset — an unknown or duplicate tag refuses persona_spec_invalid. Returns the spec plus the sha256 over its canonical bytes, which is the spec's identity. Pure; writes nothing.",
            schema(&[("tags", a())], &[]),
        ),
        (
            "persona_emotion_spec_validate",
            "Validate a persona-emotion/1 spec document (group 31, SPEC B) against the closed set: format id, required fields, hold_seconds > 0, the frozen neutral, no duplicate tags, no tag outside the closed 17, and no mapping that differs from the frozen table — every failure refuses persona_spec_invalid (a spec given as a string is parsed first, so malformed JSON names the fault). Returns the tag count and the spec's canonical sha256. Pure; writes nothing.",
            schema(&[("spec", o())], &["spec"]),
        ),
        (
            "persona_emotion_map",
            "Map [EMOTION:…] tags in authored dialogue text (group 31, SPEC B): strips every tag, records each tag's character offset in the cleaned text (an empty tag is skipped with a warning), and — given segments of per-token {text, whitespace, start_ts} — resolves each tag to the start_ts of the token whose span first covers its offset, with a running cursor across segments. An unknown tag refuses persona_emotion_unknown. Timed events carry the mapped expression + motion_group at force priority, plus a neutral/Talking revert 3.0 s after a fire unless a newer tag overrides. Pure; writes nothing.",
            schema(&[("text", s()), ("segments", a())], &["text"]),
        ),
    ];
    specs
        .into_iter()
        .map(|(name, description, schema)| ToolContract {
            name,
            description,
            schema,
            annotations: annotation_profile(name)
                .unwrap_or_else(|| panic!("no annotation profile for tool {name}")),
            output_schema: output_schema_for(name),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // validation half

    #[test]
    fn core_tools_are_exactly_the_pinned_set() {
        assert_eq!(CORE_TOOLS.len(), 101, "the core census of record");
        let mut seen = std::collections::BTreeSet::new();
        for name in CORE_TOOLS {
            assert!(
                by_name(name).is_some(),
                "core names a nonexistent tool: {name}"
            );
            assert!(seen.insert(name), "core names a tool twice: {name}");
        }
        // The list rides in contract-table order.
        let positions: Vec<usize> = CORE_TOOLS
            .iter()
            .map(|name| contracts().iter().position(|c| c.name == *name).unwrap())
            .collect();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "core list out of table order"
        );
    }

    #[test]
    fn profile_membership_is_the_core_list_or_the_table() {
        for contract in contracts() {
            assert!(ToolProfile::Full.includes(contract.name));
            assert_eq!(
                ToolProfile::Core.includes(contract.name),
                CORE_TOOLS.contains(&contract.name)
            );
        }
    }

    // adversarial half

    #[test]
    fn profile_rejects_unknown_names_and_values() {
        assert!(!ToolProfile::Full.includes("no_such_tool"));
        assert!(!ToolProfile::Core.includes("no_such_tool"));
        assert_eq!(ToolProfile::parse("core"), Some(ToolProfile::Core));
        assert_eq!(ToolProfile::parse("full"), Some(ToolProfile::Full));
        assert_eq!(ToolProfile::parse("everything"), None);
        assert_eq!(ToolProfile::parse(""), None);
    }
}
