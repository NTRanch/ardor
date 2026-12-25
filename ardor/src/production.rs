//! Group 24: the character-production coordination graph —
//! a production graph of specialist branches (head, body,
//! hair, garments) over server-held production documents
//! (`productions/<id>.json` in the store), beside the group-23
//! shot branch.
//!
//! The coordination law is state, not advice: branches accept
//! proposals in parallel, but ONE WRITER AT A TIME holds the
//! production — while a writer's proposals await review, a
//! write from any other writer is refused by name
//! (`writer_conflict`). A branch is approved only through the
//! review act, and both submission and review require matched
//! comparison evidence attached (`comparison_evidence_required`
//! when it is missing). A saved run resumes exactly: the resume
//! view is the persisted graph, byte for byte in structure.

use serde_json::{Value, json};

/// The four specialist branches, in production order. There
/// is no fifth branch.
pub const BRANCHES: [&str; 4] = ["head", "body", "hair", "garments"];

/// Bounds (Tiger Style): evidence and proposals are finite,
/// named, and checked at the door.
pub const MAX_COMPARISON_REFS: usize = 16;

/// A typed production refusal: a stable code plus a human
/// message, in the store layer's shape.
#[derive(Debug)]
pub struct ProdError {
    pub code: &'static str,
    pub message: String,
}

type R<T> = Result<T, ProdError>;

fn err(code: &'static str, message: impl Into<String>) -> ProdError {
    ProdError {
        code,
        message: message.into(),
    }
}

fn branch_index(branch: &str) -> R<usize> {
    match BRANCHES.iter().position(|b| *b == branch) {
        Some(i) => Ok(i),
        None => Err(err(
            "branch_unknown",
            format!(
                "branch '{branch}' is not a character-production branch (head, body, hair, garments)"
            ),
        )),
    }
}

fn validate_comparison_refs(refs: &Value) -> R<Vec<Value>> {
    let Some(list) = refs.as_array() else {
        return Err(err(
            "comparison_evidence_required",
            "matched comparison evidence is required: comparison_refs must be an array of at least one non-empty reference",
        ));
    };
    if list.is_empty() || list.len() > MAX_COMPARISON_REFS {
        return Err(err(
            "comparison_evidence_required",
            format!(
                "matched comparison evidence is required: comparison_refs carries 1..={MAX_COMPARISON_REFS} references; got {}",
                list.len()
            ),
        ));
    }
    for r in list {
        match r.as_str() {
            Some(s) if !s.trim().is_empty() => {}
            _ => {
                return Err(err(
                    "comparison_evidence_required",
                    "each comparison_ref must be a non-empty string naming the matched comparison that was shown",
                ));
            }
        }
    }
    Ok(list.clone())
}

/// Build a fresh character-production document: the four
/// branches, no writer holding it, nothing proposed.
pub fn new_production(id: &str, title: &str, character: &str) -> R<Value> {
    if character.trim().is_empty() {
        return Err(err(
            "character_required",
            "a character production names its character",
        ));
    }
    let branches: Vec<Value> = BRANCHES
        .iter()
        .map(|name| {
            json!({
                "id": name,
                "state": "NotStarted",
                "proposal": Value::Null,
                "comparison_refs": [],
                "submitted_by": Value::Null,
                "reviews": [],
            })
        })
        .collect();
    Ok(json!({
        "id": id,
        "title": title,
        "character": character,
        "status": "InProduction",
        "writer": Value::Null,
        "branches": branches,
        "reviews": [],
    }))
}

/// Submit one branch's proposal for review. Parallel proposals
/// are accepted — every branch may stand Proposed at once —
/// but only from the writer who currently holds the
/// production; a second writer is refused by name. Submission
/// never approves: the branch stands Proposed until the
/// review act decides it.
pub fn submit(
    doc: &mut Value,
    branch: &str,
    writer: &str,
    proposal: &Value,
    comparison_refs: &Value,
) -> R<Value> {
    let idx = branch_index(branch)?;
    if doc["status"].as_str() == Some("Approved") {
        return Err(err(
            "production_already_approved",
            "this production is already Approved; its graph is closed",
        ));
    }
    if writer.trim().is_empty() {
        return Err(err("writer_required", "a submission names its writer"));
    }
    let Some(obj) = proposal.as_object() else {
        return Err(err(
            "proposal_invalid",
            format!("branch {branch}: proposal must be an object carrying the part's proposal"),
        ));
    };
    match obj.get("summary").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => {}
        _ => {
            return Err(err(
                "proposal_invalid",
                format!("branch {branch}: proposal requires a non-empty summary"),
            ));
        }
    }
    let refs = validate_comparison_refs(comparison_refs)?;
    if let Some(holder) = doc["writer"].as_str()
        && holder != writer
    {
        return Err(err(
            "writer_conflict",
            format!(
                "production {} is held by writer '{holder}': one writer at a time, and writer '{writer}' cannot write until the held branches are reviewed",
                doc["id"].as_str().unwrap_or("")
            ),
        ));
    }
    if doc["branches"][idx]["state"].as_str() == Some("Approved") {
        return Err(err(
            "branch_already_approved",
            format!("branch {branch} is already approved; it cannot be resubmitted"),
        ));
    }
    doc["writer"] = json!(writer);
    doc["branches"][idx]["state"] = json!("Proposed");
    doc["branches"][idx]["proposal"] = proposal.clone();
    doc["branches"][idx]["comparison_refs"] = json!(refs);
    doc["branches"][idx]["submitted_by"] = json!(writer);
    Ok(json!({
        "branch": branch,
        "state": "Proposed",
        "writer": writer,
    }))
}

