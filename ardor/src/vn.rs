//! VN / investigation authoring tools (group 17, AGW
//! phase-3 adaptation lane P3-2).
//!
//! origin_lane: agw-review-20261201 — content_label: nsfw
//! (these tools serve NSFW VN titles), except
//! `vn_relationship_define`, a plainly-SFW mechanism
//! (content_label: sfw).
//!
//! Six generalized, game-agnostic mechanism families,
//! adapted at mechanism level only — no assets, text, or
//! code from any source game:
//!
//! 1. Chapter-end decision summary (The Neverwhere Tales):
//!    a per-chapter recap of the choices the player made,
//!    as a player-facing continuity device.
//! 2. Episode-entry start (Unbreakable Love): start from
//!    any published episode, with route-state defaults
//!    merged from every earlier episode in order.
//! 3. Branching flowchart + dual solve modes (Murders &
//!    Mistresses): missed-branch census with chapter
//!    replay over the authored graph, and Story/Detective
//!    modes over the same case data.
//! 4. Evidence-presentation interrogation + assembled
//!    deduction (Supersexual, merged with The Endless
//!    Abyss): clue objects carry scene unlocks and
//!    character reactions; interrogation is threshold-
//!    gated; the finale is a player-constructed proof over
//!    tripartite (person/event/place) clue links, each
//!    link rendering as a reconstruction vignette.
//! 5. Relationship-definition parameter (My Bimbo Dream:
//!    Kingpin): the player declares the relationship label
//!    up front; address terms and scene framing generate
//!    from that parameter.
//! 6. Key-phrase inventory (Hotel Tales): overheard facts
//!    as consumable dialogue keys opening character-
//!    specific lines.
//!
//! Every function is pure over its JSON input, fully
//! deterministic (sorted censuses, input-order summaries),
//! and fail-closed: malformed or self-contradictory input
//! is an `Err` refusal, never a pass and never a panic.
//! Defects in otherwise well-formed authored data are
//! reported as a `fail` verdict with the defects named —
//! the planted-error shape the gates in tests/vn_tools.rs
//! prove each tool catches.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

type R<T> = Result<T, String>;

// ---------- input helpers (never panic) ----------

fn obj<'a>(v: &'a Value, what: &str) -> R<&'a Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| format!("{what} must be an object"))
}

fn arr<'a>(v: &'a Value, what: &str) -> R<&'a Vec<Value>> {
    v.as_array()
        .ok_or_else(|| format!("{what} must be an array"))
}

fn req<'a>(m: &'a Map<String, Value>, key: &str) -> R<&'a Value> {
    m.get(key)
        .filter(|v| !v.is_null())
        .ok_or_else(|| format!("missing required argument: {key}"))
}

fn req_str(m: &Map<String, Value>, key: &str) -> R<String> {
    match req(m, key)?.as_str() {
        Some(s) if !s.trim().is_empty() => Ok(s.to_string()),
        _ => Err(format!("{key} must be a non-empty string")),
    }
}

fn opt_str(m: &Map<String, Value>, key: &str) -> Option<String> {
    m.get(key).and_then(Value::as_str).map(str::to_string)
}

fn req_arr<'a>(m: &'a Map<String, Value>, key: &str) -> R<&'a Vec<Value>> {
    arr(req(m, key)?, key)
}

fn opt_arr(m: &Map<String, Value>, key: &str) -> R<Vec<Value>> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(v) => Ok(arr(v, key)?.clone()),
    }
}

fn req_u64(m: &Map<String, Value>, key: &str) -> R<u64> {
    req(m, key)?
        .as_u64()
        .ok_or_else(|| format!("{key} must be a non-negative integer"))
}

fn field_str(o: &Map<String, Value>, key: &str, what: &str) -> R<String> {
    match o.get(key).and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(s.to_string()),
        _ => Err(format!("{what} requires a non-empty '{key}' string")),
    }
}

fn verdict(failures: &[String]) -> &'static str {
    if failures.is_empty() { "pass" } else { "fail" }
}

// ---------- 1. chapter-end decision summary ----------

