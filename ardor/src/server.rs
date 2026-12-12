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
    InitializeResult, InputRequests, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    ResourceContents, ServerCapabilities, Task as WireTask, TaskPayload, Tool, UpdateTaskParams,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};

use crate::app;
use crate::store::Store;
use crate::tools;

const INSTRUCTIONS: &str = "Ardor — the NTRanch game/app maker: author adult games and apps as \
    gated project state. Every canonical write passes a decide() gate (canon + safety) before it \
    lands; safety surfaces (stop/safeword, accessibility, aftercare, purge) are never \
    progression-gated. Deterministic playtest generation replays the authored graph under a \
    seed. Release handoffs are prepared records for the channel registry's executors; channel \
    credentials are managed as references and status only — Ardor never holds a credential value.";

/// The tool catalog: a projection of the single contract table
/// in `contracts` -- the same table dispatch validates against,
/// so the advertised surface and the enforced surface cannot
/// drift apart.
fn tool_definitions() -> Vec<Tool> {
    crate::contracts::contracts()
        .iter()
        .map(|contract| {
            let mut tool = Tool::new(contract.name, contract.description, contract.schema.clone());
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
}

impl ArdorServer {
    pub fn new(store: Store) -> Self {
        ArdorServer {
            store: Arc::new(Mutex::new(store)),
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
            tools: tool_definitions(),
            ..Default::default()
        })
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
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let store = Arc::clone(&self.store);
        let outcome = tokio::task::spawn_blocking(move || {
            let mut guard = store.lock().expect("store mutex poisoned");
            tools::dispatch(&mut guard, &name, &arguments)
        })
        .await;
        match outcome {
            Ok(Ok(payload)) => Ok(CallToolResult::success(vec![ContentBlock::text(
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            )])
            .into()),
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
        (ArdorServer::new(store), dir)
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
        assert_eq!(view["taskId"], "task-1");
        assert_eq!(view["status"], "working");
        assert_eq!(view["pollIntervalMs"], 250);
        store
            .complete(&id, "{\"translated\":2}".to_string())
            .unwrap();
        let view = serde_json::to_value(detailed_task(&store.get(&id).unwrap())).unwrap();
        assert_eq!(view["status"], "completed");
        assert_eq!(view["result"]["translated"], 2);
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
