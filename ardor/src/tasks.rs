//! MCP Tasks core (`io.modelcontextprotocol/tasks`, SEP-2663):
//! durable task handles over long-running tool work.
//!
//! Ported into ardor from the consolidated template render
//! (`mcp-consolidated-template-20261211/renders/qompassai/src/tasks.rs`,
//! estate code carried from the wannier task-server cell,
//! re-derived from ext-tasks @ 09781e8, Apache-2.0; no upstream
//! code copied). The port keeps the core's semantics exactly:
//! the handle is created BEFORE the work runs, the worker
//! completes/fails the handle, operator holds surface as
//! `input_required`, and terminal states refuse further
//! transitions.
//!
//! Ardor additions, all mechanical: each handle also records the
//! tool that created it and an optional stage string (the
//! localization cue's `census-pending` stage rides there), and
//! the store serializes to/from one JSON document so the file
//! store (`store::Store`) can persist it beside `accounts.json`
//! under the same write-temp-then-rename discipline. Clients
//! that did not negotiate the extension degrade in-band per the
//! localization design (RECORD §2): the ordinary tool result
//! carries the job id and `loc_job_status` / `loc_job_result`
//! read this same store.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

pub const EXT_ID: &str = "io.modelcontextprotocol/tasks";
pub const POLL_MS: u64 = 250;
pub const TTL_MS: u64 = 900_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Working,
    InputRequired,
    Completed,
    Failed,
    Cancelled,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Working => "working",
            Status::InputRequired => "input_required",
            Status::Completed => "completed",
            Status::Failed => "failed",
            Status::Cancelled => "cancelled",
        }
    }
    pub fn from_wire(s: &str) -> Option<Status> {
        match s {
            "working" => Some(Status::Working),
            "input_required" => Some(Status::InputRequired),
            "completed" => Some(Status::Completed),
            "failed" => Some(Status::Failed),
            "cancelled" => Some(Status::Cancelled),
            _ => None,
        }
    }
    pub fn terminal(self) -> bool {
        matches!(self, Status::Completed | Status::Failed | Status::Cancelled)
    }
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub tool: String,
    pub stage: Option<String>,
    pub status: Status,
    pub result: Option<String>,
    pub error: Option<String>,
    pub input_requests: BTreeMap<String, String>,
    pub poll_ms: u64,
    pub ttl_ms: u64,
}

impl Task {
    /// The wire-adjacent status view: what `tasks/get` projects
    /// and what the in-band job tools return, one shape for both.
    pub fn status_view(&self) -> Value {
        json!({
            "task_id": self.id,
            "tool": self.tool,
            "stage": self.stage,
            "status": self.status.as_str(),
            "terminal": self.status.terminal(),
            "result": self.result.as_deref().and_then(|r| serde_json::from_str::<Value>(r).ok()),
            "error": self.error,
            "input_requests": self.input_requests,
            "poll_interval_ms": self.poll_ms,
            "ttl_ms": self.ttl_ms,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "tool": self.tool,
            "stage": self.stage,
            "status": self.status.as_str(),
            "result": self.result,
            "error": self.error,
            "input_requests": self.input_requests,
            "poll_ms": self.poll_ms,
            "ttl_ms": self.ttl_ms,
        })
    }

    fn from_json(value: &Value) -> Option<Task> {
        let input_requests = value
            .get("input_requests")
            .and_then(Value::as_object)
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        Some(Task {
            id: value.get("id")?.as_str()?.to_string(),
            tool: value
                .get("tool")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            stage: value
                .get("stage")
                .and_then(Value::as_str)
                .map(str::to_string),
            status: Status::from_wire(value.get("status")?.as_str()?)?,
            result: value
                .get("result")
                .and_then(Value::as_str)
                .map(str::to_string),
            error: value
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_string),
            input_requests,
            poll_ms: value
                .get("poll_ms")
                .and_then(Value::as_u64)
                .unwrap_or(POLL_MS),
            ttl_ms: value
                .get("ttl_ms")
                .and_then(Value::as_u64)
                .unwrap_or(TTL_MS),
        })
    }
}

/// Source of fallback nonce material for task ids when the OS
/// randomness source is unavailable (see [`mint_task_id`]).
static FALLBACK_NONCE: AtomicU64 = AtomicU64::new(0);

