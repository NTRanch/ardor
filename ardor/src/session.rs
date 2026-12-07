//! Editor-session brokering (group 20, ardor T2): ardor reaches
//! into a live Godot editor session for one of its titles.
//!
//! Two bindings of one session family run inside the editor (see
//! `ardor/contracts/` and `ardor/godot/`):
//! - `estate-editor-session/1` (addons/ardor_session) — read-only
//!   query surface, frozen at T1.
//! - `estate-editor-command/1` (addons/ardor_command) — the named-
//!   command surface: every mutation is a named command on an
//!   inspectable stack, per the estate editor command-stack
//!   standard. There is no direct-mutation path on either surface.
//!
//! These tools are the broker half (the shape meister reuses):
//! open by endpoint file, query, submit command batches, read the
//! stack, undo/redo. They hold no editor state of their own — each
//! call connects, authenticates, issues one op, and disconnects.
//!
//! The write gate: `editor_session_execute` runs ardor's decide()-
//! class check BEFORE forwarding. A batch is canon-touching when
//! any command is `project.set_setting` or targets a node at/under
//! a canon root (read live from the session's own project setting
//! `ardor_command/canon_roots`). A canon-touching, non-dry-run
//! batch with no `ruling_ref` is refused here with
//! `canon_gate_required` and never reaches the editor; the binding
//! enforces the same rule a second time at its own gate. A refused
//! batch mutates nothing on either side of the wire.
//!
//! Bloch: sfw mechanism — a general editor-session mechanism with
//! no title content; titles' canon roots and ruling references are
//! caller data.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

const QUERY_OPS: &[&str] = &[
    "session.describe",
    "session.ping",
    "godot.scenes.list",
    "godot.scene.current",
    "godot.nodes.tree",
    "godot.node.properties",
    "godot.resources.list",
    "godot.resource.properties",
    "godot.project.settings",
];

fn params(message: impl Into<String>) -> ToolFailure {
    ToolFailure::params(message)
}

fn domain(code: impl Into<String>, message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(code, message)
}

fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| params("arguments must be a JSON object"))
}

fn req_str(map: &Map<String, Value>, key: &str) -> R<String> {
    match map.get(key).and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(params(format!(
            "argument '{key}' (non-empty string) is required"
        ))),
    }
}

fn opt_str(map: &Map<String, Value>, key: &str) -> R<Option<String>> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err(params(format!("argument '{key}' must be a string"))),
    }
}

fn opt_bool(map: &Map<String, Value>, key: &str) -> R<Option<bool>> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        _ => Err(params(format!("argument '{key}' must be a boolean"))),
    }
}

// ---------------------------------------------------------------------
// Endpoint + wire
// ---------------------------------------------------------------------

struct Endpoint {
    host: String,
    port: u16,
    token: String,
}

fn read_endpoint(project_dir: &str, file: &str) -> R<Endpoint> {
    let path: PathBuf = PathBuf::from(project_dir).join(".ardor-session").join(file);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        domain(
            "session_unavailable",
            format!("no editor endpoint at {} ({e}); is the Godot editor open with the ardor session plugins enabled?", path.display()),
        )
    })?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| {
        domain(
            "session_unavailable",
            format!("endpoint file {} is not valid JSON ({e})", path.display()),
        )
    })?;
    let host = doc
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let port = doc.get("port").and_then(Value::as_u64).unwrap_or(0);
    let token = doc
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if host != "127.0.0.1" || port == 0 || token.is_empty() {
        return Err(domain(
            "session_unavailable",
            format!(
                "endpoint file {} does not name a loopback session",
                path.display()
            ),
        ));
    }
    Ok(Endpoint {
        host,
        port: port as u16,
        token,
    })
}