/// Build one chapter's decision summary: the choices made
/// in that chapter, in authored order, as recap lines.
/// Defects: duplicate choice ids, a choice recorded for a
/// different chapter, a choice with no taken branch.
pub fn chapter_summary(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let chapter = req_str(m, "chapter")?;
    let choices = req_arr(m, "choices")?;
    if choices.is_empty() {
        return Err("choices must be a non-empty array".into());
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut failures: Vec<String> = Vec::new();
    let mut lines: Vec<Value> = Vec::new();
    for (i, c) in choices.iter().enumerate() {
        let what = format!("choices[{i}]");
        let c = obj(c, &what)?;
        let id = field_str(c, "choice_id", &what)?;
        if !seen.insert(id.clone()) {
            failures.push(format!("duplicate choice_id: {id}"));
        }
        if let Some(ch) = c.get("chapter").and_then(Value::as_str)
            && ch != chapter
        {
            failures.push(format!(
                "choice {id} belongs to chapter {ch}, not {chapter}"
            ));
        }
        let prompt = opt_str(c, "prompt").unwrap_or_default();
        match c.get("taken").and_then(Value::as_str) {
            Some(t) if !t.trim().is_empty() => lines.push(json!({
                "choice_id": id,
                "prompt": prompt,
                "taken": t,
                "line": format!("{prompt} -> {t}"),
            })),
            _ => failures.push(format!("choice {id} records no taken branch")),
        }
    }
    Ok(json!({
        "chapter": chapter,
        "choice_count": choices.len(),
        "summarised_count": lines.len(),
        "summary": lines,
        "failures": failures,
        "verdict": verdict(&failures),
    }))
}

// ---------- 2. episode-entry start ----------

/// Compute the start state for entering a serial VN at
/// `target_episode`: route-state defaults merged in
/// episode order from every episode up to and including
/// the target's own defaults. Episode orders must be
/// exactly 1..=n with no gaps or duplicates — a gap means
/// a missing episode's defaults would be silently lost.
pub fn episode_entry(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let episodes = req_arr(m, "episodes")?;
    let target = req_str(m, "target_episode")?;
    if episodes.is_empty() {
        return Err("episodes must be a non-empty array".into());
    }
    let mut by_order: BTreeMap<u64, (String, Map<String, Value>)> = BTreeMap::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for (i, e) in episodes.iter().enumerate() {
        let what = format!("episodes[{i}]");
        let e = obj(e, &what)?;
        let id = field_str(e, "episode_id", &what)?;
        if !ids.insert(id.clone()) {
            return Err(format!("duplicate episode_id: {id}"));
        }
        let order = e
            .get("order")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("{what} requires a non-negative integer 'order'"))?;
        let defaults = match e.get("entry_defaults") {
            None | Some(Value::Null) => Map::new(),
            Some(v) => obj(v, &format!("{what}.entry_defaults"))?.clone(),
        };
        if by_order.insert(order, (id, defaults)).is_some() {
            return Err(format!("duplicate episode order: {order}"));
        }
    }
    let orders: Vec<u64> = by_order.keys().copied().collect();
    for (idx, order) in orders.iter().enumerate() {
        if *order != (idx as u64) + 1 {
            return Err(format!(
                "episode orders must be contiguous from 1; found {orders:?}"
            ));
        }
    }
    let target_order = by_order
        .values()
        .position(|(id, _)| *id == target)
        .map(|p| orders[p]);
    let Some(target_order) = target_order else {
        return Err(format!("unknown target_episode: {target}"));
    };
    let mut state = Map::new();
    let mut applied: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    for (order, (id, defaults)) in &by_order {
        if *order <= target_order {
            for (k, v) in defaults {
                state.insert(k.clone(), v.clone());
            }
            applied.push(json!({"episode_id": id, "order": order}));
        } else {
            skipped.push(json!({"episode_id": id, "order": order}));
        }
    }
    if let Some(route) = opt_str(m, "route") {
        state.insert("route".to_string(), json!(route));
    }
    Ok(json!({
        "target_episode": target,
        "target_order": target_order,
        "applied_episodes": applied,
        "skipped_episodes": skipped,
        "start_state": Value::Object(state),
        "verdict": "pass",
    }))
}

