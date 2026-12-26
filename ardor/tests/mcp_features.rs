//! Feature-wave wire pins (2026-12-11): the MCP feature classes
//! landed on the localization surface, probed end-to-end against
//! the real binary in the modern era —
//!
//! 1. `server/discover` carries the capability doc §1
//!    instructions verbatim and still advertises BOTH extensions
//!    (Tasks + UI) after the wiring.
//! 2. `tools/list` carries all four annotation hints on every
//!    one of the 178 tools, and `outputSchema` on exactly the
//!    seven tools §5 pinned from handler returns.
//! 3. Successful calls return `structuredContent` equal to the
//!    text payload (the text block is unchanged).
//! 4. `prompts/list` and `resources/templates/list` answer empty
//!    lists, not `-32601`.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const MODERN: &str = "2026-07-28";
const INSTRUCTIONS: &str = include_str!("../src/instructions.md");

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": "features-smoke", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    // This suite censuses and drives the full surface of
    // record, so it pins `--profile full` (the binary default
    // is the core profile; tests/mcp_profiles.rs pins that).
    fn spawn(home: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ardor"))
            .arg("--home")
            .arg(home)
            .arg("--profile")
            .arg("full")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn ardor");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Client {
            child,
            stdin,
            stdout,
            next_id: 0,
        }
    }

    fn call(&mut self, method: &str, mut params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        params
            .as_object_mut()
            .expect("params object")
            .insert("_meta".to_string(), meta());
        let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.stdin
            .write_all(line.to_string().as_bytes())
            .expect("write");
        self.stdin.write_all(b"\n").expect("write nl");
        self.stdin.flush().expect("flush");
        let mut buf = String::new();
        let n = self.stdout.read_line(&mut buf).expect("read");
        assert!(n > 0, "server closed the stream answering {method}");
        let response: Value = serde_json::from_str(&buf).expect("response is json");
        assert_eq!(response["id"], id, "response id matches request id");
        response
    }

    fn tool_raw(&mut self, name: &str, arguments: Value) -> Value {
        self.call("tools/call", json!({"name": name, "arguments": arguments}))
    }

    fn close(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}

fn scratch_home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ardor-features-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn feature_wave_wire_surface() {
    let home = scratch_home("wire");
    let mut client = Client::spawn(&home);

    // 1. Discover: instructions verbatim + both extensions.
    let discover = client.call("server/discover", json!({}));
    let result = &discover["result"];
    assert_eq!(result["supportedVersions"], json!([MODERN]));
    assert_eq!(
        result["instructions"], INSTRUCTIONS,
        "discover must serve the doc §1 string verbatim"
    );
    let extensions = &result["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/tasks"],
        json!({}),
        "tasks extension still advertised: {extensions}"
    );
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "UI extension still advertised: {extensions}"
    );

    // 2. tools/list: 178 tools, annotations everywhere, schemas
    // on exactly the pinned seven.
    let list = client.call("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 178, "the census of record");
    let mut with_schema: Vec<&str> = Vec::new();
    for tool in tools {
        let ann = &tool["annotations"];
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(
                ann[hint].is_boolean(),
                "{} must carry {hint}: {ann}",
                tool["name"]
            );
        }
        if tool.get("outputSchema").is_some() {
            with_schema.push(tool["name"].as_str().unwrap());
        }
    }
    with_schema.sort_unstable();
    assert_eq!(
        with_schema,
        [
            "credential_status",
            "get_canon_census",
            "get_project",
            "list_projects",
            "publish_preflight",
            "run_playtest",
            "verify_replay"
        ]
    );

    // 3. structuredContent rides alongside the unchanged text.
    let created = client.tool_raw(
        "create_project",
        json!({"slug": "feat", "name": "Features", "rating": "all_ages"}),
    );
    assert_ne!(created["result"]["isError"], json!(true), "{created}");
    let census = client.tool_raw("get_canon_census", json!({"project": "feat"}));
    let result = &census["result"];
    assert_ne!(result["isError"], json!(true), "{census}");
    let structured = &result["structuredContent"];
    assert!(
        structured.is_object(),
        "structuredContent present: {result}"
    );
    let text = result["content"][0]["text"].as_str().expect("text block");
    let parsed: Value = serde_json::from_str(text).expect("text payload is json");
    assert_eq!(
        *structured, parsed,
        "structuredContent equals the text payload"
    );
    // The declared schema's required keys are all in the return.
    for key in [
        "project",
        "gate",
        "census",
        "status",
        "runs_recorded",
        "latest_run",
    ] {
        assert!(
            structured.get(key).is_some(),
            "get_canon_census return carries schema-required key {key}: {structured}"
        );
    }

    // 4. Empty lists, not -32601.
    let prompts = client.call("prompts/list", json!({}));
    assert_eq!(prompts["result"]["prompts"], json!([]), "{prompts}");
    let templates = client.call("resources/templates/list", json!({}));
    assert_eq!(
        templates["result"]["resourceTemplates"],
        json!([]),
        "{templates}"
    );

    client.close();
    std::fs::remove_dir_all(home).unwrap();
}