/// Decide one proposed branch. This is the only approval
/// path: decision `Approve` or `Reject`, with matched
/// comparison evidence attached — a review without evidence
/// is refused by name, exactly as a submission without
/// evidence is. Rejecting returns the branch to NotStarted.
/// When no branch stands Proposed, the writer's hold is
/// released; when every branch is Approved, the production
/// is Approved with it.
pub fn review(
    doc: &mut Value,
    branch: &str,
    decision: &str,
    comparison_refs: &Value,
    decided_by: Option<&str>,
) -> R<Value> {
    let idx = branch_index(branch)?;
    if !["Approve", "Reject"].contains(&decision) {
        return Err(err(
            "review_decision_invalid",
            format!("decision must be Approve or Reject; got '{decision}'"),
        ));
    }
    let refs = validate_comparison_refs(comparison_refs)?;
    if doc["branches"][idx]["state"].as_str() != Some("Proposed") {
        return Err(err(
            "branch_not_proposed",
            format!(
                "branch {branch} is {}; only a Proposed branch can be reviewed",
                doc["branches"][idx]["state"].as_str().unwrap_or("NotStarted")
            ),
        ));
    }
    let record = json!({
        "branch": branch,
        "decision": decision,
        "decided_by": decided_by.unwrap_or("review"),
        "comparison_refs": refs,
    });
    doc["branches"][idx]["reviews"]
        .as_array_mut()
        .expect("branch reviews is an array")
        .push(record.clone());
    doc["reviews"]
        .as_array_mut()
        .expect("reviews is an array")
        .push(record);
    let state = if decision == "Approve" {
        doc["branches"][idx]["state"] = json!("Approved");
        "Approved"
    } else {
        doc["branches"][idx]["state"] = json!("NotStarted");
        doc["branches"][idx]["proposal"] = Value::Null;
        doc["branches"][idx]["comparison_refs"] = json!([]);
        doc["branches"][idx]["submitted_by"] = Value::Null;
        "NotStarted"
    };
    let any_proposed = doc["branches"]
        .as_array()
        .expect("branches is an array")
        .iter()
        .any(|b| b["state"].as_str() == Some("Proposed"));
    if !any_proposed {
        doc["writer"] = Value::Null;
    }
    let mut blocking: Vec<String> = Vec::new();
    for b in doc["branches"].as_array().expect("branches is an array") {
        if b["state"].as_str() != Some("Approved") {
            blocking.push(format!(
                "{}: {}",
                b["id"].as_str().unwrap_or(""),
                b["state"].as_str().unwrap_or("NotStarted")
            ));
        }
    }
    if blocking.is_empty() {
        doc["status"] = json!("Approved");
    }
    Ok(json!({
        "branch": branch,
        "decision": decision,
        "state": state,
        "status": doc["status"],
        "blocking": blocking,
    }))
}

/// A read view of a production: header, writer hold, branch
/// states, and review count (the create/submit/review answers
/// embed it).
pub fn view(doc: &Value) -> Value {
    json!({
        "production": doc["id"],
        "title": doc["title"],
        "character": doc["character"],
        "status": doc["status"],
        "writer": doc["writer"],
        "branches": doc["branches"],
        "reviews": doc["reviews"].as_array().map_or(0, |r| r.len()),
    })
}

/// The resume view: the saved graph state exactly as
/// persisted — the full document, unmodified.
pub fn resume(doc: &Value) -> Value {
    json!({
        "production": doc["id"],
        "status": doc["status"],
        "writer": doc["writer"],
        "graph": doc.clone(),
    })
}
