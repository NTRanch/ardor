//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the project state board. The server
//! advertises the Apps extension in its capabilities, declares
//! the board as an ordinary `ui://` resource carrying the Apps
//! MIME type, and links it from `list_projects` via the tool's
//! `_meta.ui.resourceUri`. The HTML is a single self-contained
//! file (no external origins — the resource's `_meta.ui.csp`
//! allows none) rendered at read time from a fresh snapshot of
//! the store: for every project, `get_project`,
//! `get_canon_census`, `list_defects`, and `list_handoffs`,
//! plus a `publish_preflight` summary over the channel
//! registry.
//!
//! The preflight bound: preflight is evaluated for every
//! channel in the registry (a pure in-memory check over project
//! state and the account document — no network, no credential
//! values), and the board carries only each channel's verdict
//! and the names of its failing checks. A resource read never
//! writes state and never spawns sessions.
//!
//! Extraction shaping: ardor is the maker that consumes
//! extracted material into projects, so each project entry
//! also carries an `extraction_intake` summary derived from
//! the census and defect payloads above — what has been taken
//! in (census counts), whether the census verifies it, which
//! finding codes fail it, and the defect queue standing
//! against it. It is a summary of data the board already
//! dispatches: no extra tool calls, no writes.
//!
//! Graceful degradation is structural, not a fallback path:
//! every backing tool keeps returning its complete result as
//! ordinary text whether or not the client declared the
//! extension. The App is an enhancement for hosts that render
//! it, never the only path to the data.
//!
//! Bloch discipline: this surface lives in the NTRanch ardor
//! tree and renders ardor's own project state only, inside this
//! server. Nothing here is shared with or rendered into any
//! other server's surface.

use rmcp::model::{MetaObject, Resource};
use serde_json::{Map, Value, json};

use crate::channels;
use crate::store::Store;
use crate::tools;

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const BOARD_URI: &str = "ui://ardor/project-state-board";

/// The Apps profile MIME type the board is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert(
        "mimeTypes".to_string(),
        json!(["text/html;profile=mcp-app"]),
    );
    settings
}

/// The resource-level `_meta` for the board: the Apps `ui`
/// object. The page is fully self-contained, so the CSP allows
/// no external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": BOARD_URI}));
    meta
}