/// One authenticated request/response round-trip against a binding.
fn rpc(project_dir: &str, endpoint_file: &str, op: &str, args: Value) -> R<Value> {
    let ep = read_endpoint(project_dir, endpoint_file)?;
    let mut stream = TcpStream::connect((ep.host.as_str(), ep.port)).map_err(|e| {
        domain("session_unavailable", format!("cannot connect to the editor session ({e}); the endpoint may be stale — the editor decides liveness, not the file"))
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|e| domain("internal", e.to_string()))?,
    );

    let mut roundtrip = |frame: Value| -> R<Value> {
        let mut line =
            serde_json::to_string(&frame).map_err(|e| domain("internal", e.to_string()))?;
        line.push('\n');
        stream
            .write_all(line.as_bytes())
            .map_err(|e| domain("session_unavailable", format!("session write failed ({e})")))?;
        let mut resp = String::new();
        reader
            .read_line(&mut resp)
            .map_err(|e| domain("session_unavailable", format!("session read failed ({e})")))?;
        if resp.trim().is_empty() {
            return Err(domain(
                "session_unavailable",
                "the editor session closed the connection".to_string(),
            ));
        }
        let parsed: Value = serde_json::from_str(resp.trim()).map_err(|e| {
            domain(
                "internal",
                format!("session returned a non-JSON frame ({e})"),
            )
        })?;
        Ok(parsed)
    };

    let auth =
        roundtrip(json!({"v": 1, "id": 1, "op": "session.auth", "args": {"token": ep.token}}))?;
    if auth.get("ok").and_then(Value::as_bool) != Some(true) {
        let (code, message) = frame_error(&auth);
        return Err(domain(code, message));
    }
    let resp = roundtrip(json!({"v": 1, "id": 2, "op": op, "args": args}))?;
    if resp.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(resp.get("result").cloned().unwrap_or(Value::Null));
    }
    let (code, message) = frame_error(&resp);
    Err(domain(code, message))
}

