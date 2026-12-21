//! The workflow catalogue: ardor's primary operations as a
//! selectable list (DESIGN §D2 screen 2).
//!
//! Every workflow names the server tool it drives. The
//! catalogue covers the server's **whole** tool surface — one
//! entry per tool, grouped by the server's own tool groups
//! (dual-usability rewrite #3, 2026-12-01: the console used to
//! name 14 of 82 tools). Parity is pinned two ways: the unit
//! test below carries the expected tool list, and the
//! live-server integration test compares this catalogue
//! against the server's own `tools/list`. A server tool with
//! no catalogue entry is a hand-surface gap by definition.
//!
//! Two mode rules are structural, not preferences:
//!
//! - **Consequential** workflows (writes, records, handoffs)
//!   default to plan mode: the exact tool + args are staged and
//!   shown, and nothing is called until approval.
//! - `prepare_handoff` is **plan-only**: auto mode is refused
//!   for it outright, and execution additionally passes the
//!   [`crate::handoff`] evidence state machine.
//!
//! Workflows whose tool takes no `project` argument
//! (`needs_project: false`) receive their arguments from the
//! operator's JSON args alone — file paths for the media
//! instruments, a channel id for the registry reads.
//!
//! Provider routing (cloud/local) is honestly absent: ardor
//! routes no model calls, so there is no provider control to
//! show (DESIGN §D3).

/// Run mode for one workflow invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Stage the call, show exact tool + args, wait for approval.
    Plan,
    /// Execute a declared operation directly.
    Auto,
}

impl Mode {
    /// Short label for panels.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Plan => "plan",
            Mode::Auto => "auto",
        }
    }
}

/// Workflow grouping for the Workflows screen: the server's
/// own tool groups, in server order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// projects.
    Projects,
    /// cast + canon.
    CastCanon,
    /// scenes + systems.
    ScenesSystems,
    /// reactions.
    Reactions,
    /// story + levels.
    Story,
    /// safety.
    Safety,
    /// assets + chains.
    Assets,
    /// portrait lock.
    PortraitLock,
    /// playtest QA.
    Playtest,
    /// channels + handoff.
    Channels,
    /// credentials.
    Credentials,
    /// colour.
    Colour,
    /// sheet + clip verify.
    Verify,
    /// rig instruments.
    Rig,
    /// verdict packs.
    VerdictPacks,
    /// paint fill.
    PaintFill,
    /// 2D scene checks.
    SceneChecks,
    /// sprite-motion panel.
    SpriteMotion,
}

impl Group {
    /// All groups in display (server) order.
    pub const ALL: [Group; 18] = [
        Group::Projects,
        Group::CastCanon,
        Group::ScenesSystems,
        Group::Reactions,
        Group::Story,
        Group::Safety,
        Group::Assets,
        Group::PortraitLock,
        Group::Playtest,
        Group::Channels,
        Group::Credentials,
        Group::Colour,
        Group::Verify,
        Group::Rig,
        Group::VerdictPacks,
        Group::PaintFill,
        Group::SceneChecks,
        Group::SpriteMotion,
    ];

    /// Short label for panels.
    pub fn label(self) -> &'static str {
        match self {
            Group::Projects => "projects",
            Group::CastCanon => "cast + canon",
            Group::ScenesSystems => "scenes + systems",
            Group::Reactions => "reactions",
            Group::Story => "story + levels",
            Group::Safety => "safety",
            Group::Assets => "assets + chains",
            Group::PortraitLock => "portrait lock",
            Group::Playtest => "playtest QA",
            Group::Channels => "channels + handoff",
            Group::Credentials => "credentials",
            Group::Colour => "colour",
            Group::Verify => "sheet + clip verify",
            Group::Rig => "rig instruments",
            Group::VerdictPacks => "verdict packs",
            Group::PaintFill => "paint fill",
            Group::SceneChecks => "2D scene checks",
            Group::SpriteMotion => "sprite motion",
        }
    }
}

