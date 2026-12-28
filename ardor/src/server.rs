//! The rmcp server: tool surface and handler dispatch.
//!
//! Ardor is born on the fleet's standardized pattern (D-113,
//! proven in WS1): rmcp owns the envelope, the era guard (see
//! `guard.rs`) owns the stdio front door, and this type owns the
//! tools. Domain work lives in `tools.rs` behind the decide()
//! gate in `gate.rs`.
//!
//! Modern-only posture lives in two places: the era guard refuses
//! `initialize` before the SDK sees it, and
//! [`ServerHandler::supported_protocol_versions`] pins this
//! handler to 2026-07-28, so `server/discover` advertises exactly
//! one version and the SDK validates every request's `_meta`
//! against it.
//!
//! The MCP Apps surface (SEP-1865) rides this handler: the
//! capabilities advertise `io.modelcontextprotocol/ui`, and
//! `list_projects` links the project-state-board App resource
//! (see `app.rs`). Its text result is unchanged — the App is
//! an enhancement, never the only path to the project state.
//!
//! Failure taxonomy (fleet-wide): params failures return as
//! protocol errors (`-32602`); domain failures — gate refusals,
//! missing state — return as `isError` content carrying the
//! stable code as compact JSON. Success payloads are pretty JSON
//! text content.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelTaskParams, ContentBlock,
    DetailedTask, ExtensionCapabilities, GetTaskParams, GetTaskResult, Implementation,
    InitializeResult, InputRequests, ListPromptsResult, ListResourceTemplatesResult,
    ListResourcesResult, ListToolsResult, PaginatedRequestParams, ProtocolVersion,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, ResourceContents,
    ServerCapabilities, Task as WireTask, TaskPayload, Tool, ToolAnnotations, UpdateTaskParams,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};

use crate::app;
use crate::store::Store;
use crate::tools;

/// The server instructions, authored as their own file and
/// embedded verbatim (capability doc §1: the draft string,
/// wired 2026-12-11 — 1,959 chars, first line 228). The limits
/// test below pins both counts, so the served string cannot
/// drift from the doc or past the client ceilings (2,048 total
/// / 250 first line) silently.
pub const INSTRUCTIONS: &str = include_str!("instructions.md");

/// The tool catalog under one served profile: a projection of
/// the single contract table in `contracts` -- the same table
/// dispatch validates against, so the advertised surface and
/// the enforced surface cannot drift apart -- filtered to the
/// profile's slice of the table.
fn tool_definitions_in(profile: crate::contracts::ToolProfile) -> Vec<Tool> {
    crate::contracts::contracts()
        .iter()
        .filter(|contract| profile.includes(contract.name))
        .map(|contract| {
            let profile = contract.annotations;
            let mut tool = Tool::new(contract.name, contract.description, contract.schema.clone())
                .with_annotations(ToolAnnotations::from_raw(
                    None,
                    Some(profile.read_only),
                    Some(profile.destructive),
                    Some(profile.idempotent),
                    Some(profile.open_world),
                ));
            // Declared output schemas (capability doc §5) ride
            // only where pinned from the handler's return.
            if let Some(output_schema) = &contract.output_schema {
                tool = tool.with_raw_output_schema(Arc::new(output_schema.clone()));
            }
            // The MCP Apps link (SEP-1865): `list_projects` is the
            // project state board's backing tool, so its definition
            // carries the board's `ui://` URI for hosts to prefetch.
            // The tool's results are untouched by the link.
            if contract.name == "list_projects" {
                tool.meta = Some(app::tool_ui_meta());
            }
            tool
        })
        .collect()
}

/// The server handler: one store behind a mutex; calls serialize,
/// and the blocking dispatch runs on a blocking thread so file I/O
/// cannot stall the runtime.
pub struct ArdorServer {
    store: Arc<Mutex<Store>>,
    /// The served tool profile: `tools/list` advertises this
    /// slice of the contract table, and calls outside it are
    /// refused at the gate in `call_tool`.
    profile: crate::contracts::ToolProfile,
}