/// Mint an unguessable task id: `task-` plus 128 bits of
/// randomness as hex. SEP-2663 (Final) requires task ids to
/// be unguessable — there is no `tasks/list` precisely because
/// ids cannot be enumerated — so an id must never be a
/// sequence a client could predict or walk. This store
/// originally minted `task-{counter}` ids from the persisted
/// counter; those ids were enumerable, and this helper is the
/// cure (2026-12-12, MCP Tasks wiring lane). The counter
/// (`Store::next`) is retained in the persisted format as a
/// creation count only; ids are never derived from it.
fn mint_task_id() -> String {
    let mut bytes = [0u8; 16];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| {
            use std::io::Read;
            f.read_exact(&mut bytes)
        })
        .is_ok();
    if !filled {
        // Fallback: SplitMix64 over time, pid, and a nonce —
        // never sequential, never the counter itself.
        let mut state = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ (u64::from(std::process::id()) << 32)
            ^ FALLBACK_NONCE
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for byte in &mut bytes {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *byte = (z ^ (z >> 31)) as u8;
        }
    }
    let mut id = String::with_capacity(37);
    id.push_str("task-");
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    id
}

#[derive(Default)]
pub struct Store {
    tasks: Vec<Task>,
    /// Creation count, persisted for format continuity. NOT
    /// the id source (see [`mint_task_id`]).
    next: u64,
}