// ---------- 3a. branching flowchart ----------

/// Census a chapter graph against the nodes a player has
/// visited: missed branches are edges out of visited nodes
/// into unvisited ones; replay chapters are the distinct
/// chapters holding a missed branch, in graph order.
/// Defects: an edge to an undeclared node, a visited id
/// that is not a node, a chapter filter matching nothing.
pub fn branch_flowchart(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let nodes = req_arr(m, "nodes")?;
    let visited = opt_arr(m, "visited")?;
    let chapter_filter = opt_str(m, "chapter");
    if nodes.is_empty() {
        return Err("nodes must be a non-empty array".into());
    }
    let mut failures: Vec<String> = Vec::new();
    let mut node_chapter: BTreeMap<String, String> = BTreeMap::new();
    let mut edges: Vec<(String, String, String)> = Vec::new(); // from, to, label
    for (i, n) in nodes.iter().enumerate() {
        let what = format!("nodes[{i}]");
        let n = obj(n, &what)?;
        let id = field_str(n, "node_id", &what)?;
        let chapter = field_str(n, "chapter", &what)?;
        if node_chapter.insert(id.clone(), chapter).is_some() {
            failures.push(format!("duplicate node_id: {id}"));
        }
        for (j, c) in opt_arr(n, "choices")?.iter().enumerate() {
            let cwhat = format!("{what}.choices[{j}]");
            let c = obj(c, &cwhat)?;
            let to = field_str(c, "to", &cwhat)?;
            let label = opt_str(c, "label").unwrap_or_default();
            edges.push((id.clone(), to, label));
        }
    }
    let mut visited_set: BTreeSet<String> = BTreeSet::new();
    for v in &visited {
        let Some(id) = v.as_str() else {
            return Err("visited must be an array of node id strings".into());
        };
        if !node_chapter.contains_key(id) {
            failures.push(format!("visited node is not in the graph: {id}"));
        }
        visited_set.insert(id.to_string());
    }
    for (from, to, _) in &edges {
        if !node_chapter.contains_key(to) {
            failures.push(format!("edge from {from} targets undeclared node: {to}"));
        }
    }
    let mut missed: Vec<Value> = Vec::new();
    let mut replay: Vec<String> = Vec::new();
    for (from, to, label) in &edges {
        if !visited_set.contains(from) || visited_set.contains(to) {
            continue;
        }
        let Some(ch) = node_chapter.get(from) else {
            continue;
        };
        if let Some(f) = &chapter_filter
            && ch != f
        {
            continue;
        }
        missed.push(json!({
            "from": from, "to": to, "label": label, "chapter": ch,
        }));
        // The replay list covers both ends: the chapter
        // holding the branch point (replay from here) and
        // the chapter holding the missed content.
        if !replay.contains(ch) {
            replay.push(ch.clone());
        }
        if let Some(to_ch) = node_chapter.get(to)
            && !replay.contains(to_ch)
        {
            replay.push(to_ch.clone());
        }
    }
    if let Some(f) = &chapter_filter
        && !node_chapter.values().any(|c| c == f)
    {
        failures.push(format!("no node belongs to chapter {f}"));
    }
    Ok(json!({
        "node_count": node_chapter.len(),
        "edge_count": edges.len(),
        "visited_count": visited_set.len(),
        "missed_branches": missed,
        "missed_count": missed.len(),
        "replay_chapters": replay,
        "failures": failures,
        "verdict": verdict(&failures),
    }))
}

// ---------- 3b. dual solve modes ----------