impl ArdorServer {
    pub fn new(store: Store, profile: crate::contracts::ToolProfile) -> Self {
        ArdorServer {
            store: Arc::new(Mutex::new(store)),
            profile,
        }
    }
}

/// Project one core task handle (`tasks::Task`) onto the
/// SEP-2663 wire shape. The core carries no wall-clock
/// timestamps (this crate forbids ambient time: every record is
/// reproducible from its inputs), and the wire requires
/// created/updated stamps — so both ride the epoch, and the
/// handle's own poll/TTL values carry the timing contract.
fn detailed_task(task: &crate::tasks::Task) -> DetailedTask {
    use crate::tasks::Status;
    let payload = match task.status {
        Status::Working => TaskPayload::Working,
        Status::Cancelled => TaskPayload::Cancelled,
        Status::Completed => {
            let parsed: Value = task
                .result
                .as_deref()
                .and_then(|r| serde_json::from_str(r).ok())
                .unwrap_or(Value::Null);
            let result = match parsed {
                Value::Object(map) => map,
                other => {
                    let mut map = serde_json::Map::new();
                    map.insert("result".to_string(), other);
                    map
                }
            };
            TaskPayload::Completed { result }
        }
        Status::Failed => {
            let mut error = serde_json::Map::new();
            error.insert("code".to_string(), json!(-32603));
            error.insert(
                "message".to_string(),
                json!(task.error.as_deref().unwrap_or("task failed")),
            );
            TaskPayload::Failed { error }
        }
        Status::InputRequired => {
            // The core's holds are (key, prompt) pairs; on the
            // wire each becomes an elicitation request carrying
            // the prompt. A shape the SDK cannot parse degrades
            // to an empty request map, never a fabricated one.
            let wire: Value = Value::Object(
                task.input_requests
                    .iter()
                    .map(|(key, prompt)| {
                        (
                            key.clone(),
                            json!({
                                "method": "elicitation/create",
                                "params": {
                                    "message": prompt,
                                    "requestedSchema": {"type": "object", "properties": {}}
                                }
                            }),
                        )
                    })
                    .collect(),
            );
            let input_requests: InputRequests = serde_json::from_value(wire).unwrap_or_default();
            TaskPayload::InputRequired { input_requests }
        }
    };
    let wire = WireTask::new(
        task.id.clone(),
        payload.status(),
        "1970-01-01T00:00:00Z",
        "1970-01-01T00:00:00Z",
    )
    .with_ttl_ms(task.ttl_ms)
    .with_poll_interval_ms(task.poll_ms);
    DetailedTask::new(wire, payload)
}

