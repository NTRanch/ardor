//! Served tool profiles: the binary's default session surface
//! is the core profile (the skill-driven slice of the contract
//! table, `contracts::CORE_TOOLS`); `--profile full` serves the
//! whole census of record. This suite spawns the real binary
//! both ways and pins both surfaces exactly, plus the refusal
//! shapes at the boundary. Half validation, half adversarial.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

use ardor::contracts::{CORE_TOOLS, contracts};

const MODERN: &str = "2026-07-28";
const TIMEOUT: Duration = Duration::from_secs(60);

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": "profiles-proof", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

fn scratch_home(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ardor-profiles-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

struct Session {
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: i64,
    _child: Child,
}

fn spawn_server(home: &Path, extra_args: &[&str]) -> Session {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ardor"))
        .arg("--home")
        .arg(home)
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ardor");
    let stdin = child.stdin.take().expect("stdin");
    let stdout: ChildStdout = child.stdout.take().expect("stdout");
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

    fn discover(&mut self) {
        let frame = self.rpc("server/discover", json!({"_meta": meta()}));
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
    }

    fn tool_names(&mut self) -> BTreeSet<String> {
        let frame = self.rpc("tools/list", json!({"_meta": meta()}));
        let tools = frame["result"]["tools"].as_array().expect("tools array");
        tools
            .iter()
            .map(|t| t["name"].as_str().expect("tool name").to_string())
            .collect()
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.rpc(
            "tools/call",
            json!({"name": name, "arguments": arguments, "_meta": meta()}),
        )
    }
}

// ---------- validation half ----------

#[test]
fn default_profile_serves_exactly_the_core_set() {
    let home = scratch_home("core");
    let mut session = spawn_server(&home, &[]);
    session.discover();
    let served = session.tool_names();
    let expected: BTreeSet<String> = CORE_TOOLS.iter().map(ToString::to_string).collect();
    assert_eq!(served, expected, "the default surface is the core set");
    drop(session);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn core_profile_answers_a_core_call() {
    let home = scratch_home("call");
    let mut session = spawn_server(&home, &[]);
    session.discover();
    let frame = session.call("list_projects", json!({}));
    let result = frame
        .get("result")
        .unwrap_or_else(|| panic!("list_projects refused under core: {frame}"));
    assert_ne!(
        result.get("isError").and_then(Value::as_bool),
        Some(true),
        "list_projects errored under core: {frame}"
    );
    drop(session);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn full_profile_serves_the_whole_census() {
    let home = scratch_home("full");
    let mut session = spawn_server(&home, &["--profile", "full"]);
    session.discover();
    let served = session.tool_names();
    let expected: BTreeSet<String> = contracts().iter().map(|c| c.name.to_string()).collect();
    assert_eq!(expected.len(), 178, "the census of record");
    assert_eq!(served, expected, "--profile full serves every contract");
    drop(session);
    let _ = std::fs::remove_dir_all(&home);
}

// ---------- adversarial half ----------

#[test]
fn core_profile_refuses_a_full_only_tool_by_name() {
    let home = scratch_home("refuse");
    let mut session = spawn_server(&home, &[]);
    session.discover();
    // declare_flag exists in the table but is not in the core
    // set: the refusal must name the active profile, in the
    // params shape (-32602), not a silent absence.
    let frame = session.call("declare_flag", json!({"project": "x", "name": "y"}));
    let error = frame
        .get("error")
        .unwrap_or_else(|| panic!("declare_flag was not refused under core: {frame}"));
    assert_eq!(error["code"].as_i64(), Some(-32602), "{frame}");
    let message = error["message"].as_str().unwrap_or("");
    assert!(
        message.contains("core") && message.contains("declare_flag"),
        "the refusal names the profile and the tool: {message}"
    );
    drop(session);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn unknown_tool_keeps_dispatchs_own_refusal_under_core() {
    let home = scratch_home("unknown");
    let mut session = spawn_server(&home, &[]);
    session.discover();
    let frame = session.call("no_such_tool", json!({}));
    let error = frame
        .get("error")
        .unwrap_or_else(|| panic!("unknown tool was not refused: {frame}"));
    assert_eq!(error["code"].as_i64(), Some(-32602), "{frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown tool"),
        "dispatch's refusal, not the profile gate's: {frame}"
    );
    drop(session);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn unknown_profile_value_is_a_startup_refusal() {
    let home = scratch_home("bogus");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ardor"))
        .arg("--home")
        .arg(&home)
        .arg("--profile")
        .arg("everything")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ardor");
    let status = child.wait().expect("wait for exit");
    assert_eq!(status.code(), Some(2), "unknown profile exits 2: {status}");
    let _ = std::fs::remove_dir_all(&home);
}
