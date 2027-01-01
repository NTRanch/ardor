# Touch map — ai-mcp-mcp-skill-over-mcp-async-operate-ardor

What this skill touches across the estate, extracted from the
bundle's own text. Paths use $-variable form wherever a variable
form exists (path-variable convention, 2026-12-20) and are
machine-named (hatch / primo) where a concrete path remains.

mcp_servers:
  - ardor
mcp_tools:
  - activate_chain
  - add_canon_rule
  - add_screenshot_spec
  - audit_safety
  - avatar_transfer
  - bind_reaction_item
  - check_canon
  - clip_verify_bind
  - clip_verify_corpus
  - clip_verify_freeze
  - colour_drift
  - colour_sample
  - conversion_plan
  - create_project
  - credential_status
  - declare_age_gate
  - declare_battle_table
  - declare_buff_table
  - declare_canon_table
  - declare_card_offer
  - declare_card_table
  - declare_cast_pair
  - declare_chapter_hand
  - declare_client_generator
  - declare_combo_table
  - declare_conditional_dialogue
  - declare_deduction_board
  - declare_difficulty_table
  - declare_effect_table
  - declare_enemy_table
  - declare_flag
  - declare_gallery
  - declare_gauge_game
  - declare_minigame
  - declare_run_config
  - declare_scene_table
  - declare_settlement
  - declare_skill_table
  - declare_skill_tree
  - declare_stage_gate
  - declare_stage_sequence
  - declare_stat_block
  - declare_text_table
  - declare_threshold_events
  - declare_timeline
  - declare_unlock_chain
  - declare_unlock_gate
  - declare_wave_table
  - editor_session_describe
  - editor_session_execute
  - editor_session_query
  - editor_session_redo
  - editor_session_stack
  - editor_session_undo
  - exploration_economy_plan
  - generate_playtest
  - get_canon_census
  - get_chain
  - get_channel
  - get_channel_account
  - get_character
  - get_genesis_state
  - get_node
  - get_portrait_lock
  - get_project
  - get_safety
  - intake_session_record
  - list_assets
  - list_canon
  - list_chains
  - list_channel_accounts
  - list_channels
  - list_characters
  - list_defects
  - list_handoffs
  - list_levels
  - list_nodes
  - list_portrait_history
  - list_portrait_locks
  - list_projects
  - list_systems
  - loc_artifact_register
  - loc_census
  - loc_coverage
  - loc_glossary_check
  - loc_glossary_set
  - loc_image_pipeline_job
  - loc_intake_cue
  - loc_intake_scan
  - loc_inventory
  - loc_inventory_import
  - loc_job_result
  - loc_job_status
  - loc_ocr_image
  - loc_open
  - loc_pack_xunity
  - loc_translate_job
  - loc_translation_set
  - loc_translations_import
  - lock_portrait
  - minigame_autoclear
  - paint_check_alpha
  - paint_check_gaps
  - paint_check_unpainted
  - paint_fill
  - photo_score_submission
  - prepare_handoff
  - preview_reaction
  - probe_channel_auth
  - publish_preflight
  - pupil_screen
  - race_run_sequence
  - record_asset_handoff
  - record_auth_verification
  - record_clearance_sheet
  - record_custody_refusal
  - record_default_ruling
  - record_defect
  - record_denylist
  - register_asset
  - register_chain
  - register_channel_account
  - register_portrait
  - register_scene_command
  - rig_bend_battery
  - rig_measure_bands
  - rig_zone_census
  - run_canon_census
  - run_chain_validation
  - run_playtest
  - scene_build_apply
  - scene_build_check
  - scene_build_job
  - scene_build_job_result
  - scene_build_job_status
  - scene_build_open
  - scene_cel_census
  - set_reaction_profile
  - set_safety_surface
  - sheet_build
  - sprite_clip_inspect
  - sprite_clip_sample
  - sprite_get
  - sprite_guide_eval
  - sprite_preset_dump
  - sprite_register
  - update_project_meta
  - upsert_arc
  - upsert_character
  - upsert_conversation_graph
  - upsert_dialogue
  - upsert_level
  - upsert_quest
  - upsert_scene
  - upsert_schedule
  - upsert_system
  - upsert_timetable
  - validate_conversation_graph
  - validate_story
  - vector_check_styles
  - verdict_pack_build
  - verify_replay
  - vn_branch_flowchart
  - vn_case_mode
  - vn_chapter_summary
  - vn_deduction_assemble
  - vn_episode_entry
  - vn_evidence_present
  - vn_key_phrase_use
  - vn_relationship_define
binaries:
  - ardor
  - cargo
  - pass
paths_read:
  - $HOME/.GH/NTRanch/ardor (machine: hatch or primo (mirror trees exist on both))
  - $XDG_DATA_HOME/ardor (machine: per-machine binding)
  - /opt/ardor/config/ (machine: primo)
  - /opt/ardor/specs/agent-card.json (machine: primo)
  - /opt/ardor/specs/server.json (machine: primo)
  - /opt/ardor/tools/ardor-cine (machine: primo)
  - /opt/ardor/tools/ardor-tui (machine: primo)
paths_written:
  - $HOME/workspace/pure-onyx-level-art-20261204/PLATE-STACK-FORMAT.md (machine: hatch or primo (mirror trees exist on both))
  - /opt/ardor/bin/ardor (machine: primo)
processes_services:
  - none named in the bundle text
sibling_skills:
  - ai-mcp-mcp-skill-over-mcp-async-drive-torogao (SK-0028)
  - game-2d-build-partrig (SK-0332)
  - game-engine-capture-traps (SK-0371)
external_services:
  - none named in the bundle text

provenance:
  generated_from: bundle text (text-extracted); skill was EXPLICIT tier in the 2026-12-20 census
  sources: SKILL.md, references/census-of-record.md, skill-card.md
  date: 2026-12-20
  verification: distilled from the bundle's existing explicit reference enumeration; checked against it 2026-12-20; mcp_tools reconciled 2026-12-25 to the live 170-tool census of record (11 group-22 names added — the scene_build set, scene_cel_census, sprite_clip_inspect, sprite_guide_eval, sprite_get, sprite_register — none removed)

provisioning:
  generated: 2026-12-20, skill-flakes tranche, from this map's binaries field
  flake: flake.nix + flake.lock in the bundle root
  rows:
    - binary: ardor
      provisioned_by: mcp-server
    - binary: cargo
      provisioned_by: host
      note: estate Rust toolchain is rustup-managed (nightly default, Owner ruling 2026-12-08); a nixpkgs cargo would silently substitute a different toolchain
    - binary: pass
      provisioned_by: flake
      flake_attrs: pass