/// Run one case under Story or Detective mode over the
/// same case data. Story mode walks the authored solution
/// (every required fact, in order). Detective mode scores
/// the player's own deductions: the verdict fails naming
/// every required fact the player did not deduce, and any
/// deduced fact the case does not contain.
pub fn case_mode(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let mode = req_str(m, "mode")?;
    if mode != "story" && mode != "detective" {
        return Err(format!("mode must be 'story' or 'detective', got '{mode}'"));
    }
    let case = obj(req(m, "case")?, "case")?;
    let required = req_arr(case, "required_facts")?;
    if required.is_empty() {
        return Err("case.required_facts must be a non-empty array".into());
    }
    let mut required_set: BTreeSet<String> = BTreeSet::new();
    for f in required {
        let Some(f) = f.as_str() else {
            return Err("case.required_facts must be fact id strings".into());
        };
        required_set.insert(f.to_string());
    }
    if mode == "story" {
        return Ok(json!({
            "mode": "story",
            "solution_walk": required,
            "required_count": required_set.len(),
            "failures": [],
            "verdict": "pass",
        }));
    }
    let deductions = opt_arr(m, "deductions")?;
    let mut deduced: BTreeSet<String> = BTreeSet::new();
    for d in &deductions {
        let Some(d) = d.as_str() else {
            return Err("deductions must be fact id strings".into());
        };
        deduced.insert(d.to_string());
    }
    let mut failures: Vec<String> = Vec::new();
    for f in required_set.difference(&deduced) {
        failures.push(format!("required fact not deduced: {f}"));
    }
    for f in deduced.difference(&required_set) {
        failures.push(format!("deduced fact is not in the case: {f}"));
    }
    Ok(json!({
        "mode": "detective",
        "required_count": required_set.len(),
        "deduced_count": deduced.len(),
        "missing_facts": required_set.difference(&deduced).cloned().collect::<Vec<_>>(),
        "failures": failures,
        "verdict": verdict(&failures),
    }))
}

// ---------- 4a. evidence presentation + interrogation gate ----------

/// Present one clue object to one character. The clue
/// carries its scene unlock and the character's reaction;
/// interrogation is threshold-gated — below the pressure
/// threshold nothing is extracted and the verdict is
/// `blocked`, not a pass. Unknown evidence, or a character
/// the clue holds no reaction for, is a refusal.
pub fn evidence_present(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let evidence = req_arr(m, "evidence")?;
    let present = obj(req(m, "present")?, "present")?;
    let evidence_id = field_str(present, "evidence_id", "present")?;
    let character = field_str(present, "character", "present")?;
    let pressure = req_u64(m, "pressure")?;
    let threshold = req_u64(m, "threshold")?;
    let mut found: Option<&Map<String, Value>> = None;
    let mut ids: BTreeSet<String> = BTreeSet::new();
    for (i, e) in evidence.iter().enumerate() {
        let what = format!("evidence[{i}]");
        let e = obj(e, &what)?;
        let id = field_str(e, "evidence_id", &what)?;
        if !ids.insert(id.clone()) {
            return Err(format!("duplicate evidence_id: {id}"));
        }
        if id == evidence_id {
            found = Some(e);
        }
    }
    let Some(clue) = found else {
        return Err(format!("unknown evidence_id: {evidence_id}"));
    };
    let unlock = field_str(clue, "unlocks_scene", "evidence")?;
    let reactions = obj(
        clue.get("reactions")
            .ok_or("evidence requires a 'reactions' object")?,
        "evidence.reactions",
    )?;
    let Some(reaction) = reactions.get(&character).and_then(Value::as_str) else {
        return Err(format!(
            "evidence {evidence_id} holds no reaction for character {character}"
        ));
    };
    if pressure < threshold {
        return Ok(json!({
            "verdict": "blocked",
            "reason": "pressure below interrogation threshold",
            "pressure": pressure,
            "threshold": threshold,
            "unlocked_scene": Value::Null,
            "reaction": Value::Null,
        }));
    }
    Ok(json!({
        "verdict": "pass",
        "pressure": pressure,
        "threshold": threshold,
        "evidence_id": evidence_id,
        "character": character,
        "unlocked_scene": unlock,
        "reaction": reaction,
    }))
}

// ---------- 4b. tripartite deduction assembly ----------

