//! Contract parity gate (dual-usability rewrite #6): the
//! advertised tool surface and the enforced one derive from a
//! single source -- the contract table in `ardor::contracts`.
//! This gate proves it mechanically, three ways:
//!
//! 1. The contract table equals the pinned manifest below:
//!    every tool's name, property set, and required set. Any
//!    drift -- a renamed parameter, an added or removed tool --
//!    fails here BY NAME. A deliberate surface change updates
//!    the pin in the same commit.
//! 2. Every contract name routes in dispatch (never answered
//!    "unknown tool"), while an unknown name and the empty
//!    name fail with the exact standing messages.
//! 3. For every tool, an unadvertised key is refused with
//!    "unknown argument: ..." (enforcement follows the schema),
//!    and an object carrying every advertised key is never
//!    refused for its keys (the schema does not over-refuse).

use std::collections::BTreeMap;
use std::path::PathBuf;

use ardor::contracts;
use ardor::store::Store;
use ardor::tools::dispatch;
use serde_json::{Map, Value, json};

const PIN: &str = r#"{
 "activate_chain": {
  "properties": [
   "chain",
   "custody_refusals",
   "project"
  ],
  "required": [
   "chain",
   "project"
  ]
 },
 "add_canon_rule": {
  "properties": [
   "project",
   "rule"
  ],
  "required": [
   "project",
   "rule"
  ]
 },
 "add_screenshot_spec": {
  "properties": [
   "project",
   "spec"
  ],
  "required": [
   "project",
   "spec"
  ]
 },
 "audit_safety": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "avatar_transfer": {
  "properties": [
   "assets",
   "options",
   "source",
   "target"
  ],
  "required": [
   "assets",
   "source",
   "target"
  ]
 },
 "bind_reaction_item": {
  "properties": [
   "project",
   "reaction_item"
  ],
  "required": [
   "project",
   "reaction_item"
  ]
 },
 "check_canon": {
  "properties": [
   "project",
   "proposal"
  ],
  "required": [
   "project",
   "proposal"
  ]
 },
 "clip_verify_bind": {
  "properties": [
   "paths"
  ],
  "required": [
   "paths"
  ]
 },
 "clip_verify_corpus": {
  "properties": [
   "claim",
   "paths"
  ],
  "required": [
   "paths"
  ]
 },
 "clip_verify_faceparams": {
  "properties": [
   "paths"
  ],
  "required": [
   "paths"
  ]
 },
 "clip_verify_freeze": {
  "properties": [
   "claim",
   "paths"
  ],
  "required": [
   "paths"
  ]
 },
 "colour_drift": {
  "properties": [
   "base",
   "candidate",
   "character",
   "config",
   "iris_centres",
   "iris_rule",
   "iris_set",
   "patch_set",
   "preset",
   "regions",
   "thresholds"
  ],
  "required": [
   "base",
   "candidate"
  ]
 },
 "colour_lock": {
  "properties": [
   "base",
   "candidate",
   "character",
   "config",
   "iris_centres",
   "iris_set",
   "output",
   "patch_set",
   "preset",
   "regions"
  ],
  "required": [
   "base",
   "candidate",
   "output"
  ]
 },
 "colour_sample": {
  "properties": [
   "character",
   "config",
   "image",
   "iris_centres",
   "iris_rule",
   "iris_set",
   "patch_set",
   "preset",
   "regions"
  ],
  "required": [
   "image"
  ]
 },
 "conversion_plan": {
  "properties": [
   "inventory",
   "recipes"
  ],
  "required": [
   "inventory",
   "recipes"
  ]
 },
 "create_project": {
  "properties": [
   "age_gate",
   "channel_targets",
   "content_tags",
   "engine",
   "name",
   "rating",
   "slug"
  ],
  "required": [
   "name"
  ]
 },
 "credential_status": {
  "properties": [
   "channel",
   "now"
  ],
  "required": []
 },
 "declare_battle_table": {
  "properties": [
   "battle_table",
   "project"
  ],
  "required": [
   "battle_table",
   "project"
  ]
 },
 "declare_buff_table": {
  "properties": [
   "buff_table",
   "project"
  ],
  "required": [
   "buff_table",
   "project"
  ]
 },
 "declare_canon_table": {
  "properties": [
   "amendment",
   "project",
   "table"
  ],
  "required": [
   "project",
   "table"
  ]
 },
 "declare_age_gate": {
  "properties": [
   "age_gate",
   "project"
  ],
  "required": [
   "age_gate",
   "project"
  ]
 },
 "declare_card_offer": {
  "properties": [
   "card_offer",
   "project"
  ],
  "required": [
   "card_offer",
   "project"
  ]
 },
 "declare_card_table": {
  "properties": [
   "card_table",
   "project"
  ],
  "required": [
   "card_table",
   "project"
  ]
 },
 "declare_cast_pair": {
  "properties": [
   "pair",
   "project"
  ],
  "required": [
   "pair",
   "project"
  ]
 },
 "declare_chapter_hand": {
  "properties": [
   "chapter_hand",
   "project"
  ],
  "required": [
   "chapter_hand",
   "project"
  ]
 },
 "declare_client_generator": {
  "properties": [
   "client_generator",
   "project"
  ],
  "required": [
   "client_generator",
   "project"
  ]
 },
 "declare_combo_table": {
  "properties": [
   "combo_table",
   "project"
  ],
  "required": [
   "combo_table",
   "project"
  ]
 },
 "declare_conditional_dialogue": {
  "properties": [
   "dialogue",
   "project"
  ],
  "required": [
   "dialogue",
   "project"
  ]
 },
 "declare_deduction_board": {
  "properties": [
   "deduction_board",
   "project"
  ],
  "required": [
   "deduction_board",
   "project"
  ]
 },
 "declare_difficulty_table": {
  "properties": [
   "difficulty_table",
   "project"
  ],
  "required": [
   "difficulty_table",
   "project"
  ]
 },
 "declare_effect_table": {
  "properties": [
   "effect_table",
   "project"
  ],
  "required": [
   "effect_table",
   "project"
  ]
 },
 "declare_enemy_table": {
  "properties": [
   "enemy_table",
   "project"
  ],
  "required": [
   "enemy_table",
   "project"
  ]
 },
 "declare_flag": {
  "properties": [
   "flag",
   "project"
  ],
  "required": [
   "flag",
   "project"
  ]
 },
 "declare_gallery": {
  "properties": [
   "gallery",
   "project"
  ],
  "required": [
   "gallery",
   "project"
  ]
 },
 "declare_gauge_game": {
  "properties": [
   "gauge_game",
   "project"
  ],
  "required": [
   "gauge_game",
   "project"
  ]
 },
 "declare_minigame": {
  "properties": [
   "minigame",
   "project"
  ],
  "required": [
   "minigame",
   "project"
  ]
 },
 "declare_run_config": {
  "properties": [
   "project",
   "run_config"
  ],
  "required": [
   "project",
   "run_config"
  ]
 },
 "declare_scene_table": {
  "properties": [
   "project",
   "scene_table"
  ],
  "required": [
   "project",
   "scene_table"
  ]
 },
 "declare_settlement": {
  "properties": [
   "project",
   "settlement"
  ],
  "required": [
   "project",
   "settlement"
  ]
 },
 "declare_skill_table": {
  "properties": [
   "project",
   "skill_table"
  ],
  "required": [
   "project",
   "skill_table"
  ]
 },
 "declare_skill_tree": {
  "properties": [
   "project",
   "skill_tree"
  ],
  "required": [
   "project",
   "skill_tree"
  ]
 },
 "declare_stage_gate": {
  "properties": [
   "project",
   "stage_gate"
  ],
  "required": [
   "project",
   "stage_gate"
  ]
 },
 "declare_stage_sequence": {
  "properties": [
   "project",
   "stage_sequence"
  ],
  "required": [
   "project",
   "stage_sequence"
  ]
 },
 "declare_stat_block": {
  "properties": [
   "project",
   "stat_block"
  ],
  "required": [
   "project",
   "stat_block"
  ]
 },
 "declare_text_table": {
  "properties": [
   "project",
   "text_table"
  ],
  "required": [
   "project",
   "text_table"
  ]
 },
 "declare_threshold_events": {
  "properties": [
   "project",
   "threshold_events"
  ],
  "required": [
   "project",
   "threshold_events"
  ]
 },
 "declare_timeline": {
  "properties": [
   "project",
   "timeline"
  ],
  "required": [
   "project",
   "timeline"
  ]
 },
 "declare_unlock_chain": {
  "properties": [
   "project",
   "unlock_chain"
  ],
  "required": [
   "project",
   "unlock_chain"
  ]
 },
 "declare_unlock_gate": {
  "properties": [
   "project",
   "unlock_gate"
  ],
  "required": [
   "project",
   "unlock_gate"
  ]
 },
 "declare_wave_table": {
  "properties": [
   "project",
   "wave_table"
  ],
  "required": [
   "project",
   "wave_table"
  ]
 },
 "editor_session_describe": {
  "properties": [
   "project_dir"
  ],
  "required": [
   "project_dir"
  ]
 },
 "editor_session_execute": {
  "properties": [
   "commands",
   "dry_run",
   "project_dir",
   "ruling_ref"
  ],
  "required": [
   "commands",
   "project_dir"
  ]
 },
 "editor_session_query": {
  "properties": [
   "args",
   "op",
   "project_dir"
  ],
  "required": [
   "op",
   "project_dir"
  ]
 },
 "editor_session_redo": {
  "properties": [
   "project_dir"
  ],
  "required": [
   "project_dir"
  ]
 },
 "editor_session_stack": {
  "properties": [
   "project_dir"
  ],
  "required": [
   "project_dir"
  ]
 },
 "editor_session_undo": {
  "properties": [
   "project_dir"
  ],
  "required": [
   "project_dir"
  ]
 },
 "exploration_economy_plan": {
  "properties": [
   "areas",
   "artifacts",
   "currency",
   "tools"
  ],
  "required": [
   "tools"
  ]
 },
 "fx_jiggle_author": {
  "properties": [
   "regions"
  ],
  "required": [
   "regions"
  ]
 },
 "fx_particles_author": {
  "properties": [
   "spec"
  ],
  "required": [
   "spec"
  ]
 },
 "fx_postfx_author": {
  "properties": [
   "lines"
  ],
  "required": [
   "lines"
  ]
 },
 "drive_profile_author": {
  "properties": [
   "capabilities",
   "custom_parameters",
   "injection",
   "plugin_developer",
   "plugin_name"
  ],
  "required": [
   "capabilities",
   "plugin_developer",
   "plugin_name"
  ]
 },
 "drive_profile_validate": {
  "properties": [
   "profile"
  ],
  "required": [
   "profile"
  ]
 },
 "slide_deck_validate": {
  "properties": [
   "slides"
  ],
  "required": [
   "slides"
  ]
 },
 "slide_deck_run": {
  "properties": [
   "slides"
  ],
  "required": [
   "slides"
  ]
 },
 "emotion_translate": {
  "properties": [
   "from",
   "text"
  ],
  "required": [
   "from",
   "text"
  ]
 },
 "estate_rig_validate": {
  "properties": [
   "model",
   "model_path"
  ],
  "required": []
 },
 "estate_rig_describe": {
  "properties": [
   "model",
   "model_path"
  ],
  "required": []
 },
 "estate_rig_measure_layers": {
  "properties": [
   "layers"
  ],
  "required": [
   "layers"
  ]
 },
 "estate_rig_auto_from_layers": {
  "properties": [
   "layers",
   "name",
   "output_path"
  ],
  "required": [
   "layers"
  ]
 },
 "estate_rig_render_poses": {
  "properties": [
   "model",
   "model_path",
   "poses"
  ],
  "required": [
   "poses"
  ]
 },
 "estate_rig_probe": {
  "properties": [
   "model",
   "model_path"
  ],
  "required": []
 },
 "fx_shake_author": {
  "properties": [
   "duration_frames",
   "intensity",
   "segment_duration_frames"
  ],
  "required": [
   "duration_frames",
   "intensity",
   "segment_duration_frames"
  ]
 },
 "fx_staging_author": {
  "properties": [
   "duration_ticks",
   "id",
   "steps"
  ],
  "required": [
   "duration_ticks",
   "id",
   "steps"
  ]
 },
 "generate_playtest": {
  "properties": [
   "max_steps",
   "project",
   "seed"
  ],
  "required": [
   "project"
  ]
 },
 "get_canon_census": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "get_chain": {
  "properties": [
   "chain",
   "project"
  ],
  "required": [
   "chain",
   "project"
  ]
 },
 "get_channel": {
  "properties": [
   "channel"
  ],
  "required": [
   "channel"
  ]
 },
 "get_channel_account": {
  "properties": [
   "channel",
   "now"
  ],
  "required": [
   "channel"
  ]
 },
 "get_character": {
  "properties": [
   "character",
   "project"
  ],
  "required": [
   "character",
   "project"
  ]
 },
 "get_genesis_state": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "get_node": {
  "properties": [
   "node",
   "project"
  ],
  "required": [
   "node",
   "project"
  ]
 },
 "get_portrait_lock": {
  "properties": [
   "character",
   "path",
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "get_project": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "get_safety": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "intake_session_record": {
  "properties": [
   "chain",
   "conditioning",
   "project",
   "record"
  ],
  "required": [
   "chain",
   "conditioning",
   "project",
   "record"
  ]
 },
 "list_assets": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_canon": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_chains": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_channel_accounts": {
  "properties": [
   "channel",
   "now"
  ],
  "required": []
 },
 "list_channels": {
  "properties": [],
  "required": []
 },
 "list_characters": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_defects": {
  "properties": [
   "project",
   "status"
  ],
  "required": [
   "project"
  ]
 },
 "list_handoffs": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_levels": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_nodes": {
  "properties": [
   "kind",
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_portrait_history": {
  "properties": [
   "character",
   "project"
  ],
  "required": [
   "character",
   "project"
  ]
 },
 "list_portrait_locks": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "list_projects": {
  "properties": [],
  "required": []
 },
 "list_systems": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "loc_artifact_register": {
  "properties": [
   "kind",
   "path",
   "workspace"
  ],
  "required": [
   "kind",
   "path",
   "workspace"
  ]
 },
 "loc_census": {
  "properties": [
   "cue_id",
   "root",
   "workspace"
  ],
  "required": [
   "workspace"
  ]
 },
 "loc_coverage": {
  "properties": [
   "overflow_ratio",
   "workspace"
  ],
  "required": [
   "workspace"
  ]
 },
 "loc_glossary_check": {
  "properties": [
   "workspace"
  ],
  "required": [
   "workspace"
  ]
 },
 "loc_glossary_set": {
  "properties": [
   "entries",
   "workspace"
  ],
  "required": [
   "entries",
   "workspace"
  ]
 },
 "loc_image_pipeline_job": {
  "properties": [
   "dir",
   "workspace"
  ],
  "required": [
   "dir",
   "workspace"
  ]
 },
 "loc_intake_cue": {
  "properties": [
   "census",
   "engine",
   "line",
   "placed_path",
   "programme",
   "s3_status",
   "slug",
   "workspace"
  ],
  "required": [
   "census",
   "engine",
   "line",
   "placed_path",
   "programme",
   "s3_status",
   "slug",
   "workspace"
  ]
 },
 "loc_intake_scan": {
  "properties": [
   "spool_dir",
   "work_dir"
  ],
  "required": []
 },
 "loc_inventory": {
  "properties": [
   "carrier",
   "scope",
   "status",
   "workspace"
  ],
  "required": [
   "workspace"
  ]
 },
 "loc_inventory_import": {
  "properties": [
   "entries",
   "workspace"
  ],
  "required": [
   "entries",
   "workspace"
  ]
 },
 "loc_job_result": {
  "properties": [
   "job_id",
   "workspace"
  ],
  "required": [
   "job_id"
  ]
 },
 "loc_job_status": {
  "properties": [
   "job_id",
   "workspace"
  ],
  "required": [
   "job_id"
  ]
 },
 "loc_ocr_image": {
  "properties": [
   "engine",
   "image",
   "workspace"
  ],
  "required": [
   "image",
   "workspace"
  ]
 },
 "loc_open": {
  "properties": [
   "build_root",
   "workspace"
  ],
  "required": [
   "build_root"
  ]
 },
 "loc_pack_xunity": {
  "properties": [
   "allow_partial",
   "include_drafts",
   "out_dir",
   "workspace"
  ],
  "required": [
   "out_dir",
   "workspace"
  ]
 },
 "loc_translate_job": {
  "properties": [
   "engine",
   "scope",
   "workspace"
  ],
  "required": [
   "engine",
   "workspace"
  ]
 },
 "loc_translation_set": {
  "properties": [
   "id",
   "reviewed",
   "target",
   "workspace"
  ],
  "required": [
   "id",
   "target",
   "workspace"
  ]
 },
 "loc_translations_import": {
  "properties": [
   "entries",
   "workspace"
  ],
  "required": [
   "entries",
   "workspace"
  ]
 },
 "lock_portrait": {
  "properties": [
   "character",
   "path",
   "portrait",
   "project",
   "ruling"
  ],
  "required": [
   "character",
   "project"
  ]
 },
 "minigame_autoclear": {
  "properties": [
   "best_record",
   "cap",
   "manual_plays",
   "minigame",
   "rate"
  ],
  "required": [
   "best_record",
   "manual_plays",
   "minigame"
  ]
 },
 "osf_decode_take": {
  "properties": [
   "capture",
   "out"
  ],
  "required": [
   "capture"
  ]
 },
 "paint_check_edit_locality": {
  "properties": [
   "base",
   "mask",
   "variant"
  ],
  "required": [
   "base",
   "mask",
   "variant"
  ]
 },
 "paint_check_alpha": {
  "properties": [
   "image"
  ],
  "required": [
   "image"
  ]
 },
 "paint_check_gaps": {
  "properties": [
   "barrier_max_luminance",
   "line",
   "points"
  ],
  "required": [
   "line"
  ]
 },
 "paint_check_unpainted": {
  "properties": [
   "barrier_max_luminance",
   "line",
   "min_alpha",
   "paint"
  ],
  "required": [
   "line",
   "paint"
  ]
 },
 "paint_fill": {
  "properties": [
   "barrier_max_luminance",
   "base",
   "line",
   "out",
   "palette",
   "points"
  ],
  "required": [
   "line",
   "out",
   "points"
  ]
 },
 "photo_score_submission": {
  "properties": [
   "catalogue_species",
   "min_score",
   "shot",
   "submitted_species"
  ],
  "required": [
   "catalogue_species",
   "shot"
  ]
 },
 "prepare_handoff": {
  "properties": [
   "artifacts",
   "channel",
   "project"
  ],
  "required": [
   "artifacts",
   "channel",
   "project"
  ]
 },
 "preview_reaction": {
  "properties": [
   "character",
   "context",
   "project"
  ],
  "required": [
   "character",
   "context",
   "project"
  ]
 },
 "probe_channel_auth": {
  "properties": [
   "channel"
  ],
  "required": [
   "channel"
  ]
 },
 "production_branch_submit": {
  "properties": [
   "branch",
   "comparison_refs",
   "production",
   "proposal",
   "writer"
  ],
  "required": [
   "branch",
   "comparison_refs",
   "production",
   "proposal",
   "writer"
  ]
 },
 "production_create": {
  "properties": [
   "character",
   "production",
   "title"
  ],
  "required": [
   "character",
   "production",
   "title"
  ]
 },
 "production_resume": {
  "properties": [
   "production"
  ],
  "required": [
   "production"
  ]
 },
 "production_review": {
  "properties": [
   "branch",
   "comparison_refs",
   "decided_by",
   "decision",
   "production"
  ],
  "required": [
   "branch",
   "comparison_refs",
   "decision",
   "production"
  ]
 },
 "publish_preflight": {
  "properties": [
   "channel",
   "now",
   "project"
  ],
  "required": [
   "channel",
   "project"
  ]
 },
 "pupil_screen": {
  "properties": [
   "character",
   "config",
   "image",
   "preset",
   "pupil_centres",
   "pupil_set",
   "rule"
  ],
  "required": [
   "image"
  ]
 },
 "race_run_sequence": {
  "properties": [
   "bet",
   "inputs",
   "rivals",
   "segments"
  ],
  "required": [
   "inputs",
   "segments"
  ]
 },
 "record_asset_handoff": {
  "properties": [
   "asset",
   "project",
   "target"
  ],
  "required": [
   "asset",
   "project",
   "target"
  ]
 },
 "record_auth_verification": {
  "properties": [
   "account_id",
   "detail",
   "method",
   "result",
   "verified_at"
  ],
  "required": [
   "account_id",
   "method",
   "result",
   "verified_at"
  ]
 },
 "record_clearance_sheet": {
  "properties": [
   "adopt",
   "project",
   "ruling_ref",
   "sheet"
  ],
  "required": [
   "project",
   "ruling_ref",
   "sheet"
  ]
 },
 "record_custody_refusal": {
  "properties": [
   "chain",
   "project",
   "refusal"
  ],
  "required": [
   "chain",
   "project",
   "refusal"
  ]
 },
 "record_default_ruling": {
  "properties": [
   "project",
   "ruling_ref",
   "rulings"
  ],
  "required": [
   "project",
   "ruling_ref",
   "rulings"
  ]
 },
 "record_defect": {
  "properties": [
   "defect",
   "project"
  ],
  "required": [
   "defect",
   "project"
  ]
 },
 "record_denylist": {
  "properties": [
   "project",
   "ruling_ref",
   "terms"
  ],
  "required": [
   "project",
   "ruling_ref",
   "terms"
  ]
 },
 "register_asset": {
  "properties": [
   "asset",
   "project"
  ],
  "required": [
   "asset",
   "project"
  ]
 },
 "register_chain": {
  "properties": [
   "chain",
   "project"
  ],
  "required": [
   "chain",
   "project"
  ]
 },
 "register_channel_account": {
  "properties": [
   "record"
  ],
  "required": [
   "record"
  ]
 },
 "register_portrait": {
  "properties": [
   "portrait",
   "project"
  ],
  "required": [
   "portrait",
   "project"
  ]
 },
 "register_scene_command": {
  "properties": [
   "command",
   "project"
  ],
  "required": [
   "command",
   "project"
  ]
 },
 "rig_bend_battery": {
  "properties": [
   "artefact",
   "blender",
   "frames_dir",
   "mode",
   "timeout_s"
  ],
  "required": [
   "artefact"
  ]
 },
 "rig_measure_bands": {
  "properties": [
   "artefact",
   "blender",
   "rows",
   "spec",
   "timeout_s",
   "z_scale"
  ],
  "required": [
   "artefact"
  ]
 },
 "rig_zone_census": {
  "properties": [
   "artefact",
   "blender",
   "pair",
   "spec",
   "timeout_s"
  ],
  "required": [
   "artefact"
  ]
 },
 "run_canon_census": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "run_chain_validation": {
  "properties": [
   "chain",
   "project"
  ],
  "required": [
   "chain",
   "project"
  ]
 },
 "run_playtest": {
  "properties": [
   "max_steps",
   "project",
   "seed"
  ],
  "required": [
   "project"
  ]
 },
 "scene_build_apply": {
  "properties": [
   "edit",
   "scene"
  ],
  "required": [
   "edit",
   "scene"
  ]
 },
 "scene_build_check": {
  "properties": [
   "document",
   "scene"
  ],
  "required": []
 },
 "scene_build_job": {
  "properties": [
   "scene",
   "steps"
  ],
  "required": [
   "scene"
  ]
 },
 "scene_build_job_result": {
  "properties": [
   "job_id"
  ],
  "required": [
   "job_id"
  ]
 },
 "scene_build_job_status": {
  "properties": [
   "job_id"
  ],
  "required": [
   "job_id"
  ]
 },
 "scene_build_open": {
  "properties": [
   "document",
   "params",
   "scaffold",
   "scene",
   "title"
  ],
  "required": []
 },
 "scene_cel_census": {
  "properties": [
   "background",
   "document",
   "path",
   "scene"
  ],
  "required": [
   "path"
  ]
 },
 "set_reaction_profile": {
  "properties": [
   "character",
   "profile",
   "project"
  ],
  "required": [
   "character",
   "profile",
   "project"
  ]
 },
 "set_safety_surface": {
  "properties": [
   "config",
   "project",
   "surface"
  ],
  "required": [
   "config",
   "project",
   "surface"
  ]
 },
 "sprite_clip_inspect": {
  "properties": [
   "clips"
  ],
  "required": [
   "clips"
  ]
 },
 "sprite_clip_sample": {
  "properties": [
   "clip_index",
   "clips",
   "frame",
   "loop",
   "progress"
  ],
  "required": [
   "clips",
   "frame",
   "progress"
  ]
 },
 "sprite_get": {
  "properties": [
   "character_id",
   "project"
  ],
  "required": [
   "character_id",
   "project"
  ]
 },
 "sprite_guide_eval": {
  "properties": [
   "channel",
   "guide",
   "t"
  ],
  "required": [
   "channel",
   "guide",
   "t"
  ]
 },
 "sprite_preset_dump": {
  "properties": [
   "preset"
  ],
  "required": [
   "preset"
  ]
 },
 "sprite_register": {
  "properties": [
   "manifest",
   "project"
  ],
  "required": [
   "manifest",
   "project"
  ]
 },
 "sprite_set_check": {
  "properties": [
   "source_dir"
  ],
  "required": [
   "source_dir"
  ]
 },
 "sprite_set_register": {
  "properties": [
   "project_dir",
   "source_dir"
  ],
  "required": [
   "project_dir",
   "source_dir"
  ]
 },
 "sprite_set_resync": {
  "properties": [
   "project_dir",
   "set_id"
  ],
  "required": [
   "project_dir",
   "set_id"
  ]
 },
 "sheet_build": {
  "properties": [
   "band",
   "cols",
   "dir",
   "font_size",
   "gap",
   "mode",
   "out",
   "pad",
   "panels",
   "preset",
   "scale",
   "sidecar"
  ],
  "required": [
   "mode",
   "out",
   "panels"
  ]
 },
 "shotplan_create": {
  "properties": [
   "audio_duration_s",
   "bpm",
   "fps",
   "identity",
   "production",
   "title"
  ],
  "required": [
   "identity",
   "production",
   "title"
  ]
 },
 "shotplan_review": {
  "properties": [
   "items",
   "production",
   "strip_ref",
   "verdict_refs",
   "weakest"
  ],
  "required": [
   "items",
   "production",
   "strip_ref"
  ]
 },
 "shotplan_shots_set": {
  "properties": [
   "production",
   "shots"
  ],
  "required": [
   "production",
   "shots"
  ]
 },
 "shotplan_step_advance": {
  "properties": [
   "artefact_ref",
   "decided_by",
   "gate_note",
   "production",
   "step"
  ],
  "required": [
   "production",
   "step"
  ]
 },
 "update_project_meta": {
  "properties": [
   "age_gate",
   "content_tags",
   "engine",
   "name",
   "project",
   "rating",
   "start_node"
  ],
  "required": [
   "project"
  ]
 },
 "upsert_arc": {
  "properties": [
   "arc",
   "project"
  ],
  "required": [
   "arc",
   "project"
  ]
 },
 "upsert_character": {
  "properties": [
   "amendment",
   "character",
   "project"
  ],
  "required": [
   "character",
   "project"
  ]
 },
 "upsert_conversation_graph": {
  "properties": [
   "channel",
   "graph",
   "graph_id",
   "project"
  ],
  "required": [
   "channel",
   "graph",
   "graph_id",
   "project"
  ]
 },
 "upsert_dialogue": {
  "properties": [
   "node",
   "project"
  ],
  "required": [
   "node",
   "project"
  ]
 },
 "upsert_level": {
  "properties": [
   "level",
   "project"
  ],
  "required": [
   "level",
   "project"
  ]
 },
 "upsert_quest": {
  "properties": [
   "project",
   "quest"
  ],
  "required": [
   "project",
   "quest"
  ]
 },
 "upsert_scene": {
  "properties": [
   "node",
   "project"
  ],
  "required": [
   "node",
   "project"
  ]
 },
 "upsert_schedule": {
  "properties": [
   "project",
   "schedule"
  ],
  "required": [
   "project",
   "schedule"
  ]
 },
 "upsert_system": {
  "properties": [
   "project",
   "system"
  ],
  "required": [
   "project",
   "system"
  ]
 },
 "upsert_timetable": {
  "properties": [
   "project",
   "timetable"
  ],
  "required": [
   "project",
   "timetable"
  ]
 },
 "validate_conversation_graph": {
  "properties": [
   "graph",
   "graph_id",
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "validate_story": {
  "properties": [
   "project"
  ],
  "required": [
   "project"
  ]
 },
 "vector_check_styles": {
  "properties": [
   "level"
  ],
  "required": [
   "level"
  ]
 },
 "verdict_pack_build": {
  "properties": [
   "items",
   "out_dir",
   "should",
   "stakes",
   "title"
  ],
  "required": [
   "items",
   "out_dir",
   "should",
   "stakes",
   "title"
  ]
 },
 "verify_replay": {
  "properties": [
   "project",
   "run"
  ],
  "required": [
   "project",
   "run"
  ]
 },
 "web_package": {
  "properties": [
   "force",
   "game",
   "glb",
   "kit",
   "out",
   "project",
   "title"
  ],
  "required": [
   "game",
   "glb",
   "out",
   "project"
  ]
 },
 "vn_branch_flowchart": {
  "properties": [
   "chapter",
   "nodes",
   "visited"
  ],
  "required": [
   "nodes"
  ]
 },
 "vn_case_mode": {
  "properties": [
   "case",
   "deductions",
   "mode"
  ],
  "required": [
   "case",
   "mode"
  ]
 },
 "vn_chapter_summary": {
  "properties": [
   "chapter",
   "choices"
  ],
  "required": [
   "chapter",
   "choices"
  ]
 },
 "vn_deduction_assemble": {
  "properties": [
   "links",
   "nodes",
   "proof",
   "required_kinds"
  ],
  "required": [
   "nodes",
   "proof"
  ]
 },
 "vn_episode_entry": {
  "properties": [
   "episodes",
   "route",
   "target_episode"
  ],
  "required": [
   "episodes",
   "target_episode"
  ]
 },
 "vn_evidence_present": {
  "properties": [
   "evidence",
   "present",
   "pressure",
   "threshold"
  ],
  "required": [
   "evidence",
   "present",
   "pressure",
   "threshold"
  ]
 },
 "vn_key_phrase_use": {
  "properties": [
   "inventory",
   "phrases",
   "spent",
   "use"
  ],
  "required": [
   "phrases",
   "use"
  ]
 },
 "vn_relationship_define": {
  "properties": [
   "relationship",
   "scenes"
  ],
  "required": [
   "relationship",
   "scenes"
  ]
 },
 "persona_arkit_map": {
  "properties": ["weights"],
  "required": ["weights"]
 },
 "persona_phoneme_bake": {
  "properties": ["tokens"],
  "required": ["tokens"]
 },
 "persona_emotion_spec_author": {
  "properties": ["tags"],
  "required": []
 },
 "persona_emotion_spec_validate": {
  "properties": ["spec"],
  "required": ["spec"]
 },
 "persona_emotion_map": {
  "properties": ["segments", "text"],
  "required": ["text"]
 }
}"#;

type Manifest = BTreeMap<String, (Vec<String>, Vec<String>)>;

fn manifest_from_pin() -> Manifest {
    let pin: Value = serde_json::from_str(PIN).expect("pin parses");
    pin.as_object()
        .unwrap()
        .iter()
        .map(|(name, entry)| {
            let strings = |key: &str| -> Vec<String> {
                entry[key]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect()
            };
            (name.clone(), (strings("properties"), strings("required")))
        })
        .collect()
}

fn manifest_from_contracts() -> Manifest {
    contracts::contracts()
        .iter()
        .map(|c| {
            let mut props: Vec<String> = c
                .schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            props.sort();
            let mut required: Vec<String> = c
                .schema
                .get("required")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            required.sort();
            (c.name.to_string(), (props, required))
        })
        .collect()
}

#[test]
fn contract_table_matches_pin() {
    let want = manifest_from_pin();
    let got = manifest_from_contracts();
    assert_eq!(
        got.len(),
        want.len(),
        "contract count drifted: {} contracts vs {} pinned",
        got.len(),
        want.len()
    );
    for (name, expected) in &want {
        assert_eq!(
            got.get(name),
            Some(expected),
            "contract drifted for tool: {name}"
        );
    }
    for name in got.keys() {
        assert!(
            want.contains_key(name),
            "unpinned tool in contracts: {name}"
        );
    }
}

struct Fixture {
    root: PathBuf,
    store: Store,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!(
            "ardor-contract-parity-{tag}-{}",
            std::process::id()
        ));
        assert!(!root.exists(), "unique fixture must not overwrite");
        let store = Store::open(&root).unwrap();
        Fixture { root, store }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn dispatch_routes_every_contract() {
    let mut fx = Fixture::new("routes");
    for c in contracts::contracts() {
        let outcome = dispatch(&mut fx.store, c.name, &json!({}));
        if let Err(f) = &outcome {
            assert_ne!(
                f.message,
                format!("unknown tool: {}", c.name),
                "contract tool does not route in dispatch: {}",
                c.name
            );
        }
    }
    let err = dispatch(&mut fx.store, "definitely_not_a_tool", &json!({})).unwrap_err();
    assert!(err.is_params);
    assert_eq!(err.message, "unknown tool: definitely_not_a_tool");
    let err = dispatch(&mut fx.store, "", &json!({})).unwrap_err();
    assert!(err.is_params);
    assert_eq!(err.message, "tools/call requires a tool name");
}

#[test]
fn enforcement_follows_schema_for_every_tool() {
    let mut fx = Fixture::new("enforce");
    for c in contracts::contracts() {
        // An unadvertised key is refused, by name, for every tool.
        let err = dispatch(&mut fx.store, c.name, &json!({"__contract_probe__": 1})).unwrap_err();
        assert!(err.is_params, "{}: probe refusal must be params", c.name);
        assert_eq!(
            err.message, "unknown argument: __contract_probe__",
            "{}: enforcement must follow the contract schema",
            c.name
        );
        // Every advertised key together is never refused for its keys.
        let mut args = Map::new();
        for key in c.allowed() {
            args.insert(key.to_string(), Value::Null);
        }
        if let Err(f) = dispatch(&mut fx.store, c.name, &Value::Object(args)) {
            assert!(
                !f.message.starts_with("unknown argument"),
                "{}: advertised key refused: {}",
                c.name,
                f.message
            );
        }
    }
}
