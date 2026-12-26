//! The MCP Apps protocol proof (SEP-1865) for the project
//! state board.
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against a fixture server home:
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the board must be listable and readable as a `ui://`
//!   resource with the Apps MIME type, and `list_projects` must
//!   carry the `_meta.ui.resourceUri` link on its definition.
//! - Session B withholds the extension: `list_projects` must
//!   return its text result BYTE-IDENTICAL to session A's —
//!   the App is an enhancement, never the only path.
//!
//! Plus adversarial reads: an unknown `ui://` URI is a typed
//! refusal, a URI-less read is refused at the era guard, and a
//! defect title carrying markup cannot break out of the
//! board's embedded JSON block.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use rmcp::ServerHandler;
use serde_json::{Value, json};

use ardor::app;
use ardor::server::ArdorServer;
use ardor::store::Store;

const TIMEOUT: Duration = Duration::from_secs(60);
const MODERN: &str = "2026-07-28";

// ---------- fixture home ----------

fn fixture_home(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ardor-apps-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

// ---------- scripted client ----------

struct Session {
    stdin: std::process::ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: i64,
    _child: Child,
}

fn spawn_server(home: &Path) -> Session {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ardor"))
        .arg("--home")
        .arg(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ardor");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Session {
        stdin,
        lines: rx,
        next_id: 0,
        _child: child,
    }
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": "apps-proof", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": client_capabilities,
    })
}

impl Session {
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("no response to {method} within {TIMEOUT:?}"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame.get("id").and_then(Value::as_i64) == Some(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, client_capabilities: Value) -> Value {
        let frame = self.rpc(
            "server/discover",
            json!({"_meta": meta(client_capabilities)}),
        );
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    /// A tool call expected to succeed; returns the RAW text
    /// content (the byte-identical comparison works on this).
    fn tool_text(&mut self, name: &str, arguments: Value, caps: &Value) -> String {
        let frame = self.rpc(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments,
                "_meta": meta(caps.clone()),
            }),
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result for {name}: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "{name} errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

fn ui_caps() -> Value {
    json!({"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}})
}

/// Author the fixture project in session A: one project with a
/// defect whose title carries markup.
fn author_fixture(session: &mut Session, caps: &Value) {
    let created: Value = serde_json::from_str(&session.tool_text(
        "create_project",
        json!({
            "name": "Fixture Game",
            "slug": "fixture-game",
            "engine": "bevy",
            "rating": "adult",
            "age_gate": "18+ age confirmation on first launch",
            "content_tags": ["romance"]
        }),
        caps,
    ))
    .expect("create_project payload is JSON");
    assert_eq!(created["created"], true);
    session.tool_text(
        "record_defect",
        json!({
            "project": "fixture-game",
            "defect": {
                "id": "d-1",
                "title": "Board </script><script>alert(1)</script> probe",
                "severity": "low"
            }
        }),
        caps,
    );
}

// ---------- validation half ----------

#[test]
fn capabilities_advertise_the_apps_extension() {
    let root = fixture_home("caps");
    let store = Store::open(&root).expect("open fixture store");
    let server = ArdorServer::new(store, ardor::contracts::ToolProfile::Full);
    let info = server.get_info();
    let caps = &info.capabilities;
    assert!(caps.tools.is_some(), "tools capability kept");
    assert!(caps.resources.is_some(), "resources capability added");
    let extensions = caps.extensions.as_ref().expect("extensions advertised");
    let ui = extensions
        .get(app::UI_EXTENSION_ID)
        .expect("Apps extension advertised");
    assert_eq!(ui["mimeTypes"], json!([app::APP_MIME_TYPE]));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn board_renders_the_fixture_project() {
    let root = fixture_home("render");
    let mut store = Store::open(&root).expect("open fixture store");
    ardor::tools::dispatch(
        &mut store,
        "create_project",
        &json!({
            "name": "Fixture Game",
            "slug": "fixture-game",
            "engine": "bevy",
            "rating": "adult",
            "age_gate": "18+ age confirmation on first launch",
            "content_tags": ["romance"]
        }),
    )
    .map_err(|f| f.message)
    .expect("create fixture project");
    let html = app::render_board(&mut store);
    assert!(html.contains("Project state board"), "page title present");
    assert!(
        html.contains("\"slug\":\"fixture-game\""),
        "fixture project in payload"
    );
    assert!(
        !html.contains("src=\"http"),
        "no external resources: the CSP promise is kept by construction"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let root = fixture_home("proto");
    let caps = ui_caps();

    // Session A — the client declares the Apps extension.
    let mut a = spawn_server(&root);
    let discovered = a.discover(caps.clone());
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );

    author_fixture(&mut a, &caps);

    let frame = a.rpc("resources/list", json!({"_meta": meta(caps.clone())}));
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1, "exactly the board resource");
    let resource = &resources[0];
    assert_eq!(resource["uri"], app::BOARD_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        resource["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "resource _meta.ui carries the no-external-origins CSP"
    );
    assert_eq!(
        resource["_meta"]["ui"]["permissions"],
        json!({}),
        "no host permissions requested"
    );

    let frame = a.rpc(
        "resources/read",
        json!({"uri": app::BOARD_URI, "_meta": meta(caps.clone())}),
    );
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(
        html.contains("\"slug\":\"fixture-game\""),
        "board is live data: fixture project in payload"
    );
    assert!(html.contains("id=\"board-data\""), "payload block present");
    assert_eq!(
        html.matches("</script>").count(),
        2,
        "the markup-carrying defect title cannot close the embedded block"
    );
    assert!(
        html.contains("\\u003c/script>"),
        "the payload's closing tag is present only escaped"
    );

    let frame = a.rpc("tools/list", json!({"_meta": meta(caps.clone())}));
    let tools = frame["result"]["tools"].as_array().expect("tools array");
    let backing = tools
        .iter()
        .find(|t| t["name"] == "list_projects")
        .expect("list_projects served");
    assert_eq!(
        backing["_meta"]["ui"]["resourceUri"],
        app::BOARD_URI,
        "the backing tool links its App resource on its definition"
    );

    let text_a = a.tool_text("list_projects", json!({}), &caps);
    let parsed_a: Value = serde_json::from_str(&text_a).expect("list_projects text is JSON");
    assert_eq!(parsed_a["count"], 1);
    assert_eq!(parsed_a["projects"][0]["slug"], "fixture-game");
    drop(a);

    // Session B — the client withholds the extension entirely.
    let mut b = spawn_server(&root);
    b.discover(json!({}));
    let text_b = b.tool_text("list_projects", json!({}), &json!({}));
    assert_eq!(
        text_a, text_b,
        "the list_projects text is BYTE-IDENTICAL with and without the extension"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&root);
}

// ---------- adversarial half ----------

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let root = fixture_home("refusal");
    let mut s = spawn_server(&root);
    s.discover(json!({}));
    let frame = s.rpc(
        "resources/read",
        json!({"uri": "ui://ardor/nope", "_meta": meta(json!({}))}),
    );
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "invalid params: {frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource: ui://ardor/nope"),
        "message names the refused URI: {frame}"
    );
    drop(s);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let root = fixture_home("guard");
    let mut s = spawn_server(&root);
    s.discover(json!({}));
    let frame = s.rpc("resources/read", json!({"_meta": meta(json!({}))}));
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "guard params error: {frame}");
    assert_eq!(error["message"], "resources/read requires a uri");
    drop(s);
    let _ = std::fs::remove_dir_all(&root);
}