/// Assemble the finale proof from tripartite clue links.
/// Nodes are typed person/event/place; a link joins two
/// nodes and renders as one reconstruction vignette. The
/// proof is an ordered list of node ids the player asserts
/// as proven: every proof node must be linked at least
/// once, and the proof must cover every required kind.
/// Defects: a link naming an undeclared node, a self-link,
/// an unproven proof node, a missing required kind.
pub fn deduction_assemble(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let nodes = req_arr(m, "nodes")?;
    let links = opt_arr(m, "links")?;
    let proof = req_arr(m, "proof")?;
    let required_kinds = opt_arr(m, "required_kinds")?;
    const KINDS: [&str; 3] = ["person", "event", "place"];
    let mut kind_of: BTreeMap<String, String> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        let what = format!("nodes[{i}]");
        let n = obj(n, &what)?;
        let id = field_str(n, "node_id", &what)?;
        let kind = field_str(n, "kind", &what)?;
        if !KINDS.contains(&kind.as_str()) {
            return Err(format!(
                "node {id} kind must be one of {KINDS:?}, got '{kind}'"
            ));
        }
        if kind_of.insert(id.clone(), kind).is_some() {
            return Err(format!("duplicate node_id: {id}"));
        }
    }
    let mut failures: Vec<String> = Vec::new();
    let mut linked: BTreeSet<String> = BTreeSet::new();
    let mut vignettes: Vec<Value> = Vec::new();
    for (i, l) in links.iter().enumerate() {
        let what = format!("links[{i}]");
        let l = obj(l, &what)?;
        let from = field_str(l, "from", &what)?;
        let to = field_str(l, "to", &what)?;
        if from == to {
            failures.push(format!("self-link on node {from}"));
            continue;
        }
        let (Some(kf), Some(kt)) = (kind_of.get(&from), kind_of.get(&to)) else {
            failures.push(format!("link {from} -> {to} names an undeclared node"));
            continue;
        };
        linked.insert(from.clone());
        linked.insert(to.clone());
        vignettes.push(json!({
            "from": from, "to": to,
            "kind_pair": format!("{kf}-{kt}"),
            "vignette": format!("reconstruction: {from} ({kf}) linked to {to} ({kt})"),
        }));
    }
    let mut proof_kinds: BTreeSet<String> = BTreeSet::new();
    let mut proof_ids: Vec<String> = Vec::new();
    for p in proof {
        let Some(id) = p.as_str() else {
            return Err("proof must be an array of node id strings".into());
        };
        proof_ids.push(id.to_string());
        match kind_of.get(id) {
            None => failures.push(format!("proof node is not declared: {id}")),
            Some(k) => {
                proof_kinds.insert(k.clone());
                if !linked.contains(id) {
                    failures.push(format!("proof node is not linked to anything: {id}"));
                }
            }
        }
    }
    for k in &required_kinds {
        let Some(k) = k.as_str() else {
            return Err("required_kinds must be kind strings".into());
        };
        if !KINDS.contains(&k) {
            return Err(format!("required kind must be one of {KINDS:?}, got '{k}'"));
        }
        if !proof_kinds.contains(k) {
            failures.push(format!("proof covers no {k} node"));
        }
    }
    Ok(json!({
        "node_count": kind_of.len(),
        "link_count": links.len(),
        "vignettes": vignettes,
        "proof": proof_ids,
        "failures": failures,
        "verdict": verdict(&failures),
    }))
}

// ---------- 5. relationship-definition parameter ----------

