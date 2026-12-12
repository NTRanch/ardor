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
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ExtensionCapabilities,
    Implementation, InitializeResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    ResourceContents, ServerCapabilities, Tool,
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
            .build();
        let mut extensions = ExtensionCapabilities::new();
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
}