impl Store {
    pub fn new() -> Self {
        Store::default()
    }
    /// Extension shape, step 1: create the durable handle BEFORE
    /// the work runs (the task exists before the response is sent).
    pub fn create(&mut self, tool: &str) -> String {
        self.next += 1;
        // Unguessable id (see `mint_task_id`); re-mint on the
        // astronomically unlikely collision with a live record.
        let id = loop {
            let candidate = mint_task_id();
            if self.get(&candidate).is_none() {
                break candidate;
            }
        };
        self.tasks.push(Task {
            id: id.clone(),
            tool: tool.to_string(),
            stage: None,
            status: Status::Working,
            result: None,
            error: None,
            input_requests: BTreeMap::new(),
            poll_ms: POLL_MS,
            ttl_ms: TTL_MS,
        });
        id
    }
    pub fn get(&self, id: &str) -> Option<Task> {
        self.tasks.iter().find(|t| t.id == id).cloned()
    }
    pub fn all(&self) -> Vec<Task> {
        self.tasks.clone()
    }
    fn find_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }
    /// Record the work's current stage (the cue's
    /// `census-pending` -> `censused` advance rides here).
    /// Terminal tasks refuse: a finished handle's record is final.
    pub fn set_stage(&mut self, id: &str, stage: &str) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status.terminal() {
            return Err(format!("task {id} is terminal ({})", t.status.as_str()));
        }
        t.stage = Some(stage.to_string());
        Ok(())
    }
    pub fn complete(&mut self, id: &str, result: String) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status.terminal() {
            return Err(format!("task {id} is terminal ({})", t.status.as_str()));
        }
        t.status = Status::Completed;
        t.result = Some(result);
        Ok(())
    }
    pub fn fail(&mut self, id: &str, error: String) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status.terminal() {
            return Err(format!("task {id} is terminal ({})", t.status.as_str()));
        }
        t.status = Status::Failed;
        t.error = Some(error);
        Ok(())
    }
    /// Operator hold: the task waits in `input_required` until
    /// `update` supplies the input.
    pub fn request_input(&mut self, id: &str, key: &str, prompt: &str) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status != Status::Working {
            return Err(format!("task {id} is not working"));
        }
        t.status = Status::InputRequired;
        t.input_requests.insert(key.to_string(), prompt.to_string());
        Ok(())
    }
    pub fn update(&mut self, id: &str) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status != Status::InputRequired {
            return Err(format!("task {id} is not input_required"));
        }
        t.status = Status::Working;
        t.input_requests.clear();
        Ok(())
    }
    /// Cooperative cancel: terminal tasks refuse.
    pub fn cancel(&mut self, id: &str) -> Result<(), String> {
        let t = self
            .find_mut(id)
            .ok_or_else(|| format!("unknown task {id}"))?;
        if t.status.terminal() {
            return Err(format!("task {id} is terminal ({})", t.status.as_str()));
        }
        t.status = Status::Cancelled;
        Ok(())
    }

    /// The persisted form (one JSON document in the server home).
    pub fn to_json(&self) -> Value {
        let mut root = Map::new();
        root.insert("next".to_string(), json!(self.next));
        root.insert(
            "tasks".to_string(),
            Value::Array(self.tasks.iter().map(Task::to_json).collect()),
        );
        Value::Object(root)
    }

    /// Load the persisted form. A malformed task entry is
    /// skipped, never guessed at; the creation counter never
    /// rewinds below the highest surviving legacy handle number
    /// (pre-cure `task-{n}` ids; random ids do not parse and do
    /// not need to — the counter no longer mints ids).
    pub fn from_json(value: &Value) -> Store {
        let mut store = Store::default();
        if let Some(items) = value.get("tasks").and_then(Value::as_array) {
            for item in items {
                if let Some(task) = Task::from_json(item) {
                    store.tasks.push(task);
                }
            }
        }
        let stored_next = value.get("next").and_then(Value::as_u64).unwrap_or(0);
        let highest = store
            .tasks
            .iter()
            .filter_map(|t| t.id.strip_prefix("task-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        store.next = stored_next.max(highest);
        store
    }
}

/// Plain tool-call shape: a workload, run synchronously. An
/// adopting tool replaces this with its real work.
pub fn plain_work(input: &str) -> String {
    format!("done:{input}")
}

/// Graceful degradation: when the client did not negotiate the
/// extension, the server answers synchronously with the plain
/// result — same bytes, no task handle.
pub fn call_tool(store: &mut Store, input: &str, negotiated: bool) -> String {
    if !negotiated {
        return plain_work(input);
    }
    let id = store.create("long_work");
    // The worker step is modelled synchronously here; a real
    // adopting server runs it on its job fabric and completes later.
    let r = plain_work(input);
    let _ = store.complete(&id, r);
    format!("task:{id}")
}

pub fn describe() -> String {
    serde_json::json!({
        "name": "ardor",
        "extension": EXT_ID,
        "revision": "beta",
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    // validation half
    #[test]
    fn lifecycle() {
        let mut s = Store::new();
        let id = s.create("long_work");
        assert_eq!(s.get(&id).unwrap().status, Status::Working);
        s.complete(&id, plain_work("x")).unwrap();
        let t = s.get(&id).unwrap();
        assert_eq!(t.status, Status::Completed);
        assert_eq!(t.result.as_deref(), Some("done:x"));
    }
    #[test]
    fn input_required_round_trip() {
        let mut s = Store::new();
        let id = s.create("long_work");
        s.request_input(&id, "approve", "may this run?").unwrap();
        assert_eq!(s.get(&id).unwrap().status, Status::InputRequired);
        s.update(&id).unwrap();
        assert_eq!(s.get(&id).unwrap().status, Status::Working);
    }
    #[test]
    fn unnegotiated_degrades_to_sync() {
        let mut s = Store::new();
        assert_eq!(call_tool(&mut s, "abc", false), "done:abc");
    }
    #[test]
    fn persistence_round_trip_keeps_stage_and_mints_fresh_ids() {
        let mut s = Store::new();
        let id = s.create("loc_intake_cue");
        s.set_stage(&id, "census-pending").unwrap();
        let loaded = Store::from_json(&s.to_json());
        let t = loaded.get(&id).unwrap();
        assert_eq!(t.stage.as_deref(), Some("census-pending"));
        assert_eq!(t.tool, "loc_intake_cue");
        let mut loaded = loaded;
        let fresh = loaded.create("x");
        assert_ne!(fresh, id, "a reloaded store must not reissue an id");
        assert_eq!(loaded.get(&fresh).unwrap().tool, "x");
    }
    #[test]
    fn minted_ids_are_unguessable_and_well_shaped() {
        // SEP-2663: ids are unguessable — `task-` plus 128 bits
        // of randomness as hex, never a sequence.
        let mut s = Store::new();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..256 {
            let id = s.create("long_work");
            assert_eq!(id.len(), 37, "task- + 32 hex chars: {id}");
            assert!(id.starts_with("task-"), "{id}");
            assert!(
                id[5..].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                "lowercase hex body: {id}"
            );
            assert!(seen.insert(id), "ids must not repeat");
        }
        // Adversarial: the old counter shape (task-1, task-2, …)
        // must be unreachable.
        assert!(!seen.contains("task-1"));
        assert!(!seen.contains("task-2"));
    }
    // adversarial half
    #[test]
    fn terminal_refuses_further_transitions() {
        let mut s = Store::new();
        let id = s.create("long_work");
        s.cancel(&id).unwrap();
        assert!(s.complete(&id, "late".into()).is_err());
        assert!(s.cancel(&id).is_err());
        assert!(s.set_stage(&id, "late").is_err());
    }
    #[test]
    fn unknown_task_refused() {
        let mut s = Store::new();
        assert!(s.get("task-99").is_none());
        assert!(s.update("task-99").is_err());
    }
}