/// Generate scene framing from a player-declared
/// relationship parameter. Scene templates use
/// `{label}`, `{address}`, and `{reference}` placeholders,
/// filled from the declared terms. A template using a
/// placeholder the declaration does not supply, or any
/// placeholder left over after substitution, fails by
/// name — framing is never silently half-generated.
pub fn relationship_define(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let rel = obj(req(m, "relationship")?, "relationship")?;
    let label = field_str(rel, "label", "relationship")?;
    let terms = obj(
        rel.get("terms")
            .ok_or("relationship requires a 'terms' object")?,
        "relationship.terms",
    )?;
    let mut table: BTreeMap<String, String> = BTreeMap::new();
    table.insert("label".to_string(), label.clone());
    for key in ["address", "reference"] {
        if let Some(v) = terms.get(key) {
            let Some(s) = v.as_str().filter(|s| !s.trim().is_empty()) else {
                return Err(format!(
                    "relationship.terms.{key} must be a non-empty string"
                ));
            };
            table.insert(key.to_string(), s.to_string());
        }
    }
    let scenes = req_arr(m, "scenes")?;
    if scenes.is_empty() {
        return Err("scenes must be a non-empty array".into());
    }
    let mut failures: Vec<String> = Vec::new();
    let mut rendered: Vec<Value> = Vec::new();
    for (i, s) in scenes.iter().enumerate() {
        let what = format!("scenes[{i}]");
        let s = obj(s, &what)?;
        let id = field_str(s, "scene_id", &what)?;
        let template = field_str(s, "template", &what)?;
        let mut out = template.clone();
        let mut ok_scene = true;
        for key in ["label", "address", "reference"] {
            let token = format!("{{{key}}}");
            if out.contains(&token) {
                match table.get(key) {
                    Some(v) => out = out.replace(&token, v),
                    None => {
                        failures.push(format!(
                            "scene {id} uses {{{key}}} but the relationship declares no {key} term"
                        ));
                        ok_scene = false;
                    }
                }
            }
        }
        if out.contains('{') && out.contains('}') {
            failures.push(format!(
                "scene {id} has an unresolved placeholder after substitution"
            ));
            ok_scene = false;
        }
        if ok_scene {
            rendered.push(json!({"scene_id": id, "framing": out}));
        }
    }
    Ok(json!({
        "label": label,
        "terms": table,
        "rendered": rendered,
        "rendered_count": rendered.len(),
        "failures": failures,
        "verdict": verdict(&failures),
    }))
}

// ---------- 6. key-phrase inventory ----------

/// Spend one key phrase from the player's inventory to
/// open its character-specific line. Phrases are
/// consumable: a phrase already spent, not held, or not
/// keyed to the named character fails by name. Unknown
/// phrase ids are a refusal.
pub fn key_phrase_use(args: &Value) -> R<Value> {
    let m = obj(args, "arguments")?;
    let phrases = req_arr(m, "phrases")?;
    let inventory = opt_arr(m, "inventory")?;
    let spent = opt_arr(m, "spent")?;
    let use_ = obj(req(m, "use")?, "use")?;
    let phrase_id = field_str(use_, "phrase_id", "use")?;
    let character = field_str(use_, "character", "use")?;
    let mut by_id: BTreeMap<String, &Map<String, Value>> = BTreeMap::new();
    for (i, p) in phrases.iter().enumerate() {
        let what = format!("phrases[{i}]");
        let p = obj(p, &what)?;
        let id = field_str(p, "phrase_id", &what)?;
        if by_id.insert(id.clone(), p).is_some() {
            return Err(format!("duplicate phrase_id: {id}"));
        }
    }
    let Some(phrase) = by_id.get(&phrase_id) else {
        return Err(format!("unknown phrase_id: {phrase_id}"));
    };
    let held: BTreeSet<String> = inventory
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let spent_set: BTreeSet<String> = spent
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let mut failures: Vec<String> = Vec::new();
    if spent_set.contains(&phrase_id) {
        failures.push(format!("phrase already spent: {phrase_id}"));
    }
    if !held.contains(&phrase_id) {
        failures.push(format!("phrase not in inventory: {phrase_id}"));
    }
    let unlocks = obj(
        phrase
            .get("unlocks")
            .ok_or("phrase requires an 'unlocks' object")?,
        "phrase.unlocks",
    )?;
    let line = unlocks.get(&character).and_then(Value::as_str);
    if line.is_none() {
        failures.push(format!(
            "phrase {phrase_id} opens no line for character {character}"
        ));
    }
    if !failures.is_empty() {
        return Ok(json!({
            "verdict": verdict(&failures),
            "failures": failures,
            "unlocked_line": Value::Null,
            "remaining_inventory": held.difference(&spent_set).cloned().collect::<Vec<_>>(),
        }));
    }
    let mut remaining: Vec<String> = held
        .difference(&spent_set)
        .filter(|id| *id != &phrase_id)
        .cloned()
        .collect();
    remaining.sort();
    Ok(json!({
        "verdict": "pass",
        "failures": [],
        "phrase_id": phrase_id,
        "character": character,
        "unlocked_line": line,
        "remaining_inventory": remaining,
    }))
}
