//! UI reference corpus (group 23): a set/screen corpus model
//! over estate-owned screens, a closed tagging taxonomy, faceted
//! search with did-you-mean validation, per-set gameplay-clip
//! records, and provenance + licence carriage.
//!
//! Adapted clean-room from the OpenGame mechanism study
//! (lane opengame-re-20261231, GRILL.md SS C): the corpus holds
//! estate material only. Media addresses are derived from each
//! record's content hash, never stored; `media_present` states
//! honestly whether the addressed file exists under the server
//! home. The corpus document is `uiref.json` in the server home,
//! loaded whole, written only by `uiref_enrol_set` via
//! write-temp-then-rename, so a refused enrolment leaves the
//! file byte-identical.

use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use crate::model::{fold, is_sha256_hex, is_valid_id};
use crate::store::Store;
use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

/// Maximum sets in the corpus (bounded work).
pub const SETS_MAX: usize = 512;
/// Maximum screens in one set.
pub const SCREENS_PER_SET_MAX: usize = 32;
/// Maximum screens in the whole corpus.
pub const SCREENS_MAX: usize = 8192;
/// Default page size for search tools.
pub const LIMIT_DEFAULT: u64 = 20;
/// Maximum page size; larger requests are clamped and reported.
pub const LIMIT_MAX: u64 = 100;
/// Longest clip duration the record accepts, in seconds.
pub const CLIP_SECONDS_MAX: u64 = 600;

/// The estate corpus's own licence line, carried in every
/// uiref response envelope (M7 licence carriage).
pub const LICENCE_LINE: &str = "Estate UI reference corpus: screens are estate-owned \
    material recorded for design reference; the ardor server is Apache-2.0.";

const TAXONOMY_JSON: &str = include_str!("../uiref-taxonomy.json");
const SEED_JSON: &str = include_str!("../uiref.json");

fn params(message: impl Into<String>) -> ToolFailure {
    ToolFailure::params(message)
}

fn domain(code: &str, message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(code.to_string(), message)
}

// ---------- taxonomy (M2) ----------

/// The closed taxonomy, parsed once from the in-tree data file.
pub fn taxonomy() -> &'static Value {
    static TAXONOMY: OnceLock<Value> = OnceLock::new();
    TAXONOMY
        .get_or_init(|| serde_json::from_str(TAXONOMY_JSON).expect("in-tree taxonomy file parses"))
}

/// The category key a screen type belongs to (derived from the
/// taxonomy, never stored on a screen).
pub fn category_of(screen_type: &str) -> Option<&'static str> {
    taxonomy()["categories"]
        .as_array()?
        .iter()
        .find(|cat| {
            cat["types"]
                .as_array()
                .is_some_and(|types| types.iter().any(|t| t["key"] == screen_type))
        })
        .and_then(|cat| cat["key"].as_str())
}

/// True when `screen_type` is a taxonomy type key.
pub fn is_valid_type(screen_type: &str) -> bool {
    category_of(screen_type).is_some()
}