impl ServerHandler for ArdorServer {
    fn get_info(&self) -> InitializeResult {
        let mut server_info = Implementation::default();
        server_info.name = "ardor".to_string();
        server_info.version = env!("CARGO_PKG_VERSION").to_string();
        let mut info = InitializeResult::default();
        info.protocol_version = ProtocolVersion::V_2026_07_28;
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .enable_tasks()
            .build();
        // The builder's enable_tasks() seeds the extensions map with
        // the Tasks extension; the UI extension joins it in the same
        // map -- neither lineage's advertised surface is dropped.
        let mut extensions: ExtensionCapabilities =
            capabilities.extensions.take().unwrap_or_default();
        extensions.insert(app::UI_EXTENSION_ID.to_string(), app::extension_settings());
        capabilities.extensions = Some(extensions);
        info.capabilities = capabilities;
        info.server_info = server_info;
        info.instructions = Some(INSTRUCTIONS.to_string());
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions_in(self.profile),
            ..Default::default()
        })
    }

    /// The server defines no prompts; the era's shape for a
    /// probed list method is an empty list, not `-32601`
    /// (capability doc §6 gap 4). The capability stays
    /// undeclared — this only makes the probe answer clean.
    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::default())
    }

    /// Same empty-list discipline for resource templates: the
    /// one resource is a fixed URI with no template variables.
    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        Ok(ListResourceTemplatesResult::default())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            resources: vec![app::board_resource()],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if request.uri != app::BOARD_URI {
            return Err(ErrorData::invalid_params(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        let store = Arc::clone(&self.store);
        let outcome = tokio::task::spawn_blocking(move || {
            let mut guard = store.lock().expect("store mutex poisoned");
            app::render_board(&mut guard)
        })
        .await;
        match outcome {
            Ok(html) => Ok(
                ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
                    uri: app::BOARD_URI.to_string(),
                    mime_type: Some(app::APP_MIME_TYPE.to_string()),
                    text: html,
                    meta: Some(app::resource_ui_meta()),
                }])
                .into(),
            ),
            Err(join) => Err(ErrorData::internal_error(
                format!("render task failed: {join}"),
                None,
            )),
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        // Profile gate: a real tool outside the served profile
        // is refused with the same params shape dispatch gives
        // an unknown tool, naming the active profile. Unknown
        // names fall through to dispatch's own refusal.
        if crate::contracts::by_name(&name).is_some() && !self.profile.includes(&name) {
            return Err(ErrorData::invalid_params(
                format!(
                    "tool not served under the {} profile: {name}",
                    self.profile.as_str()
                ),
                None,
            ));
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let store = Arc::clone(&self.store);
        let outcome = tokio::task::spawn_blocking(move || {
            let mut guard = store.lock().expect("store mutex poisoned");
            tools::dispatch(&mut guard, &name, &arguments)
        })
        .await;
        match outcome {
            Ok(Ok(payload)) => {
                // Structured output (capability doc §5): the
                // payload dispatch already returns as a structured
                // Value rides as `structuredContent` alongside the
                // pretty text block — the text is unchanged, so
                // text-only clients see exactly what they saw.
                let mut result = CallToolResult::success(vec![ContentBlock::text(
                    serde_json::to_string_pretty(&payload).unwrap_or_default(),
                )]);
                result.structured_content = Some(payload);
                Ok(result.into())
            }
            Ok(Err(failure)) if failure.is_params => {
                Err(ErrorData::invalid_params(failure.message, None))
            }
            Ok(Err(failure)) => Ok(CallToolResult::error(vec![ContentBlock::text(
                serde_json::to_string(&json!({
                    "error": {"code": failure.code, "message": failure.message}
                }))
                .unwrap_or_default(),
            )])
            .into()),
            Err(join) => Err(ErrorData::internal_error(
                format!("tool task failed: {join}"),
                None,
            )),
        }
    }

    /// SEP-2663 `tasks/get`: the handle's current status view,
    /// read from the persisted Tasks store — the same store the
    /// in-band `loc_job_status` reads, so both paths agree.
    async fn get_task(
        &self,
        request: GetTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, ErrorData> {
        let store = self.store.lock().expect("store mutex poisoned");
        let tasks = store
            .load_task_store()
            .map_err(|e| ErrorData::internal_error(e.message, None))?;
        let Some(task) = tasks.get(&request.task_id) else {
            return Err(ErrorData::invalid_params(
                format!("unknown task {}", request.task_id),
                None,
            ));
        };
        Ok(GetTaskResult::new(detailed_task(&task)))
    }

    /// SEP-2663 `tasks/update`: supply the input an
    /// `input_required` hold waits on; the handle returns to
    /// `working`. Terminal and unknown handles refuse.
    async fn update_task(
        &self,
        request: UpdateTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        let store = self.store.lock().expect("store mutex poisoned");
        let mut tasks = store
            .load_task_store()
            .map_err(|e| ErrorData::internal_error(e.message, None))?;
        tasks
            .update(&request.task_id)
            .map_err(|e| ErrorData::invalid_params(e, None))?;
        store
            .save_task_store(&tasks)
            .map_err(|e| ErrorData::internal_error(e.message, None))?;
        Ok(())
    }

    /// SEP-2663 `tasks/cancel`: cooperative cancellation.
    /// Terminal handles refuse — a finished record is final.
    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        let store = self.store.lock().expect("store mutex poisoned");
        let mut tasks = store
            .load_task_store()
            .map_err(|e| ErrorData::internal_error(e.message, None))?;
        tasks
            .cancel(&request.task_id)
            .map_err(|e| ErrorData::invalid_params(e, None))?;
        store
            .save_task_store(&tasks)
            .map_err(|e| ErrorData::internal_error(e.message, None))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_server(tag: &str) -> (ArdorServer, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("ardor-server-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        (
            ArdorServer::new(store, crate::contracts::ToolProfile::Full),
            dir,
        )
    }

    // validation half
    #[test]
    fn get_info_advertises_the_tasks_extension() {
        let (server, dir) = temp_server("info");
        let info = server.get_info();
        let caps = serde_json::to_value(&info.capabilities).unwrap();
        assert_eq!(
            caps["extensions"]["io.modelcontextprotocol/tasks"],
            json!({}),
            "tasks extension must ride beside the tools capability: {caps}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detailed_task_projects_core_states() {
        let mut store = crate::tasks::Store::new();
        let id = store.create("loc_translate_job");
        let view = serde_json::to_value(detailed_task(&store.get(&id).unwrap())).unwrap();
        assert_eq!(
            view["taskId"],
            json!(id),
            "the projection carries the minted id"
        );
        assert_eq!(view["status"], "working");
        assert_eq!(view["pollIntervalMs"], 250);
        store
            .complete(&id, "{\"translated\":2}".to_string())
            .unwrap();
        let view = serde_json::to_value(detailed_task(&store.get(&id).unwrap())).unwrap();
        assert_eq!(view["status"], "completed");
        assert_eq!(view["result"]["translated"], 2);
    }

    #[test]
    fn get_info_advertises_both_extensions() {
        let (server, dir) = temp_server("info-both");
        let info = server.get_info();
        let caps = serde_json::to_value(&info.capabilities).unwrap();
        assert_eq!(
            caps["extensions"]["io.modelcontextprotocol/tasks"],
            json!({}),
            "tasks extension must stay advertised: {caps}"
        );
        assert_eq!(
            caps["extensions"]["io.modelcontextprotocol/ui"]["mimeTypes"],
            json!(["text/html;profile=mcp-app"]),
            "UI extension must stay advertised: {caps}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instructions_are_present_and_within_limits() {
        assert!(!INSTRUCTIONS.trim().is_empty());
        // Pinned counts (capability doc §1): the served string is
        // the doc's draft, byte for byte.
        assert_eq!(INSTRUCTIONS.chars().count(), 1_959);
        assert!(INSTRUCTIONS.chars().count() <= 2_048);
        let first_line = INSTRUCTIONS.lines().next().unwrap_or("");
        assert_eq!(first_line.chars().count(), 228);
        assert!(first_line.chars().count() <= 250);
    }

    #[test]
    fn instructions_first_line_is_self_sufficient() {
        let first_line = INSTRUCTIONS.lines().next().unwrap_or("");
        assert!(
            first_line.contains("list_projects"),
            "first line must carry the read-first rule's key tool: {first_line}"
        );
    }

    #[test]
    fn instructions_name_only_real_tools() {
        let names: std::collections::BTreeSet<&str> = crate::contracts::contracts()
            .iter()
            .map(|c| c.name)
            .collect();
        for token in
            INSTRUCTIONS.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '*'))
        {
            if !token.contains('_') {
                continue;
            }
            if let Some(prefix) = token.strip_suffix('*') {
                // A glob (declare_*, loc_*): its prefix must match
                // at least one real tool.
                assert!(
                    names.iter().any(|n| n.starts_with(prefix)),
                    "instructions glob {token} matches no tool"
                );
            } else {
                assert!(
                    names.contains(token),
                    "instructions name a nonexistent tool: {token}"
                );
            }
        }
    }

    #[test]
    fn every_tool_carries_its_doc_annotation_profile() {
        use crate::contracts::{
            PROFILE_APPEND_WRITE, PROFILE_DECLARATIVE_WRITE, PROFILE_DESTRUCTIVE_IDEMPOTENT,
            PROFILE_DESTRUCTIVE_WRITE, PROFILE_OUTPUT_BUILD, PROFILE_READ, PROFILE_SESSION_REWIND,
        };
        let defs = tool_definitions_in(crate::contracts::ToolProfile::Full);
        assert_eq!(defs.len(), 200, "the census of record");
        let (mut read, mut decl, mut append, mut output, mut dest_idem, mut dest, mut rewind) =
            (0, 0, 0, 0, 0, 0, 0);
        for tool in &defs {
            let ann = tool
                .annotations
                .as_ref()
                .unwrap_or_else(|| panic!("{} carries no annotations", tool.name));
            assert!(
                ann.read_only_hint.is_some()
                    && ann.destructive_hint.is_some()
                    && ann.idempotent_hint.is_some()
                    && ann.open_world_hint.is_some(),
                "{} must set all four hints explicitly",
                tool.name
            );
            let profile = crate::contracts::AnnotationProfile {
                read_only: ann.read_only_hint.unwrap(),
                destructive: ann.destructive_hint.unwrap(),
                idempotent: ann.idempotent_hint.unwrap(),
                open_world: ann.open_world_hint.unwrap(),
            };
            // The served hints are the contract table's profile.
            let contract = crate::contracts::by_name(&tool.name).unwrap();
            assert_eq!(profile, contract.annotations, "{}", tool.name);
            if profile == PROFILE_READ {
                read += 1;
            } else if profile == PROFILE_DECLARATIVE_WRITE {
                decl += 1;
            } else if profile == PROFILE_APPEND_WRITE {
                append += 1;
            } else if profile == PROFILE_OUTPUT_BUILD {
                output += 1;
            } else if profile == PROFILE_DESTRUCTIVE_IDEMPOTENT {
                dest_idem += 1;
            } else if profile == PROFILE_DESTRUCTIVE_WRITE {
                dest += 1;
            } else if profile == PROFILE_SESSION_REWIND {
                rewind += 1;
            } else {
                panic!(
                    "{} has an unprofiled annotation shape {profile:?}",
                    tool.name
                );
            }
        }
        // Capability doc §3 counts. Declarative and output-build
        // share hint values, as do append and session-rewind, so
        // the value-level census is: reads 96; F/F/T/F 72
        // (65 declarative + 7 output); F/F/F/F 28 (26 append +
        // 2 rewind); F/T/T/F 3; F/T/F/F 1. (Group 30 added five
        // reads and one output build, 2026-12-28.)
        assert_eq!(read, 96);
        assert_eq!(decl + output, 72);
        assert_eq!(append + rewind, 28);
        assert_eq!(dest_idem, 3);
        assert_eq!(dest, 1);
    }

    #[test]
    fn output_schemas_declared_exactly_for_the_pinned_candidates() {
        let defs = tool_definitions_in(crate::contracts::ToolProfile::Full);
        let with_schema: std::collections::BTreeSet<&str> = defs
            .iter()
            .filter(|t| t.output_schema.is_some())
            .map(|t| t.name.as_ref())
            .collect();
        let expected: std::collections::BTreeSet<&str> = [
            "credential_status",
            "get_canon_census",
            "get_project",
            "list_projects",
            "publish_preflight",
            "run_playtest",
            "verify_replay",
        ]
        .into_iter()
        .collect();
        assert_eq!(with_schema, expected);
    }

    // adversarial half
    #[test]
    fn detailed_task_input_required_carries_requests() {
        let mut store = crate::tasks::Store::new();
        let id = store.create("loc_translate_job");
        store
            .request_input(&id, "review", "review the drafts?")
            .unwrap();
        let view = serde_json::to_value(detailed_task(&store.get(&id).unwrap())).unwrap();
        assert_eq!(view["status"], "input_required");
        assert!(
            view.get("inputRequests").is_some(),
            "input_required wire shape requires inputRequests: {view}"
        );
    }
}