/// One selectable workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowDef {
    /// Stable id used on the command line (`run <id>`).
    pub id: &'static str,
    /// Human title.
    pub title: &'static str,
    /// The ardor tool this workflow calls.
    pub tool: &'static str,
    /// Grouping.
    pub group: Group,
    /// Consequential: defaults to plan mode.
    pub consequential: bool,
    /// Plan-only: auto mode is refused outright.
    pub plan_only: bool,
    /// Whether the workflow targets the selected project.
    pub needs_project: bool,
}

/// The full catalogue, in display order (server group order).
pub fn catalogue() -> Vec<WorkflowDef> {
    vec![
        WorkflowDef {
            id: "get-genesis-state",
            title: "Read genesis state (sheet, ledger, census)",
            tool: "get_genesis_state",
            group: Group::Projects,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-default-ruling",
            title: "Record a default ruling",
            tool: "record_default_ruling",
            group: Group::Projects,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-clearance-sheet",
            title: "Record a clearance sheet",
            tool: "record_clearance_sheet",
            group: Group::Projects,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-denylist",
            title: "Replace the project denylist",
            tool: "record_denylist",
            group: Group::Projects,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "create-project",
            title: "Scaffold a new project",
            tool: "create_project",
            group: Group::Projects,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "get-project",
            title: "Project summary",
            tool: "get_project",
            group: Group::Projects,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-projects",
            title: "List projects",
            tool: "list_projects",
            group: Group::Projects,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "update-project-meta",
            title: "Patch project metadata",
            tool: "update_project_meta",
            group: Group::Projects,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-character",
            title: "Create/update a cast member (gate-checked)",
            tool: "upsert_character",
            group: Group::CastCanon,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-character",
            title: "Read one cast member",
            tool: "get_character",
            group: Group::CastCanon,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-characters",
            title: "List cast + amendment history",
            tool: "list_characters",
            group: Group::CastCanon,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "add-canon-rule",
            title: "Add a canon rule",
            tool: "add_canon_rule",
            group: Group::CastCanon,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-canon",
            title: "List canon rules",
            tool: "list_canon",
            group: Group::CastCanon,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "check-canon",
            title: "Dry-run a write against the canon gate",
            tool: "check_canon",
            group: Group::CastCanon,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "declare-canon-table",
            title: "Declare a canon table",
            tool: "declare_canon_table",
            group: Group::CastCanon,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "declare-cast-pair",
            title: "Declare a foreign cast pair",
            tool: "declare_cast_pair",
            group: Group::CastCanon,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "run-canon-census",
            title: "Run the canon census (recorded)",
            tool: "run_canon_census",
            group: Group::CastCanon,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-canon-census",
            title: "Read the latest canon census",
            tool: "get_canon_census",
            group: Group::CastCanon,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "declare-flag",
            title: "Declare a story/system flag",
            tool: "declare_flag",
            group: Group::ScenesSystems,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-scene",
            title: "Create/update a scene node",
            tool: "upsert_scene",
            group: Group::ScenesSystems,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-dialogue",
            title: "Create/update a dialogue node",
            tool: "upsert_dialogue",
            group: Group::ScenesSystems,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-node",
            title: "Read one graph node",
            tool: "get_node",
            group: Group::ScenesSystems,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-nodes",
            title: "List graph nodes",
            tool: "list_nodes",
            group: Group::ScenesSystems,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-system",
            title: "Create/update a game system",
            tool: "upsert_system",
            group: Group::ScenesSystems,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-systems",
            title: "List declared systems",
            tool: "list_systems",
            group: Group::ScenesSystems,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "set-reaction-profile",
            title: "Set a character's reaction profile",
            tool: "set_reaction_profile",
            group: Group::Reactions,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "preview-reaction",
            title: "Preview a reaction deterministically",
            tool: "preview_reaction",
            group: Group::Reactions,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-arc",
            title: "Create/update a story arc",
            tool: "upsert_arc",
            group: Group::Story,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "validate-story",
            title: "Validate story graph",
            tool: "validate_story",
            group: Group::Story,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "upsert-level",
            title: "Create/update a level",
            tool: "upsert_level",
            group: Group::Story,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-levels",
            title: "List levels",
            tool: "list_levels",
            group: Group::Story,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "generate-playtest",
            title: "Generate playtest (not recorded)",
            tool: "generate_playtest",
            group: Group::Story,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-safety",
            title: "Read the safety document",
            tool: "get_safety",
            group: Group::Safety,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "set-safety-surface",
            title: "Configure one safety surface",
            tool: "set_safety_surface",
            group: Group::Safety,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "audit-safety",
            title: "Run the safety audit",
            tool: "audit_safety",
            group: Group::Safety,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "register-asset",
            title: "Register an asset record",
            tool: "register_asset",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-assets",
            title: "List assets + handoffs",
            tool: "list_assets",
            group: Group::Assets,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-asset-handoff",
            title: "Record an asset handoff",
            tool: "record_asset_handoff",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "register-chain",
            title: "Register/update a keeper chain",
            tool: "register_chain",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-chains",
            title: "List keeper chains",
            tool: "list_chains",
            group: Group::Assets,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-chain",
            title: "Read one keeper chain",
            tool: "get_chain",
            group: Group::Assets,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "run-chain-validation",
            title: "Run keeper-chain validation (recorded)",
            tool: "run_chain_validation",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "intake-session-record",
            title: "Intake a torogao session record",
            tool: "intake_session_record",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "activate-chain",
            title: "Activate a keeper chain",
            tool: "activate_chain",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-custody-refusal",
            title: "Record a custody refusal",
            tool: "record_custody_refusal",
            group: Group::Assets,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "register-portrait",
            title: "Register a portrait frame",
            tool: "register_portrait",
            group: Group::PortraitLock,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "lock-portrait",
            title: "Lock a portrait as frame of record",
            tool: "lock_portrait",
            group: Group::PortraitLock,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "get-portrait-lock",
            title: "Read one portrait-lock state",
            tool: "get_portrait_lock",
            group: Group::PortraitLock,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-portrait-locks",
            title: "List the portrait-lock manifest",
            tool: "list_portrait_locks",
            group: Group::PortraitLock,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-portrait-history",
            title: "List a character's portrait history",
            tool: "list_portrait_history",
            group: Group::PortraitLock,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "run-playtest",
            title: "Run + record playtest QA run",
            tool: "run_playtest",
            group: Group::Playtest,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "verify-replay",
            title: "Verify a recorded run replays identically",
            tool: "verify_replay",
            group: Group::Playtest,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "add-screenshot-spec",
            title: "Record a screenshot specification",
            tool: "add_screenshot_spec",
            group: Group::Playtest,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "record-defect",
            title: "Record a QA defect",
            tool: "record_defect",
            group: Group::Playtest,
            consequential: true,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-defects",
            title: "List QA defects",
            tool: "list_defects",
            group: Group::Playtest,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-channels",
            title: "List the channel registry",
            tool: "list_channels",
            group: Group::Channels,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "get-channel",
            title: "Read one channel record",
            tool: "get_channel",
            group: Group::Channels,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "prepare-handoff",
            title: "Prepare release handoff (plan-only)",
            tool: "prepare_handoff",
            group: Group::Channels,
            consequential: true,
            plan_only: true,
            needs_project: true,
        },
        WorkflowDef {
            id: "list-handoffs",
            title: "List prepared handoffs",
            tool: "list_handoffs",
            group: Group::Channels,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "register-channel-account",
            title: "Register a channel account (reference only)",
            tool: "register_channel_account",
            group: Group::Credentials,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "list-channel-accounts",
            title: "List channel accounts",
            tool: "list_channel_accounts",
            group: Group::Credentials,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "get-channel-account",
            title: "Read a channel's account records",
            tool: "get_channel_account",
            group: Group::Credentials,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "record-auth-verification",
            title: "Record an auth verification",
            tool: "record_auth_verification",
            group: Group::Credentials,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "credential-status",
            title: "Credential rollup per channel",
            tool: "credential_status",
            group: Group::Credentials,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "probe-channel-auth",
            title: "Describe a channel's auth probe",
            tool: "probe_channel_auth",
            group: Group::Credentials,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "publish-preflight",
            title: "Publish preflight (channel + gates + auth)",
            tool: "publish_preflight",
            group: Group::Credentials,
            consequential: false,
            plan_only: false,
            needs_project: true,
        },
        WorkflowDef {
            id: "colour-sample",
            title: "Measure one frame's colour",
            tool: "colour_sample",
            group: Group::Colour,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "colour-drift",
            title: "Signed colour drift between two frames",
            tool: "colour_drift",
            group: Group::Colour,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "pupil-screen",
            title: "Glowing-pupil screen",
            tool: "pupil_screen",
            group: Group::Colour,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "sheet-build",
            title: "Build a captioned contact sheet",
            tool: "sheet_build",
            group: Group::Verify,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "clip-verify-freeze",
            title: "Verify frozen clips' freeze hashes",
            tool: "clip_verify_freeze",
            group: Group::Verify,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "clip-verify-bind",
            title: "Verify clip bind reports",
            tool: "clip_verify_bind",
            group: Group::Verify,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "clip-verify-corpus",
            title: "Run the clip corpus sweep",
            tool: "clip_verify_corpus",
            group: Group::Verify,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "rig-bend-battery",
            title: "Run the A10.1 bend battery on a rig",
            tool: "rig_bend_battery",
            group: Group::Rig,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "rig-zone-census",
            title: "Face-zone census of a rig artefact",
            tool: "rig_zone_census",
            group: Group::Rig,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "rig-measure-bands",
            title: "Measure torso band circumferences",
            tool: "rig_measure_bands",
            group: Group::Rig,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "verdict-pack-build",
            title: "Assemble a verdict pack (D-629)",
            tool: "verdict_pack_build",
            group: Group::VerdictPacks,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "paint-fill",
            title: "Flood-fill line art + gap census",
            tool: "paint_fill",
            group: Group::PaintFill,
            consequential: true,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "paint-check-gaps",
            title: "Gap check over a line layer",
            tool: "paint_check_gaps",
            group: Group::SceneChecks,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "paint-check-unpainted",
            title: "Unpainted-region check over paint layers",
            tool: "paint_check_unpainted",
            group: Group::SceneChecks,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "paint-check-alpha",
            title: "Transparency (stray alpha) check",
            tool: "paint_check_alpha",
            group: Group::SceneChecks,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "vector-check-styles",
            title: "Style-reference check over a vector level",
            tool: "vector_check_styles",
            group: Group::SceneChecks,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "sprite-preset-dump",
            title: "Dump a built-in sprite-motion preset clip",
            tool: "sprite_preset_dump",
            group: Group::SpriteMotion,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "sprite-clip-inspect",
            title: "Inspect a sprite-motion clips document",
            tool: "sprite_clip_inspect",
            group: Group::SpriteMotion,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "sprite-clip-sample",
            title: "Sample a sprite-motion clip at fractional progress",
            tool: "sprite_clip_sample",
            group: Group::SpriteMotion,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
        WorkflowDef {
            id: "sprite-guide-eval",
            title: "Evaluate a sprite-motion guide channel",
            tool: "sprite_guide_eval",
            group: Group::SpriteMotion,
            consequential: false,
            plan_only: false,
            needs_project: false,
        },
    ]
}

/// Look one workflow up by id.
pub fn by_id(id: &str) -> Option<WorkflowDef> {
    catalogue().into_iter().find(|w| w.id == id)
}

/// The effective mode for a workflow under a requested mode:
/// plan-only workflows are always Plan; consequential ones
/// default to Plan unless Auto was explicitly requested for a
/// non-plan-only workflow.
pub fn effective_mode(def: &WorkflowDef, requested: Mode) -> Mode {
    if def.plan_only {
        return Mode::Plan;
    }
    requested
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_is_plan_only_and_consequential() {
        let def = by_id("prepare-handoff").expect("handoff workflow");
        assert!(def.plan_only);
        assert!(def.consequential);
        assert_eq!(effective_mode(&def, Mode::Auto), Mode::Plan);
    }

    #[test]
    fn catalogue_ids_are_unique_and_tools_named() {
        let cat = catalogue();
        let mut ids: Vec<&str> = cat.iter().map(|w| w.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), cat.len());
        assert!(cat.iter().all(|w| !w.tool.is_empty()));
    }

    #[test]
    fn read_workflows_may_run_auto() {
        let def = by_id("validate-story").expect("validate");
        assert!(!def.consequential);
        assert_eq!(effective_mode(&def, Mode::Auto), Mode::Auto);
    }

    /// The server's tool list as of the parity rewrite
    /// (2026-12-01, server 0.2.0: 82 tools, 17 groups). The
    /// live-server test checks this same set against the
    /// server's own `tools/list`; this pin keeps the unit
    /// suite honest without a server.
    const EXPECTED_TOOLS: [&str; 86] = [
        "get_genesis_state",
        "record_default_ruling",
        "record_clearance_sheet",
        "record_denylist",
        "create_project",
        "get_project",
        "list_projects",
        "update_project_meta",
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
        "declare_flag",
        "upsert_scene",
        "upsert_dialogue",
        "get_node",
        "list_nodes",
        "upsert_system",
        "list_systems",
        "set_reaction_profile",
        "preview_reaction",
        "upsert_arc",
        "validate_story",
        "upsert_level",
        "list_levels",
        "generate_playtest",
        "get_safety",
        "set_safety_surface",
        "audit_safety",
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
        "register_portrait",
        "lock_portrait",
        "get_portrait_lock",
        "list_portrait_locks",
        "list_portrait_history",
        "run_playtest",
        "verify_replay",
        "add_screenshot_spec",
        "record_defect",
        "list_defects",
        "list_channels",
        "get_channel",
        "prepare_handoff",
        "list_handoffs",
        "register_channel_account",
        "list_channel_accounts",
        "get_channel_account",
        "record_auth_verification",
        "credential_status",
        "probe_channel_auth",
        "publish_preflight",
        "colour_sample",
        "colour_drift",
        "pupil_screen",
        "sheet_build",
        "clip_verify_freeze",
        "clip_verify_bind",
        "clip_verify_corpus",
        "rig_bend_battery",
        "rig_zone_census",
        "rig_measure_bands",
        "verdict_pack_build",
        "paint_fill",
        "paint_check_gaps",
        "paint_check_unpainted",
        "paint_check_alpha",
        "vector_check_styles",
        "sprite_preset_dump",
        "sprite_clip_inspect",
        "sprite_clip_sample",
        "sprite_guide_eval",
    ];

    #[test]
    fn catalogue_covers_the_full_server_surface() {
        let cat = catalogue();
        let mut tools: Vec<&str> = cat.iter().map(|w| w.tool).collect();
        tools.sort_unstable();
        tools.dedup();
        assert_eq!(
            tools.len(),
            cat.len(),
            "each catalogue entry names a distinct tool"
        );
        let mut expected = EXPECTED_TOOLS.to_vec();
        expected.sort_unstable();
        assert_eq!(
            tools, expected,
            "catalogue must name every server tool exactly once"
        );
        for group in Group::ALL {
            assert!(
                cat.iter().any(|w| w.group == group),
                "group {} has no workflow",
                group.label()
            );
        }
    }
}