fn frame_error(frame: &Value) -> (String, String) {
    let err = frame.get("error");
    let code = err
        .and_then(|e| e.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("internal")
        .to_string();
    let message = err
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("session error")
        .to_string();
    (code, message)
}

// ---------------------------------------------------------------------
// The canon gate (pure; unit-tested below)
// ---------------------------------------------------------------------

fn path_is_canon(path: &str, canon_roots: &[String]) -> bool {
    canon_roots.iter().any(|root| {
        root == "." || root.is_empty() || path == root || path.starts_with(&format!("{root}/"))
    })
}

/// Whether a command batch touches canon, by the command
/// contract's own rule: any `project.set_setting`, or a node
/// command whose target path (for add_child: the parent and the
/// effective child path; for reparent: the node and the new
/// parent) is at/under a canon root.
pub fn batch_is_canon(commands: &[Value], canon_roots: &[String]) -> bool {
    for cmd in commands {
        let Some(name) = cmd.get("name").and_then(Value::as_str) else {
            continue;
        };
        let args = cmd.get("args");
        let arg_str = |key: &str| {
            args.and_then(|a| a.get(key))
                .and_then(Value::as_str)
                .unwrap_or("")
        };
        match name {
            "project.set_setting" => return true,
            "node.set_property" | "node.remove" | "node.rename" => {
                if path_is_canon(arg_str("path"), canon_roots) {
                    return true;
                }
            }
            "node.add_child" => {
                let parent = arg_str("parent");
                let effective = if parent == "." || parent.is_empty() {
                    arg_str("name").to_string()
                } else {
                    format!("{parent}/{}", arg_str("name"))
                };
                if path_is_canon(parent, canon_roots) || path_is_canon(&effective, canon_roots) {
                    return true;
                }
            }
            "node.reparent" => {
                return path_is_canon(arg_str("path"), canon_roots)
                    || path_is_canon(arg_str("new_parent"), canon_roots);
            }
            _ => {}
        }
    }
    false
}

fn fetch_canon_roots(project_dir: &str) -> R<Vec<String>> {
    let result = rpc(
        project_dir,
        "endpoint.json",
        "godot.project.settings",
        json!({"keys": ["ardor_command/canon_roots"]}),
    )?;
    let mut roots = Vec::new();
    if let Some(arr) = result
        .get("settings")
        .and_then(|s| s.get("ardor_command/canon_roots"))
        .and_then(Value::as_array)
    {
        for item in arr {
            if let Some(s) = item.as_str() {
                roots.push(s.to_string());
            }
        }
    }
    Ok(roots)
}

// ---------------------------------------------------------------------
// Tools (group 20)
// ---------------------------------------------------------------------

pub fn editor_session_describe(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    let session = rpc(&project_dir, "endpoint.json", "session.describe", json!({}))?;
    let command = rpc(
        &project_dir,
        "command-endpoint.json",
        "command.describe",
        json!({}),
    )?;
    Ok(json!({"session": session, "command": command}))
}

pub fn editor_session_query(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    let op = req_str(&map, "op")?;
    if !QUERY_OPS.contains(&op.as_str()) {
        return Err(domain(
            "unknown_op",
            format!(
                "'{op}' is not a query op of estate-editor-session/1; mutations go through editor_session_execute as named commands"
            ),
        ));
    }
    let op_args = map.get("args").cloned().unwrap_or_else(|| json!({}));
    if !op_args.is_object() {
        return Err(params("argument 'args' must be an object"));
    }
    rpc(&project_dir, "endpoint.json", &op, op_args)
}

pub fn editor_session_execute(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    let commands = match map.get("commands") {
        Some(Value::Array(items)) => items.clone(),
        _ => {
            return Err(params(
                "argument 'commands' (array of command objects) is required",
            ));
        }
    };
    let dry_run = opt_bool(&map, "dry_run")?.unwrap_or(false);
    let ruling_ref = opt_str(&map, "ruling_ref")?;

    // The decide() gate, ardor-side, before anything is forwarded:
    // a canon-touching batch that is not a dry run needs its
    // recorded ruling reference. The binding re-checks at its own
    // gate; a batch refused here never reaches the editor.
    if !dry_run {
        let roots = fetch_canon_roots(&project_dir)?;
        if batch_is_canon(&commands, &roots) && ruling_ref.as_deref().unwrap_or("").is_empty() {
            return Err(domain(
                "canon_gate_required",
                "batch touches canon (project setting or a canon root) and carries no ruling_ref; refused at ardor's gate, nothing forwarded",
            ));
        }
    }

    let mut exec_args = Map::new();
    exec_args.insert("commands".to_string(), Value::Array(commands));
    if dry_run {
        exec_args.insert("dry_run".to_string(), json!(true));
    }
    if let Some(r) = ruling_ref {
        exec_args.insert("ruling_ref".to_string(), json!(r));
    }
    rpc(
        &project_dir,
        "command-endpoint.json",
        "command.execute",
        Value::Object(exec_args),
    )
}

pub fn editor_session_undo(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    rpc(
        &project_dir,
        "command-endpoint.json",
        "command.undo",
        json!({}),
    )
}

pub fn editor_session_redo(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    rpc(
        &project_dir,
        "command-endpoint.json",
        "command.redo",
        json!({}),
    )
}

pub fn editor_session_stack(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let project_dir = req_str(&map, "project_dir")?;
    rpc(
        &project_dir,
        "command-endpoint.json",
        "command.stack",
        json!({}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Vec<String> {
        vec!["CanonRoot".to_string()]
    }

    #[test]
    fn canon_by_setting_command() {
        let cmds = vec![json!({"name": "project.set_setting", "args": {"key": "a/b", "value": 1}})];
        assert!(batch_is_canon(&cmds, &[]));
    }

    #[test]
    fn canon_by_node_path() {
        let cmds = vec![
            json!({"name": "node.set_property", "args": {"path": "CanonRoot/CanonSprite", "property": "position", "value": 0}}),
        ];
        assert!(batch_is_canon(&cmds, &roots()));
        let cmds = vec![
            json!({"name": "node.set_property", "args": {"path": "PlantedSprite", "property": "position", "value": 0}}),
        ];
        assert!(!batch_is_canon(&cmds, &roots()));
    }

    #[test]
    fn canon_by_reparent_target() {
        let cmds = vec![
            json!({"name": "node.reparent", "args": {"path": "PlantedSprite", "new_parent": "CanonRoot"}}),
        ];
        assert!(batch_is_canon(&cmds, &roots()));
    }

    #[test]
    fn canon_by_add_child_effective_path() {
        let cmds = vec![
            json!({"name": "node.add_child", "args": {"parent": ".", "name": "CanonRoot", "type": "Node2D"}}),
        ];
        assert!(batch_is_canon(&cmds, &roots()));
        let cmds = vec![
            json!({"name": "node.add_child", "args": {"parent": "CanonRoot", "name": "Extra", "type": "Node2D"}}),
        ];
        assert!(batch_is_canon(&cmds, &roots()));
        let cmds = vec![
            json!({"name": "node.add_child", "args": {"parent": ".", "name": "Extra", "type": "Node2D"}}),
        ];
        assert!(!batch_is_canon(&cmds, &roots()));
    }

    #[test]
    fn root_dot_makes_everything_canon() {
        let cmds =
            vec![json!({"name": "node.rename", "args": {"path": "Anything", "name": "Other"}})];
        assert!(batch_is_canon(&cmds, &[".".to_string()]));
    }

    #[test]
    fn empty_batch_is_not_canon() {
        assert!(!batch_is_canon(&[], &roots()));
    }
}