/// The category keys of the taxonomy.
pub fn category_keys() -> Vec<String> {
    taxonomy()["categories"]
        .as_array()
        .map(|cats| {
            cats.iter()
                .filter_map(|c| c["key"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The closed value list of one facet (`style`, `genre`,
/// `platform`, `era`, `view`); empty for an unknown facet.
pub fn facet_values(facet: &str) -> Vec<String> {
    taxonomy()["facets"][facet]
        .as_array()
        .map(|vals| {
            vals.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// ---------- did-you-mean (M4) ----------

/// Two-row Levenshtein distance. Inputs are bounded by the
/// closed facet lists (<= 64 values of <= 64 bytes each).
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur: Vec<usize> = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// The closest valid value for an unrecognised facet value:
/// offered only at edit distance <= 2 or on a prefix/substring
/// relation; otherwise no suggestion is invented.
fn suggest(value: &str, valid: &[String]) -> Option<String> {
    let folded = fold(value);
    let mut best: Option<(usize, &String)> = None;
    for candidate in valid {
        let dist = levenshtein(&folded, candidate);
        let related = candidate.starts_with(&folded)
            || folded.starts_with(candidate.as_str())
            || candidate.contains(&folded);
        if (dist <= 2 || related) && best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, candidate));
        }
    }
    best.map(|(_, c)| c.clone())
}

/// Facet validation outcome: the values that may reach the
/// matcher, plus the oracle-shaped report fields.
struct FacetCheck {
    valid: Vec<String>,
    not_understood: Vec<String>,
    did_you_mean: Map<String, Value>,
}

/// Validate raw facet values against one facet's closed list.
/// Unrecognised values are excluded from the search, reported
/// in `not_understood`, and matched for a suggestion (M4).
fn check_facet(facet: &str, raw: &[String], valid_list: &[String]) -> FacetCheck {
    let mut check = FacetCheck {
        valid: Vec::new(),
        not_understood: Vec::new(),
        did_you_mean: Map::new(),
    };
    for value in raw {
        if valid_list.contains(value) {
            check.valid.push(value.clone());
        } else {
            check.not_understood.push(format!("{facet} \"{value}\""));
            if let Some(guess) = suggest(value, valid_list) {
                check
                    .did_you_mean
                    .insert(value.clone(), Value::String(guess));
            }
        }
    }
    check
}

fn merge_check(into: &mut FacetCheck, other: FacetCheck) {
    into.valid.extend(other.valid);
    into.not_understood.extend(other.not_understood);
    into.did_you_mean.extend(other.did_you_mean);
}

// ---------- corpus store (M1) ----------

fn corpus_path(store: &Store) -> std::path::PathBuf {
    store.root().join("uiref.json")
}

/// Load the corpus whole. A missing document is seeded from
/// the in-tree estate seed file and persisted; a malformed or
/// invalid one is a hard error, never a guess.
pub fn load_corpus(store: &Store) -> R<Value> {
    let path = corpus_path(store);
    if !path.is_file() {
        let seed: Value = serde_json::from_str(SEED_JSON)
            .map_err(|e| domain("corrupt_state", format!("seed corpus does not parse: {e}")))?;
        validate_corpus(&seed)?;
        save_corpus(store, &seed)?;
        return Ok(seed);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| domain("io", format!("cannot read {}: {e}", path.display())))?;
    let parsed: Value = serde_json::from_str(&text).map_err(|e| {
        domain(
            "corrupt_state",
            format!("{} is not valid JSON: {e}", path.display()),
        )
    })?;
    validate_corpus(&parsed)?;
    Ok(parsed)
}

/// Persist the corpus atomically (write-temp-then-rename).
fn save_corpus(store: &Store, corpus: &Value) -> R<()> {
    let text = serde_json::to_string_pretty(corpus).expect("values serialize");
    let tmp = store.root().join(".uiref.json.tmp");
    let target = corpus_path(store);
    std::fs::write(&tmp, format!("{text}\n"))
        .map_err(|e| domain("io", format!("cannot write {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, &target)
        .map_err(|e| domain("io", format!("cannot replace {}: {e}", target.display())))?;
    Ok(())
}

fn sets_of(corpus: &Value) -> &Vec<Value> {
    static EMPTY: Vec<Value> = Vec::new();
    corpus["sets"].as_array().unwrap_or(&EMPTY)
}

fn find_set<'a>(corpus: &'a Value, slug: &str) -> Option<&'a Value> {
    sets_of(corpus)
        .iter()
        .find(|s| s["slug"].as_str() == Some(slug))
}

// ---------- validation (M1/M6/M7 enrolment discipline) ----------

fn require_generated_with(owner: &Value, what: &str) -> R<()> {
    let gw = &owner["generated_with"];
    let ok = gw["tool"].as_str().is_some_and(|s| !s.is_empty())
        && gw["version"].as_str().is_some_and(|s| !s.is_empty());
    if ok {
        Ok(())
    } else {
        Err(domain(
            "generated_with_required",
            format!("{what} requires generated_with {{tool, version}}"),
        ))
    }
}

fn check_facet_field(set: &Value, key: &str, facet: &str) -> R<()> {
    let value = set[key].as_str().unwrap_or("");
    if facet_values(facet).iter().any(|v| v == value) {
        Ok(())
    } else {
        Err(domain(
            "uiref_facet_invalid",
            format!("set field {key} value {value} is not in the closed {facet} list"),
        ))
    }
}

fn check_facet_array(set: &Value, key: &str, facet: &str) -> R<()> {
    let Some(items) = set[key].as_array() else {
        return Err(domain(
            "uiref_facet_invalid",
            format!("set field {key} must be an array of {facet} values"),
        ));
    };
    for item in items {
        let value = item.as_str().unwrap_or("");
        if !facet_values(facet).iter().any(|v| v == value) {
            return Err(domain(
                "uiref_facet_invalid",
                format!("set field {key} value {value} is not in the closed {facet} list"),
            ));
        }
    }
    Ok(())
}

/// Validate one set record against the taxonomy and the corpus
/// invariants. Every failure is a named refusal; nothing here
/// mutates state.
pub fn validate_set(set: &Value) -> R<()> {
    let slug = set["slug"].as_str().unwrap_or("");
    if !is_valid_id(slug) {
        return Err(domain(
            "uiref_slug_invalid",
            format!("set slug must be a lowercase slug: {slug}"),
        ));
    }
    if set["title"].as_str().is_none_or(|s| s.is_empty()) {
        return Err(domain(
            "uiref_title_required",
            "set requires a non-empty title",
        ));
    }
    if !matches!(set["origin_lane"].as_str(), Some("ntranch" | "qompassai"))
        || !matches!(set["content_label"].as_str(), Some("sfw" | "nsfw"))
    {
        return Err(domain(
            "lane_stamp_required",
            "set requires origin_lane (ntranch|qompassai) and content_label (sfw|nsfw)",
        ));
    }
    check_facet_field(set, "style", "style")?;
    check_facet_field(set, "era", "era")?;
    check_facet_field(set, "view", "view")?;
    check_facet_array(set, "genres", "genre")?;
    check_facet_array(set, "platforms", "platform")?;
    let Some(screens) = set["screens"].as_array() else {
        return Err(domain(
            "uiref_screens_required",
            "set requires a screens array",
        ));
    };
    if screens.is_empty() || screens.len() > SCREENS_PER_SET_MAX {
        return Err(domain(
            "uiref_screens_bound",
            format!("a set carries 1..={SCREENS_PER_SET_MAX} screens"),
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for screen in screens {
        let sslug = screen["slug"].as_str().unwrap_or("");
        if !is_valid_id(sslug) {
            return Err(domain(
                "uiref_slug_invalid",
                format!("screen slug must be a lowercase slug: {sslug}"),
            ));
        }
        if seen.contains(&sslug) {
            return Err(domain(
                "uiref_screen_duplicate",
                format!("duplicate screen slug in set: {sslug}"),
            ));
        }
        seen.push(sslug);
        let stype = screen["type"].as_str().unwrap_or("");
        if !is_valid_type(stype) {
            return Err(domain(
                "uiref_type_unknown",
                format!("screen type is not in the taxonomy: {stype}"),
            ));
        }
        if !screen["media_hash"].as_str().is_some_and(is_sha256_hex) {
            return Err(domain(
                "uiref_media_hash_invalid",
                format!("screen {sslug} requires a sha256 media_hash"),
            ));
        }
        require_generated_with(screen, &format!("screen {sslug}"))?;
    }
    if let Some(clip) = set.get("clip").filter(|c| !c.is_null()) {
        let source = clip["source_screen"].as_str().unwrap_or("");
        if !seen.contains(&source) {
            return Err(domain(
                "uiref_clip_source_unknown",
                format!("clip source screen is not a screen of this set: {source}"),
            ));
        }
        if !clip["media_hash"].as_str().is_some_and(is_sha256_hex) {
            return Err(domain(
                "uiref_media_hash_invalid",
                "clip requires a sha256 media_hash",
            ));
        }
        let seconds = clip["seconds"].as_u64().unwrap_or(0);
        if seconds == 0 || seconds > CLIP_SECONDS_MAX {
            return Err(domain(
                "uiref_clip_seconds_bound",
                format!("clip seconds must be in 1..={CLIP_SECONDS_MAX}"),
            ));
        }
        if !clip["has_sound"].is_boolean() {
            return Err(domain(
                "uiref_clip_sound_required",
                "clip requires a boolean has_sound",
            ));
        }
        require_generated_with(clip, "clip")?;
    }
    Ok(())
}

fn validate_corpus(corpus: &Value) -> R<()> {
    let sets = sets_of(corpus);
    if sets.len() > SETS_MAX {
        return Err(domain(
            "uiref_sets_bound",
            format!("corpus carries at most {SETS_MAX} sets"),
        ));
    }
    let mut total_screens = 0usize;
    let mut slugs: Vec<&str> = Vec::new();
    for set in sets {
        validate_set(set)?;
        let slug = set["slug"].as_str().unwrap_or("");
        if slugs.contains(&slug) {
            return Err(domain(
                "uiref_set_duplicate",
                format!("duplicate set slug in corpus: {slug}"),
            ));
        }
        slugs.push(slug);
        total_screens += set["screens"].as_array().map_or(0, Vec::len);
    }
    if total_screens > SCREENS_MAX {
        return Err(domain(
            "uiref_screens_bound",
            format!("corpus carries at most {SCREENS_MAX} screens"),
        ));
    }
    Ok(())
}

// ---------- derived media addresses (M1/M6) ----------

/// Multi-resolution still addresses derived from a content
/// hash (never stored).
pub fn media_addresses(hash: &str) -> Value {
    json!({
        "1920": format!("uiref/media/{hash}-1920.webp"),
        "960": format!("uiref/media/{hash}-960.webp"),
        "480": format!("uiref/media/{hash}-480.webp"),
    })
}

/// Multi-resolution clip addresses derived from a content hash.
pub fn clip_addresses(hash: &str) -> Value {
    json!({
        "1080": format!("uiref/media/{hash}-1080.mp4"),
        "720": format!("uiref/media/{hash}-720.mp4"),
        "480": format!("uiref/media/{hash}-480.mp4"),
        "poster": format!("uiref/media/{hash}-poster.webp"),
    })
}

fn media_present(store: &Store, address: &str) -> bool {
    store.root().join(address).is_file()
}

fn screen_view(store: &Store, set: &Value, screen: &Value) -> Value {
    let hash = screen["media_hash"].as_str().unwrap_or("");
    let addresses = media_addresses(hash);
    json!({
        "set": set["slug"],
        "slug": screen["slug"],
        "type": screen["type"],
        "category": category_of(screen["type"].as_str().unwrap_or("")),
        "label": screen["label"],
        "media_hash": hash,
        "addresses": addresses,
        "media_present": media_present(store, &format!("uiref/media/{hash}-1920.webp")),
        "generated_with": screen["generated_with"],
    })
}

fn clip_view(store: &Store, clip: &Value) -> Value {
    let hash = clip["media_hash"].as_str().unwrap_or("");
    json!({
        "source_screen": clip["source_screen"],
        "media_hash": hash,
        "seconds": clip["seconds"],
        "has_sound": clip["has_sound"],
        "generated_with": clip["generated_with"],
        "addresses": clip_addresses(hash),
        "media_present": media_present(store, &format!("uiref/media/{hash}-1080.mp4")),
    })
}

fn set_summary(set: &Value) -> Value {
    let first_hash = set["screens"][0]["media_hash"].as_str().unwrap_or("");
    json!({
        "slug": set["slug"],
        "title": set["title"],
        "project": set["project"],
        "style": set["style"],
        "genres": set["genres"],
        "platforms": set["platforms"],
        "era": set["era"],
        "view": set["view"],
        "look": set["look"],
        "avg_colour": set["avg_colour"],
        "origin_lane": set["origin_lane"],
        "content_label": set["content_label"],
        "screen_count": set["screens"].as_array().map_or(0, Vec::len),
        "has_video": set.get("clip").is_some_and(|c| !c.is_null()),
        "strip_address": format!("uiref/media/{first_hash}-strip.webp"),
    })
}

fn set_view(store: &Store, set: &Value) -> Value {
    let mut view = set_summary(set);
    let screens: Vec<Value> = set["screens"]
        .as_array()
        .map(|screens| screens.iter().map(|s| screen_view(store, set, s)).collect())
        .unwrap_or_default();
    view["screens"] = Value::Array(screens);
    view["clip"] = match set.get("clip").filter(|c| !c.is_null()) {
        Some(clip) => clip_view(store, clip),
        None => Value::Null,
    };
    view
}

// ---------- argument helpers (typed extraction, M5) ----------

fn opt_str(map: &Map<String, Value>, key: &str) -> R<Option<String>> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(params(format!("argument {key} must be a string"))),
    }
}

fn opt_bool(map: &Map<String, Value>, key: &str) -> R<Option<bool>> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(params(format!("argument {key} must be a boolean"))),
    }
}

fn opt_limit_offset(map: &Map<String, Value>) -> R<(u64, u64)> {
    let raw_limit = match map.get("limit") {
        None | Some(Value::Null) => LIMIT_DEFAULT,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| params("argument limit must be a non-negative integer"))?,
    };
    let offset = match map.get("offset") {
        None | Some(Value::Null) => 0,
        Some(v) => v
            .as_u64()
            .ok_or_else(|| params("argument offset must be a non-negative integer"))?,
    };
    Ok((raw_limit.min(LIMIT_MAX), offset))
}

fn opt_str_array(map: &Map<String, Value>, key: &str) -> R<Vec<String>> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                let Some(s) = item.as_str() else {
                    return Err(params(format!(
                        "argument {key} must be an array of strings"
                    )));
                };
                out.push(s.to_string());
            }
            Ok(out)
        }
        Some(_) => Err(params(format!(
            "argument {key} must be an array of strings"
        ))),
    }
}

fn page<T: Clone>(items: &[T], limit: u64, offset: u64) -> Vec<T> {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    let take = usize::try_from(limit).unwrap_or(usize::MAX);
    items.iter().skip(start).take(take).cloned().collect()
}

// ---------- tools ----------

/// `uiref_list_types`: the taxonomy plus live corpus counts.
pub fn list_types(store: &Store) -> R<Value> {
    let corpus = load_corpus(store)?;
    let sets = sets_of(&corpus);
    let screens: usize = sets
        .iter()
        .map(|s| s["screens"].as_array().map_or(0, Vec::len))
        .sum();
    let with_video = sets
        .iter()
        .filter(|s| s.get("clip").is_some_and(|c| !c.is_null()))
        .count();
    Ok(json!({
        "taxonomy": taxonomy().clone(),
        "counts": {"sets": sets.len(), "screens": screens, "sets_with_video": with_video},
        "licence": LICENCE_LINE,
    }))
}

/// `uiref_search_sets`: faceted search over sets (M3 + M4).
pub fn search_sets(store: &Store, args: &Value) -> R<Value> {
    let map = args.as_object().cloned().unwrap_or_default();
    let corpus = load_corpus(store)?;
    let query = opt_str(&map, "query")?.map(|q| fold(&q));
    let has_video = opt_bool(&map, "has_video")?;
    let (limit, offset) = opt_limit_offset(&map)?;
    let mut check = FacetCheck {
        valid: Vec::new(),
        not_understood: Vec::new(),
        did_you_mean: Map::new(),
    };
    // Single-value facets, validated one axis at a time; the
    // surviving value per axis is kept beside its check.
    let mut axis: Map<String, Value> = Map::new();
    for (key, facet) in [
        ("style", "style"),
        ("genre", "genre"),
        ("platform", "platform"),
        ("era", "era"),
        ("view", "view"),
    ] {
        if let Some(raw) = opt_str(&map, key)? {
            let one = check_facet(facet, &[raw], &facet_values(facet));
            if let Some(v) = one.valid.first() {
                axis.insert(key.to_string(), Value::String(v.clone()));
            }
            merge_check(&mut check, one);
        }
    }
    let axis_str = |key: &str| axis.get(key).and_then(Value::as_str);
    let mut matched: Vec<Value> = Vec::new();
    for set in sets_of(&corpus) {
        if let Some(q) = &query {
            let hay = fold(&format!(
                "{} {} {}",
                set["title"].as_str().unwrap_or(""),
                set["look"].as_str().unwrap_or(""),
                set["slug"].as_str().unwrap_or("")
            ));
            if !hay.contains(q.as_str()) {
                continue;
            }
        }
        if axis_str("style").is_some_and(|v| set["style"] != v) {
            continue;
        }
        if axis_str("era").is_some_and(|v| set["era"] != v) {
            continue;
        }
        if axis_str("view").is_some_and(|v| set["view"] != v) {
            continue;
        }
        if axis_str("genre").is_some_and(|v| {
            !set["genres"]
                .as_array()
                .is_some_and(|g| g.iter().any(|x| x == v))
        }) {
            continue;
        }
        if axis_str("platform").is_some_and(|v| {
            !set["platforms"]
                .as_array()
                .is_some_and(|g| g.iter().any(|x| x == v))
        }) {
            continue;
        }
        if has_video.is_some_and(|want| set.get("clip").is_some_and(|c| !c.is_null()) != want) {
            continue;
        }
        matched.push(set_summary(set));
    }
    let total = matched.len();
    Ok(json!({
        "total_sets": total,
        "limit": limit,
        "offset": offset,
        "results": page(&matched, limit, offset),
        "not_understood": check.not_understood,
        "did_you_mean": check.did_you_mean,
        "hint": if check.not_understood.is_empty() { Value::Null } else {
            Value::String("unrecognised facet values were excluded from the search".to_string())
        },
        "licence": LICENCE_LINE,
    }))
}

/// `uiref_search_screens`: faceted search over screens (M3 + M4).
pub fn search_screens(store: &Store, args: &Value) -> R<Value> {
    let map = args.as_object().cloned().unwrap_or_default();
    let corpus = load_corpus(store)?;
    let query = opt_str(&map, "query")?.map(|q| fold(&q));
    let (limit, offset) = opt_limit_offset(&map)?;
    let mut check = FacetCheck {
        valid: Vec::new(),
        not_understood: Vec::new(),
        did_you_mean: Map::new(),
    };
    let type_list: Vec<String> = taxonomy()["categories"]
        .as_array()
        .map(|cats| {
            cats.iter()
                .flat_map(|c| {
                    c["types"]
                        .as_array()
                        .map(|ts| {
                            ts.iter()
                                .filter_map(|t| t["key"].as_str().map(str::to_string))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    let raw_types = opt_str_array(&map, "type")?;
    let type_check = check_facet("type", &raw_types, &type_list);
    let wanted_types = type_check.valid.clone();
    merge_check(&mut check, type_check);
    let mut category: Option<String> = None;
    if let Some(raw) = opt_str(&map, "category")? {
        let one = check_facet("category", &[raw], &category_keys());
        category = one.valid.first().cloned();
        merge_check(&mut check, one);
    }
    let mut style: Option<String> = None;
    if let Some(raw) = opt_str(&map, "style")? {
        let one = check_facet("style", &[raw], &facet_values("style"));
        style = one.valid.first().cloned();
        merge_check(&mut check, one);
    }
    let mut genre: Option<String> = None;
    if let Some(raw) = opt_str(&map, "genre")? {
        let one = check_facet("genre", &[raw], &facet_values("genre"));
        genre = one.valid.first().cloned();
        merge_check(&mut check, one);
    }
    let mut matched: Vec<Value> = Vec::new();
    for set in sets_of(&corpus) {
        if style.as_deref().is_some_and(|v| set["style"] != v) {
            continue;
        }
        if genre.as_deref().is_some_and(|v| {
            !set["genres"]
                .as_array()
                .is_some_and(|g| g.iter().any(|x| x == v))
        }) {
            continue;
        }
        let Some(screens) = set["screens"].as_array() else {
            continue;
        };
        for screen in screens {
            let stype = screen["type"].as_str().unwrap_or("");
            if !wanted_types.is_empty() && !wanted_types.iter().any(|t| t == stype) {
                continue;
            }
            if category
                .as_deref()
                .is_some_and(|c| category_of(stype) != Some(c))
            {
                continue;
            }
            if let Some(q) = &query {
                let hay = fold(&format!(
                    "{} {} {}",
                    screen["label"].as_str().unwrap_or(""),
                    screen["slug"].as_str().unwrap_or(""),
                    set["title"].as_str().unwrap_or("")
                ));
                if !hay.contains(q.as_str()) {
                    continue;
                }
            }
            matched.push(screen_view(store, set, screen));
        }
    }
    let total = matched.len();
    Ok(json!({
        "total_screens": total,
        "limit": limit,
        "offset": offset,
        "results": page(&matched, limit, offset),
        "not_understood": check.not_understood,
        "did_you_mean": check.did_you_mean,
        "hint": if check.not_understood.is_empty() { Value::Null } else {
            Value::String("unrecognised facet values were excluded from the search".to_string())
        },
        "licence": LICENCE_LINE,
    }))
}

/// `uiref_get_set`: one set with its ordered screens and clip.
pub fn get_set(store: &Store, args: &Value) -> R<Value> {
    let map = args.as_object().cloned().unwrap_or_default();
    let slug = opt_str(&map, "set")?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| params("missing or empty string argument: set"))?;
    let corpus = load_corpus(store)?;
    let set = find_set(&corpus, &slug)
        .ok_or_else(|| domain("uiref_set_not_found", format!("no uiref set named {slug}")))?;
    let mut view = set_view(store, set);
    view["licence"] = Value::String(LICENCE_LINE.to_string());
    Ok(view)
}

/// `uiref_get_screen`: one screen plus its set's clip.
pub fn get_screen(store: &Store, args: &Value) -> R<Value> {
    let map = args.as_object().cloned().unwrap_or_default();
    let set_slug = opt_str(&map, "set")?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| params("missing or empty string argument: set"))?;
    let screen_slug = opt_str(&map, "screen")?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| params("missing or empty string argument: screen"))?;
    let corpus = load_corpus(store)?;
    let set = find_set(&corpus, &set_slug).ok_or_else(|| {
        domain(
            "uiref_set_not_found",
            format!("no uiref set named {set_slug}"),
        )
    })?;
    let screen = set["screens"]
        .as_array()
        .and_then(|screens| {
            screens
                .iter()
                .find(|s| s["slug"].as_str() == Some(screen_slug.as_str()))
        })
        .ok_or_else(|| {
            domain(
                "uiref_screen_not_found",
                format!("no screen {screen_slug} in set {set_slug}"),
            )
        })?;
    let mut view = screen_view(store, set, screen);
    view["clip"] = match set.get("clip").filter(|c| !c.is_null()) {
        Some(clip) => clip_view(store, clip),
        None => Value::Null,
    };
    view["licence"] = Value::String(LICENCE_LINE.to_string());
    Ok(view)
}

/// `uiref_enrol_set`: the one gated write. Validation runs in
/// full before any save, so a refusal leaves `uiref.json`
/// byte-identical.
pub fn enrol_set(store: &Store, args: &Value) -> R<Value> {
    let map = args.as_object().cloned().unwrap_or_default();
    let Some(set) = map.get("set").filter(|v| v.is_object()) else {
        return Err(params("missing or non-object argument: set"));
    };
    let set = set.clone();
    let mut corpus = load_corpus(store)?;
    validate_set(&set)?;
    let slug = set["slug"].as_str().unwrap_or("").to_string();
    if find_set(&corpus, &slug).is_some() {
        return Err(domain(
            "uiref_set_duplicate",
            format!("a uiref set named {slug} already exists"),
        ));
    }
    if sets_of(&corpus).len() >= SETS_MAX {
        return Err(domain(
            "uiref_sets_bound",
            format!("corpus carries at most {SETS_MAX} sets"),
        ));
    }
    let total_screens: usize = sets_of(&corpus)
        .iter()
        .map(|s| s["screens"].as_array().map_or(0, Vec::len))
        .sum();
    let new_screens = set["screens"].as_array().map_or(0, Vec::len);
    if total_screens + new_screens > SCREENS_MAX {
        return Err(domain(
            "uiref_screens_bound",
            format!("corpus carries at most {SCREENS_MAX} screens"),
        ));
    }
    corpus["sets"]
        .as_array_mut()
        .expect("corpus sets is an array")
        .push(set);
    save_corpus(store, &corpus)?;
    Ok(json!({
        "enrolled": slug,
        "sets": sets_of(&corpus).len(),
        "licence": LICENCE_LINE,
    }))
}