/// The board as a listable resource.
pub fn board_resource() -> Resource {
    let mut resource = Resource::new(BOARD_URI, "project-state-board");
    resource.title = Some("Project state board".to_string());
    resource.description = Some(
        "Ardor's project state rendered as an MCP App: every project with its \
         canon census, defect and handoff queues, and publish-preflight status. \
         The same state is available as ordinary text from the list_projects, \
         get_project, get_canon_census, list_defects, list_handoffs, and \
         publish_preflight tools."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// One backing-tool call for the board snapshot: a tool failure
/// is board data (rendered as an error entry), never a reason
/// to fail the whole render.
fn snapshot_call(store: &mut Store, name: &str, arguments: Value) -> Value {
    match tools::dispatch(store, name, &arguments) {
        Ok(payload) => payload,
        Err(failure) => json!({
            "error": {"code": failure.code, "message": failure.message}
        }),
    }
}

/// The board snapshot: every project's state, assembled at read
/// time from the backing tools' own dispatch, so the board can
/// never disagree with what the tools themselves answer.
pub fn board_snapshot(store: &mut Store) -> Value {
    let listing = snapshot_call(store, "list_projects", json!({}));
    let mut projects = Vec::new();
    if let Some(entries) = listing.get("projects").and_then(Value::as_array) {
        for entry in entries {
            let Some(slug) = entry.get("slug").and_then(Value::as_str) else {
                continue;
            };
            let args = json!({"project": slug});
            let mut preflight = Vec::new();
            for channel in channels::CHANNELS {
                let verdict = snapshot_call(
                    store,
                    "publish_preflight",
                    json!({"project": slug, "channel": channel.id}),
                );
                let failed: Vec<Value> = verdict
                    .get("checks")
                    .and_then(Value::as_array)
                    .map(|checks| {
                        checks
                            .iter()
                            .filter(|c| c.get("ok").and_then(Value::as_bool) != Some(true))
                            .filter_map(|c| c.get("check").cloned())
                            .collect()
                    })
                    .unwrap_or_default();
                preflight.push(json!({
                    "channel": channel.id,
                    "ok": verdict.get("ok").cloned().unwrap_or(Value::Null),
                    "failed_checks": failed,
                }));
            }
            let canon_census = snapshot_call(store, "get_canon_census", args.clone());
            let defects = snapshot_call(store, "list_defects", args.clone());
            let intake = extraction_intake(&canon_census, &defects);
            projects.push(json!({
                "slug": slug,
                "project": snapshot_call(store, "get_project", args.clone()),
                "canon_census": canon_census,
                "defects": defects,
                "extraction_intake": intake,
                "handoffs": snapshot_call(store, "list_handoffs", args),
                "preflight": preflight,
            }));
        }
    }
    json!({
        "projects": projects,
        "project_count": projects.len(),
        "generated_by": "ardor project-state-board (MCP Apps)",
    })
}

/// The extraction-intake view of one project, derived purely
/// from the `get_canon_census` and `list_defects` payloads the
/// board already dispatches: what extracted material has been
/// taken in (the census counts, with each canon table's
/// declared-vs-found rows), whether the census verifies that
/// intake, the finding codes that fail it (with per-code
/// counts), and the defect queue standing against the project.
/// A census failure degrades to the same `{"error": ...}`
/// entry shape the board uses everywhere else.
pub fn extraction_intake(canon_census: &Value, defects: &Value) -> Value {
    if let Some(error) = canon_census.get("error") {
        return json!({"error": error});
    }
    let census = canon_census.get("census");
    let counts = census.and_then(|c| c.get("counts"));
    let mut finding_counts = Map::new();
    if let Some(findings) = census
        .and_then(|c| c.get("findings"))
        .and_then(Value::as_object)
    {
        for (code, entries) in findings {
            let n = entries.as_array().map_or(0, Vec::len);
            finding_counts.insert(code.clone(), json!(n));
        }
    }
    let defect_list: Vec<&Value> = defects
        .get("defects")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let mut by_severity = Map::new();
    let mut open = 0u64;
    for defect in &defect_list {
        let severity = defect
            .get("severity")
            .and_then(Value::as_str)
            .unwrap_or("unspecified");
        let entry = by_severity
            .entry(severity.to_string())
            .or_insert_with(|| json!(0));
        *entry = json!(entry.as_u64().unwrap_or(0) + 1);
        let status = defect.get("status").and_then(Value::as_str);
        if status.is_none() || status == Some("open") {
            open += 1;
        }
    }
    json!({
        "census_verdict": census.and_then(|c| c.get("verdict")).cloned().unwrap_or(Value::Null),
        "census_verified": canon_census
            .get("status")
            .and_then(|s| s.get("verified"))
            .cloned()
            .unwrap_or(Value::Null),
        "gate": canon_census.get("gate").cloned().unwrap_or(Value::Null),
        "taken_in": counts.cloned().unwrap_or(Value::Null),
        "finding_codes": census
            .and_then(|c| c.get("refusal_codes"))
            .cloned()
            .unwrap_or_else(|| json!([])),
        "findings": Value::Object(finding_counts),
        "runs_recorded": canon_census
            .get("runs_recorded")
            .cloned()
            .unwrap_or(Value::Null),
        "latest_run_verdict": canon_census
            .get("latest_run")
            .and_then(|r| r.get("verdict"))
            .cloned()
            .unwrap_or(Value::Null),
        "defects": {
            "total": defect_list.len(),
            "open": open,
            "by_severity": Value::Object(by_severity),
        },
    })
}

/// Render the board HTML from a live snapshot of the store.
pub fn render_board(store: &mut Store) -> String {
    embed_payload(&board_snapshot(store))
}

/// Embed a JSON payload in the page. The payload rides in a
/// `application/json` script block; `<` is escaped so a project
/// name or defect title can never close the block early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__BOARD_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Ardor — project state board</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .project { border: 1px solid #ccc; border-radius: 8px; padding: .7rem .9rem; margin-bottom: .9rem; }
  .project h2 { font-size: 1.05rem; margin: 0 0 .3rem; }
  .meta { color: #555; font-size: .82rem; margin-bottom: .5rem; }
  .chips { display: flex; flex-wrap: wrap; gap: .4rem; margin-bottom: .6rem; }
  .chip { border: 1px solid #bbb; border-radius: 999px; padding: .15rem .6rem; font-size: .8rem; }
  .ok { color: #146c2e; }
  .bad { color: #b3261e; }
  h3 { font-size: .92rem; margin: .7rem 0 .3rem; }
  table { border-collapse: collapse; width: 100%; font-size: .85rem; }
  th, td { border-bottom: 1px solid #ddd; text-align: left; padding: .3rem .45rem; vertical-align: top; }
  .empty { color: #146c2e; font-size: .85rem; }
  .err { color: #b3261e; font-size: .85rem; }
  pre { font-size: .75rem; white-space: pre-wrap; word-break: break-word; }
</style>
</head>
<body>
<h1>Project state board</h1>
<div class="sub" id="sub">Loading project state…</div>
<div id="projects"></div>
<script type="application/json" id="board-data">__BOARD_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function errBox(v) {
  if (v && v.error) return '<div class="err">' + esc(v.error.code || "error") + ": " + esc(v.error.message || "") + "</div>";
  return "";
}
function render(payload) {
  var projects = payload.projects || [];
  document.getElementById("sub").textContent =
    projects.length + (projects.length === 1 ? " project" : " projects") + " · rendered at read time from the backing tools";
  var box = document.getElementById("projects");
  box.innerHTML = "";
  if (!projects.length) {
    box.innerHTML = '<div class="empty">No projects in this server home yet.</div>';
    return;
  }
  projects.forEach(function (entry) {
    var p = entry.project || {};
    var meta = p.meta || {};
    var counts = p.counts || {};
    var div = document.createElement("div");
    div.className = "project";
    var html = "<h2>" + esc(meta.name || entry.slug) + "</h2>";
    html += '<div class="meta">' + esc(entry.slug) +
      (meta.engine ? " · engine " + esc(meta.engine) : "") +
      (meta.rating ? " · rating " + esc(meta.rating) : "") +
      ' · safety audit <span class="' + (p.safety_audit_ok ? "ok" : "bad") + '">' +
      (p.safety_audit_ok ? "ok" : "FAILING") + "</span></div>";
    html += '<div class="chips">';
    Object.keys(counts).sort().forEach(function (k) {
      html += '<span class="chip">' + esc(k) + ": " + esc(counts[k]) + "</span>";
    });
    html += "</div>";
    html += errBox(entry.project);
    var intake = entry.extraction_intake || {};
    html += "<h3>Extracted-material intake</h3>" + errBox(intake);
    if (!intake.error) {
      var taken = intake.taken_in || {};
      var tables = taken.tables || [];
      var declared = 0, found = 0;
      tables.forEach(function (t) { declared += t.declared || 0; found += t.found || 0; });
      html += '<div class="meta">canon census <span class="' +
        (intake.census_verified ? "ok" : "bad") + '">' +
        esc(intake.census_verdict || "not run") + "</span> · census runs recorded: " +
        esc(intake.runs_recorded == null ? 0 : intake.runs_recorded) + "</div>";
      html += '<div class="chips">' +
        '<span class="chip">characters taken in: ' + esc(taken.characters == null ? 0 : taken.characters) + "</span>" +
        '<span class="chip">canon rules: ' + esc(taken.canon_rules == null ? 0 : taken.canon_rules) + "</span>" +
        '<span class="chip">canon tables: ' + tables.length + " (" + found + "/" + declared + " rows found/declared)</span>" +
        '<span class="chip">cast pairs: ' + esc(taken.cast_pairs == null ? 0 : taken.cast_pairs) + "</span>" +
        '<span class="chip">orphans: ' + esc(taken.orphans == null ? 0 : taken.orphans) + "</span>" +
        '<span class="chip">sanitization hits: ' + esc(taken.sanitization_hits == null ? 0 : taken.sanitization_hits) + "</span>" +
        "</div>";
      var codes = intake.finding_codes || [];
      if (!codes.length) {
        html += '<div class="empty">No census findings — the intake verifies clean.</div>';
      } else {
        html += '<div class="meta">failing census findings: ';
        html += codes.map(function (c) {
          var n = (intake.findings || {})[c];
          return '<span class="bad">' + esc(c) + (n == null ? "" : " (" + esc(n) + ")") + "</span>";
        }).join(", ") + "</div>";
      }
      var dsum = intake.defects || {};
      var sev = dsum.by_severity || {};
      var sevText = Object.keys(sev).sort().map(function (k) {
        return esc(k) + ": " + esc(sev[k]);
      }).join(", ");
      html += '<div class="meta">defects against this intake: ' +
        esc(dsum.total == null ? 0 : dsum.total) + " total, " +
        esc(dsum.open == null ? 0 : dsum.open) + " open" +
        (sevText ? " (" + sevText + ")" : "") + "</div>";
    }
    html += "<h3>Canon census</h3>" + errBox(entry.canon_census) +
      "<pre>" + esc(JSON.stringify(entry.canon_census || {}, null, 1)) + "</pre>";
    var defects = (entry.defects && entry.defects.defects) || [];
    html += "<h3>Defects (" + defects.length + ")</h3>" + errBox(entry.defects);
    if (!defects.length) {
      html += '<div class="empty">No defects on file.</div>';
    } else {
      html += "<table><thead><tr><th>ID</th><th>Title</th><th>Severity</th><th>Status</th></tr></thead><tbody>";
      defects.forEach(function (d) {
        html += "<tr><td>" + esc(d.id) + "</td><td>" + esc(d.title) +
          "</td><td>" + esc(d.severity) + "</td><td>" + esc(d.status || "open") + "</td></tr>";
      });
      html += "</tbody></table>";
    }
    var handoffs = (entry.handoffs && entry.handoffs.handoffs) || [];
    html += "<h3>Handoffs (" + handoffs.length + ")</h3>" + errBox(entry.handoffs);
    if (!handoffs.length) {
      html += '<div class="empty">No handoffs prepared.</div>';
    } else {
      html += "<pre>" + esc(JSON.stringify(handoffs, null, 1)) + "</pre>";
    }
    var pre = entry.preflight || [];
    var ready = pre.filter(function (c) { return c.ok === true; }).length;
    html += "<h3>Publish preflight — " + ready + "/" + pre.length + " channels ready</h3>";
    pre.filter(function (c) { return c.ok !== true; }).forEach(function (c) {
      html += '<div class="meta">' + esc(c.channel) + ': <span class="bad">not ready</span> (' +
        esc((c.failed_checks || []).join(", ")) + ")</div>";
    });
    div.innerHTML = html;
    box.appendChild(div);
  });
}
var initial = JSON.parse(document.getElementById("board-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app then completes
// the lifecycle with ui/notifications/initialized and may ask the
// host to call list_projects for a fresher project index. If no
// host answers, the embedded snapshot above stands — degradation
// is the default state of the page.
(function () {
  if (window.parent === window) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      var content = (msg.params && msg.params.content) || [];
      for (var i = 0; i < content.length; i++) {
        if (content[i].type === "text") {
          try {
            var fresh = JSON.parse(content[i].text);
            if (fresh && fresh.projects) {
              document.getElementById("sub").textContent =
                fresh.projects.length + " projects · index refreshed by the host";
            }
          } catch (e) { /* keep the embedded snapshot */ }
        }
      }
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  function notify(method, params) {
    window.parent.postMessage({jsonrpc: "2.0", method: method, params: params}, "*");
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "ardor-project-state-board", version: "1"},
    appCapabilities: {}
  }).then(function () {
    notify("ui/notifications/initialized", {});
    return send("tools/call", {name: "list_projects", arguments: {}});
  }).then(function (result) {
    var content = (result && result.content) || [];
    for (var i = 0; i < content.length; i++) {
      if (content[i].type === "text") {
        try {
          var fresh = JSON.parse(content[i].text);
          if (fresh && fresh.projects) {
            document.getElementById("sub").textContent =
              fresh.projects.length + " projects · index refreshed by the host";
          }
        } catch (e) { /* keep the embedded snapshot */ }
      }
    }
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"x": "</script><script>alert(1)</script>"});
        let page = embed_payload(&payload);
        // The only literal closing script tags are the template's own two.
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn board_resource_carries_the_apps_shape() {
        let resource = board_resource();
        assert_eq!(resource.uri, BOARD_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource _meta");
        let ui = meta.get("ui").expect("ui object");
        assert_eq!(ui["csp"]["connectDomains"], json!([]));
        assert_eq!(ui["csp"]["resourceDomains"], json!([]));
        assert_eq!(ui["csp"]["frameDomains"], json!([]));
        assert_eq!(ui["csp"]["baseUriDomains"], json!([]));
        assert_eq!(ui["permissions"], json!({}));
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }

    #[test]
    fn board_renders_a_fixture_project() {
        let root = std::env::temp_dir().join(format!("ardor-apps-board-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut store = Store::open(&root).expect("open fixture store");
        tools::dispatch(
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
        tools::dispatch(
            &mut store,
            "record_defect",
            &json!({
                "project": "fixture-game",
                "defect": {"id": "d-1", "title": "Board </script> probe", "severity": "low"}
            }),
        )
        .map_err(|f| f.message)
        .expect("record fixture defect");
        let html = render_board(&mut store);
        assert!(html.contains("Project state board"), "page title present");
        assert!(
            html.contains("\"slug\":\"fixture-game\""),
            "fixture project in payload"
        );
        assert!(
            html.contains("\"extraction_intake\""),
            "board payload carries the extraction-intake summary"
        );
        assert!(
            html.contains("\"census_verdict\""),
            "intake summary names the census verdict"
        );
        assert_eq!(
            html.matches("</script>").count(),
            2,
            "markup in a defect title cannot close the embedded block"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extraction_intake_summarises_census_and_defects() {
        // Shapes modelled on canon::get_state / list_defects.
        let census = json!({
            "project": "fixture-game",
            "gate": "canon-census/1",
            "census": {
                "counts": {
                    "characters": 2,
                    "canon_rules": 3,
                    "tables": [{"table": "t", "declared": 2, "found": 1}],
                    "cast_pairs": 1,
                    "denylist_terms": 4,
                    "orphans": 1,
                    "sanitization_hits": 0
                },
                "findings": {"count_mismatch": [{"table": "t", "declared": 2, "found": 1}]},
                "refusal_codes": ["count_mismatch"],
                "verdict": "REFUSED"
            },
            "status": {"verified": false, "code": "canon_census_refused", "message": null},
            "runs_recorded": 1,
            "latest_run": {"verdict": "REFUSED"}
        });
        let defects = json!({
            "project": "fixture-game",
            "defects": [
                {"id": "d-1", "severity": "high", "status": "open"},
                {"id": "d-2", "severity": "low"}
            ],
            "count": 2
        });
        let intake = extraction_intake(&census, &defects);
        assert_eq!(intake["census_verdict"], json!("REFUSED"));
        assert_eq!(intake["census_verified"], json!(false));
        assert_eq!(intake["taken_in"]["characters"], json!(2));
        assert_eq!(intake["taken_in"]["tables"][0]["found"], json!(1));
        assert_eq!(intake["finding_codes"], json!(["count_mismatch"]));
        assert_eq!(intake["findings"]["count_mismatch"], json!(1));
        assert_eq!(intake["runs_recorded"], json!(1));
        assert_eq!(intake["latest_run_verdict"], json!("REFUSED"));
        assert_eq!(intake["defects"]["total"], json!(2));
        assert_eq!(intake["defects"]["open"], json!(2));
        assert_eq!(intake["defects"]["by_severity"]["high"], json!(1));
        assert_eq!(intake["defects"]["by_severity"]["low"], json!(1));
    }

    #[test]
    fn extraction_intake_carries_a_census_error() {
        let census = json!({"error": {"code": "not_found", "message": "no such project"}});
        let intake = extraction_intake(&census, &json!({"defects": []}));
        assert_eq!(intake["error"]["code"], json!("not_found"));
    }
}
