//! Catalogue browser model: the boudoir catalogue of record
//! (`boudoir-catalogue/1`) joined with ardor-side facet
//! annotations (`ardor-catalogue-facets/1`).
//!
//! Placement law (Owner ruling, 2026-12-07): boudoir is the
//! catalogue of record — entries, families, freeze hashes and
//! link-records live there and are only ever read here. Ardor
//! holds the scaffolds: the facet annotations (genre, animation
//! categories) and the stack profiles a selection composes
//! against live in ardor, versioned with the maker.
//!
//! Dual usability (estate doctrine): every state in this module
//! is plain data. The browser's filters and composed selection
//! serialise to JSON and restore from it (`state_json` /
//! `restore_state`), so the full-screen TUI, line mode, and any
//! code driver see and drive the identical state — there is no
//! TUI-only state.
//!
//! Fail-closed law, in boudoir's own style: malformed documents,
//! mislabelled stacks, and incompatible compositions refuse by
//! name (`CAT-*`) and never coerce.

use serde_json::{Map, Value, json};

/// Maximum manifest entries accepted in one catalogue.
pub const ENTRIES_MAX: usize = 4096;
/// Maximum facet records accepted in one facets document.
pub const FACETS_MAX: usize = 1024;
/// Maximum stack profiles accepted in one facets document.
pub const PROFILES_MAX: usize = 64;
/// Maximum languages in one stack profile.
pub const LANGUAGES_MAX: usize = 8;
/// Maximum animation categories on one facet or profile.
pub const CATEGORIES_MAX: usize = 16;

/// The animation-category reference set (the cross-medium
/// animation pipeline's medium list): the closed vocabulary the
/// animation facet and every stack profile draw from.
pub const ANIM_CATEGORIES: [(&str, &str); 6] = [
    ("2d", "2D"),
    ("3d", "3D"),
    ("live2d", "Live2D"),
    ("pixel", "pixel/sprite"),
    ("cel", "cel"),
    ("composite", "composite"),
];

/// Display label for one animation-category id.
pub fn anim_label(id: &str) -> Option<&'static str> {
    ANIM_CATEGORIES
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, label)| *label)
}

/// One entry of the boudoir catalogue manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestEntry {
    /// Catalogue id.
    pub id: String,
    /// Catalogue family (garment, game-pattern, cookbook, …).
    pub family: String,
    /// The entry document's format token.
    pub format: String,
    /// Path inside the catalogue, when enrolled.
    pub path: Option<String>,
    /// Freeze hash of the entry document, when enrolled.
    pub sha256: Option<String>,
    /// Bloch content label.
    pub content_label: String,
    /// `enrolled` or `pending`.
    pub status: String,
}

/// Single-language vs hybrid, as a property of a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackMode {
    /// Exactly one language carries the whole game.
    Single,
    /// Two or more languages, each with a named job.
    Hybrid,
}

impl StackMode {
    /// The facets-document token.
    pub fn token(self) -> &'static str {
        match self {
            StackMode::Single => "single",
            StackMode::Hybrid => "hybrid",
        }
    }

    fn parse(token: &str) -> Option<StackMode> {
        match token {
            "single" => Some(StackMode::Single),
            "hybrid" => Some(StackMode::Hybrid),
            _ => None,
        }
    }
}

/// One ardor-side stack profile: a scaffold stack a selection
/// can compose against. `mode` is not decoration — it must
/// agree with the language count, and a disagreement refuses
/// the whole facets document at load (`CAT-STACK-MODE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackProfile {
    /// Profile id (`lua-love`, `python-js-web`, …).
    pub id: String,
    /// Languages, in stack order.
    pub languages: Vec<String>,
    /// Frameworks / engines the stack builds on.
    pub frameworks: Vec<String>,
    /// Single-language or hybrid.
    pub mode: StackMode,
    /// What the pairing is for (web, native, …).
    pub purpose: String,
    /// Delivery targets.
    pub targets: Vec<String>,
    /// Animation categories this stack can carry.
    pub categories: Vec<String>,
}

/// One ardor-side facet annotation over a catalogue entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    /// The catalogue entry this annotates.
    pub entry_id: String,
    /// Genre vocabulary value (derived from the catalogue's
    /// own families and pattern kinds — see catalogue-facets).
    pub genre: String,
    /// Animation categories the entry's scaffold serves.
    pub animation: Vec<String>,
    /// The stack profile this entry is bound to, when it is
    /// bound; `None` means stack-agnostic (any profile whose
    /// categories cover the selection may compose).
    pub stack_profile: Option<String>,
    /// One-line description of the template/scaffold.
    pub summary: String,
    /// Where the entry's link-record points, when it has one.
    pub link_target: Option<String>,
}

/// The joined catalogue: boudoir manifest + ardor facets.
#[derive(Debug, Clone)]
pub struct Catalogue {
    /// Manifest entries, in manifest order.
    pub entries: Vec<ManifestEntry>,
    /// Facet annotations, in document order.
    pub facets: Vec<Facet>,
    /// Stack profiles, in document order.
    pub profiles: Vec<StackProfile>,
}

/// Facet filters; every axis optional, all axes conjunctive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    /// Genre value.
    pub genre: Option<String>,
    /// Animation-category id.
    pub animation: Option<String>,
    /// Language name (matches any profile language, resolved
    /// through the facet's bound profile or any profile when
    /// the facet is stack-agnostic).
    pub language: Option<String>,
    /// Stack mode.
    pub mode: Option<StackMode>,
}

/// The browser state: filters, cursor, and the composed
/// selection. Fully serialisable (see `state_json`).
#[derive(Debug, Clone)]
pub struct Browser {
    /// The joined catalogue this browser walks.
    pub catalogue: Catalogue,
    /// Active facet filters.
    pub filters: Filters,
    /// Cursor into the visible list.
    pub cursor: usize,
    /// The composed build configuration, once `select` runs.
    pub selected: Option<Value>,
}

fn req_str(obj: &Map<String, Value>, key: &str, ctx: &str) -> Result<String, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("CAT-FIELD: {ctx}: missing or non-string field '{key}'"))
}

fn opt_str(obj: &Map<String, Value>, key: &str, ctx: &str) -> Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!(
            "CAT-FIELD: {ctx}: field '{key}' must be a string or null"
        )),
    }
}

fn req_str_list(obj: &Map<String, Value>, key: &str, ctx: &str) -> Result<Vec<String>, String> {
    let arr = obj
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("CAT-FIELD: {ctx}: missing or non-array field '{key}'"))?;
    let mut out = Vec::new();
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err(format!(
                "CAT-FIELD: {ctx}: field '{key}' holds a non-string"
            ));
        };
        out.push(s.to_string());
    }
    Ok(out)
}

fn check_categories(values: &[String], ctx: &str) -> Result<(), String> {
    if values.len() > CATEGORIES_MAX {
        return Err(format!(
            "CAT-ANIM: {ctx}: {CATEGORIES_MAX} categories at most"
        ));
    }
    for value in values {
        if anim_label(value).is_none() {
            return Err(format!(
                "CAT-ANIM: {ctx}: '{value}' is not an animation category of record"
            ));
        }
    }
    Ok(())
}

impl Catalogue {
    /// Load and validate a catalogue from the manifest text
    /// (boudoir-catalogue/1) and the facets text
    /// (ardor-catalogue-facets/1). Fail-closed: any defect
    /// refuses the whole load by name.
    pub fn load(manifest_text: &str, facets_text: &str) -> Result<Catalogue, String> {
        let manifest: Value =
            serde_json::from_str(manifest_text).map_err(|e| format!("CAT-PARSE: manifest: {e}"))?;
        let mobj = manifest
            .as_object()
            .ok_or("CAT-FIELD: manifest: not an object")?;
        if req_str(mobj, "format", "manifest")? != "boudoir-catalogue/1" {
            return Err("CAT-FORMAT: manifest: format is not boudoir-catalogue/1".to_string());
        }
        let raw_entries = mobj
            .get("entries")
            .and_then(Value::as_array)
            .ok_or("CAT-FIELD: manifest: missing 'entries' array")?;
        if raw_entries.len() > ENTRIES_MAX {
            return Err(format!("CAT-BOUND: manifest: over {ENTRIES_MAX} entries"));
        }
        let mut entries = Vec::new();
        for (i, raw) in raw_entries.iter().enumerate() {
            let ctx = format!("manifest.entries[{i}]");
            let obj = raw
                .as_object()
                .ok_or_else(|| format!("CAT-FIELD: {ctx}: not an object"))?;
            entries.push(ManifestEntry {
                id: req_str(obj, "id", &ctx)?,
                family: req_str(obj, "family", &ctx)?,
                format: req_str(obj, "format", &ctx)?,
                path: opt_str(obj, "path", &ctx)?,
                sha256: opt_str(obj, "sha256", &ctx)?,
                content_label: req_str(obj, "content_label", &ctx)?,
                status: req_str(obj, "status", &ctx)?,
            });
        }

        let facets_doc: Value =
            serde_json::from_str(facets_text).map_err(|e| format!("CAT-PARSE: facets: {e}"))?;
        let fobj = facets_doc
            .as_object()
            .ok_or("CAT-FIELD: facets: not an object")?;
        if req_str(fobj, "format", "facets")? != "ardor-catalogue-facets/1" {
            return Err("CAT-FORMAT: facets: format is not ardor-catalogue-facets/1".to_string());
        }

        let mut profiles = Vec::new();
        let raw_profiles = fobj
            .get("stack_profiles")
            .and_then(Value::as_array)
            .ok_or("CAT-FIELD: facets: missing 'stack_profiles' array")?;
        if raw_profiles.len() > PROFILES_MAX {
            return Err(format!(
                "CAT-BOUND: facets: over {PROFILES_MAX} stack profiles"
            ));
        }
        for (i, raw) in raw_profiles.iter().enumerate() {
            let ctx = format!("facets.stack_profiles[{i}]");
            let obj = raw
                .as_object()
                .ok_or_else(|| format!("CAT-FIELD: {ctx}: not an object"))?;
            let id = req_str(obj, "id", &ctx)?;
            if profiles.iter().any(|p: &StackProfile| p.id == id) {
                return Err(format!(
                    "CAT-DUPLICATE: {ctx}: stack profile '{id}' declared twice"
                ));
            }
            let languages = req_str_list(obj, "languages", &ctx)?;
            if languages.is_empty() || languages.len() > LANGUAGES_MAX {
                return Err(format!(
                    "CAT-STACK-MODE: {ctx}: a stack names 1..={LANGUAGES_MAX} languages"
                ));
            }
            let mode_token = req_str(obj, "mode", &ctx)?;
            let mode = StackMode::parse(&mode_token)
                .ok_or_else(|| format!("CAT-STACK-MODE: {ctx}: unknown mode '{mode_token}'"))?;
            // The single/hybrid distinction is load-bearing:
            // the label must agree with the language count.
            let honest = match mode {
                StackMode::Single => languages.len() == 1,
                StackMode::Hybrid => languages.len() >= 2,
            };
            if !honest {
                return Err(format!(
                    "CAT-STACK-MODE: {ctx}: profile '{id}' labels {} language(s) as '{}'",
                    languages.len(),
                    mode.token()
                ));
            }
            let categories = req_str_list(obj, "categories", &ctx)?;
            check_categories(&categories, &ctx)?;
            profiles.push(StackProfile {
                id,
                languages,
                frameworks: req_str_list(obj, "frameworks", &ctx)?,
                mode,
                purpose: req_str(obj, "purpose", &ctx)?,
                targets: req_str_list(obj, "targets", &ctx)?,
                categories,
            });
        }

        let mut facets = Vec::new();
        let raw_facets = fobj
            .get("facets")
            .and_then(Value::as_array)
            .ok_or("CAT-FIELD: facets: missing 'facets' array")?;
        if raw_facets.len() > FACETS_MAX {
            return Err(format!(
                "CAT-BOUND: facets: over {FACETS_MAX} facet records"
            ));
        }
        for (i, raw) in raw_facets.iter().enumerate() {
            let ctx = format!("facets.facets[{i}]");
            let obj = raw
                .as_object()
                .ok_or_else(|| format!("CAT-FIELD: {ctx}: not an object"))?;
            let entry_id = req_str(obj, "entry_id", &ctx)?;
            if facets.iter().any(|f: &Facet| f.entry_id == entry_id) {
                return Err(format!(
                    "CAT-DUPLICATE: {ctx}: facet for entry '{entry_id}' declared twice"
                ));
            }
            let genre = req_str(obj, "genre", &ctx)?;
            if genre.is_empty() {
                return Err(format!("CAT-GENRE: {ctx}: genre is empty"));
            }
            let animation = req_str_list(obj, "animation", &ctx)?;
            if animation.is_empty() {
                return Err(format!(
                    "CAT-ANIM: {ctx}: a facet names at least one animation category"
                ));
            }
            check_categories(&animation, &ctx)?;
            let stack_profile = opt_str(obj, "stack_profile", &ctx)?;
            if let Some(profile_id) = &stack_profile
                && !profiles.iter().any(|p| &p.id == profile_id)
            {
                return Err(format!(
                    "CAT-STACK: {ctx}: facet binds unknown stack profile '{profile_id}'"
                ));
            }
            facets.push(Facet {
                entry_id,
                genre,
                animation,
                stack_profile,
                summary: req_str(obj, "summary", &ctx)?,
                link_target: opt_str(obj, "link_target", &ctx)?,
            });
        }

        Ok(Catalogue {
            entries,
            facets,
            profiles,
        })
    }

    /// The manifest entry for one id.
    pub fn entry(&self, id: &str) -> Option<&ManifestEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// The facet annotation for one entry id.
    pub fn facet(&self, entry_id: &str) -> Option<&Facet> {
        self.facets.iter().find(|f| f.entry_id == entry_id)
    }

    /// One stack profile by id.
    pub fn profile(&self, id: &str) -> Option<&StackProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// The facet vocabulary as it exists: sorted genre values,
    /// animation categories in use, languages in use, modes in
    /// use. A thin catalogue shows a thin vocabulary — nothing
    /// is invented to fill it out.
    pub fn vocabulary(&self) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let mut genres: Vec<String> = self.facets.iter().map(|f| f.genre.clone()).collect();
        genres.sort();
        genres.dedup();
        let mut anims: Vec<String> = self
            .facets
            .iter()
            .flat_map(|f| f.animation.iter().cloned())
            .collect();
        anims.sort();
        anims.dedup();
        let mut langs: Vec<String> = self
            .profiles
            .iter()
            .flat_map(|p| p.languages.iter().cloned())
            .collect();
        langs.sort();
        langs.dedup();
        let mut modes: Vec<String> = self
            .profiles
            .iter()
            .map(|p| p.mode.token().to_string())
            .collect();
        modes.sort();
        modes.dedup();
        (genres, anims, langs, modes)
    }
}

impl Browser {
    /// A browser over a loaded catalogue, no filters.
    pub fn new(catalogue: Catalogue) -> Browser {
        Browser {
            catalogue,
            filters: Filters::default(),
            cursor: 0,
            selected: None,
        }
    }

    fn facet_matches(&self, facet: &Facet) -> bool {
        let f = &self.filters;
        if let Some(genre) = &f.genre
            && facet.genre != *genre
        {
            return false;
        }
        if let Some(anim) = &f.animation
            && !facet.animation.iter().any(|a| a == anim)
        {
            return false;
        }
        if f.language.is_some() || f.mode.is_some() {
            // Language/mode filter through the facet's bound
            // profile; a stack-agnostic facet matches when any
            // profile does (it may compose with any of them).
            let candidates: Vec<&StackProfile> = match &facet.stack_profile {
                Some(id) => self.catalogue.profile(id).into_iter().collect(),
                None => self.catalogue.profiles.iter().collect(),
            };
            // Language and mode must hold of the SAME profile:
            // a selection composes against one stack, so a
            // facet that could only match by mixing profiles
            // does not match.
            let stack_ok = candidates.iter().any(|p| {
                let lang_ok = match &f.language {
                    None => true,
                    Some(lang) => p.languages.iter().any(|l| l == lang),
                };
                let mode_ok = match &f.mode {
                    None => true,
                    Some(mode) => p.mode == *mode,
                };
                lang_ok && mode_ok
            });
            if !stack_ok {
                return false;
            }
        }
        true
    }

    /// The facets visible under the active filters, sorted by
    /// entry id (deterministic order is part of the contract:
    /// twin runs render identically).
    pub fn visible(&self) -> Vec<&Facet> {
        let mut out: Vec<&Facet> = self
            .catalogue
            .facets
            .iter()
            .filter(|facet| self.facet_matches(facet))
            .collect();
        out.sort_by(|a, b| a.entry_id.cmp(&b.entry_id));
        out
    }

    /// Manifest entries carrying no facet annotation.
    pub fn unfaceted_count(&self) -> usize {
        self.catalogue
            .entries
            .iter()
            .filter(|e| self.catalogue.facet(&e.id).is_none())
            .count()
    }

    /// Detail lines for one entry: the catalogue record, its
    /// facet, its bound stack, and its link target.
    pub fn detail_lines(&self, entry_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        match self.catalogue.entry(entry_id) {
            Some(entry) => {
                out.push(format!(
                    "{} — {} / {} ({})",
                    entry.id, entry.family, entry.format, entry.status
                ));
                out.push(format!("  content_label: {}", entry.content_label));
                match (&entry.path, &entry.sha256) {
                    (Some(path), Some(sha)) => {
                        out.push(format!("  catalogue path: {path}"));
                        out.push(format!("  freeze: {sha}"));
                    }
                    _ => out.push(
                        "  catalogue path: pending (no enrolled document in this catalogue)"
                            .to_string(),
                    ),
                }
            }
            None => out.push(format!(
                "{entry_id} — not present in this catalogue (facet of record only)"
            )),
        }
        match self.catalogue.facet(entry_id) {
            Some(facet) => {
                out.push(format!("  genre: {}", facet.genre));
                let labels: Vec<String> = facet
                    .animation
                    .iter()
                    .map(|a| format!("{} ({})", anim_label(a).unwrap_or("?"), a))
                    .collect();
                out.push(format!("  animation: {}", labels.join(", ")));
                out.push(format!("  summary: {}", facet.summary));
                match &facet.stack_profile {
                    Some(id) => match self.catalogue.profile(id) {
                        Some(profile) => {
                            out.push(format!(
                                "  stack: {} — {} [{}] via {}",
                                profile.id,
                                profile.mode.token(),
                                profile.languages.join(" + "),
                                profile.frameworks.join(", ")
                            ));
                            out.push(format!("  stack purpose: {}", profile.purpose));
                            out.push(format!("  stack targets: {}", profile.targets.join(", ")));
                        }
                        None => out.push(format!("  stack: {id} (profile missing)")),
                    },
                    None => out.push(
                        "  stack: unbound (stack-agnostic; any covering profile composes)"
                            .to_string(),
                    ),
                }
                match &facet.link_target {
                    Some(target) => out.push(format!("  link-record target: {target}")),
                    None => out.push("  link-record target: none".to_string()),
                }
            }
            None => out.push("  facet: none (not annotated for game-making)".to_string()),
        }
        out
    }

    /// Compose a selection into the build configuration ardor
    /// consumes (`ardor-build-config/1`). Refusals are named
    /// and total: a configuration is emitted whole or not at
    /// all.
    pub fn select(
        &mut self,
        entry_id: &str,
        profile_id: Option<&str>,
        categories: &[String],
    ) -> Result<Value, String> {
        let facet = self
            .catalogue
            .facet(entry_id)
            .ok_or_else(|| {
                format!("CAT-SELECT-NOFACET: '{entry_id}' carries no game-making facet")
            })?
            .clone();
        let entry = self.catalogue.entry(entry_id).ok_or_else(|| {
            format!(
                "CAT-SELECT-PENDING: '{entry_id}' is not enrolled in this catalogue; \
                 its facet is of record but there is no document to build from"
            )
        })?;
        if entry.status != "enrolled" {
            return Err(format!(
                "CAT-SELECT-STATUS: '{entry_id}' has catalogue status '{}', not 'enrolled'",
                entry.status
            ));
        }
        let profile: StackProfile = match (&facet.stack_profile, profile_id) {
            (Some(bound), Some(requested)) if bound != requested => {
                return Err(format!(
                    "CAT-SELECT-STACK: '{entry_id}' is bound to stack profile '{bound}', \
                     not '{requested}'"
                ));
            }
            (Some(bound), _) => self
                .catalogue
                .profile(bound)
                .ok_or_else(|| format!("CAT-STACK: bound profile '{bound}' missing"))?
                .clone(),
            (None, Some(requested)) => self
                .catalogue
                .profile(requested)
                .ok_or_else(|| format!("CAT-SELECT-STACK: unknown stack profile '{requested}'"))?
                .clone(),
            (None, None) => {
                return Err(format!(
                    "CAT-SELECT-NOSTACK: '{entry_id}' is stack-agnostic; name a stack profile"
                ));
            }
        };
        if categories.is_empty() {
            return Err(
                "CAT-SELECT-CATEGORY: a selection names at least one animation category"
                    .to_string(),
            );
        }
        for category in categories {
            if !facet.animation.iter().any(|a| a == category) {
                return Err(format!(
                    "CAT-SELECT-CATEGORY: '{entry_id}' does not serve animation category \
                     '{category}' (it serves: {})",
                    facet.animation.join(", ")
                ));
            }
            if !profile.categories.iter().any(|c| c == category) {
                return Err(format!(
                    "CAT-SELECT-CATEGORY: stack profile '{}' cannot carry animation \
                     category '{category}' (it carries: {})",
                    profile.id,
                    profile.categories.join(", ")
                ));
            }
        }
        let mut cats: Vec<String> = categories.to_vec();
        cats.sort();
        cats.dedup();
        let config = json!({
            "format": "ardor-build-config/1",
            "entry": {
                "id": entry.id,
                "family": entry.family,
                "format": entry.format,
                "path": entry.path,
                "sha256": entry.sha256,
                "content_label": entry.content_label,
            },
            "genre": facet.genre,
            "animation_categories": cats,
            "stack": {
                "profile": profile.id,
                "languages": profile.languages,
                "frameworks": profile.frameworks,
                "mode": profile.mode.token(),
                "purpose": profile.purpose,
                "targets": profile.targets,
            },
            "link_target": facet.link_target,
        });
        self.selected = Some(config.clone());
        Ok(config)
    }

    /// The full browser state as JSON: filters, cursor, and
    /// the composed selection. This is the code-addressable
    /// form of everything the TUI shows.
    pub fn state_json(&self) -> Value {
        json!({
            "format": "ardor-catalogue-state/1",
            "filters": {
                "genre": self.filters.genre,
                "animation": self.filters.animation,
                "language": self.filters.language,
                "mode": self.filters.mode.map(|m| m.token()),
            },
            "cursor": self.cursor,
            "selected": self.selected,
        })
    }

    /// Restore filters, cursor, and selection from
    /// `state_json` output. The catalogue itself is not part
    /// of the state (it is re-read from boudoir).
    pub fn restore_state(&mut self, state: &Value) -> Result<(), String> {
        let obj = state
            .as_object()
            .ok_or("CAT-STATE: state is not an object")?;
        if obj.get("format").and_then(Value::as_str) != Some("ardor-catalogue-state/1") {
            return Err("CAT-STATE: format is not ardor-catalogue-state/1".to_string());
        }
        let mut filters = Filters::default();
        if let Some(f) = obj.get("filters").and_then(Value::as_object) {
            filters.genre = opt_str(f, "genre", "state.filters")?;
            filters.animation = opt_str(f, "animation", "state.filters")?;
            filters.language = opt_str(f, "language", "state.filters")?;
            filters.mode = match opt_str(f, "mode", "state.filters")? {
                None => None,
                Some(token) => Some(
                    StackMode::parse(&token)
                        .ok_or_else(|| format!("CAT-STATE: unknown stack mode '{token}'"))?,
                ),
            };
        }
        self.filters = filters;
        self.cursor = obj
            .get("cursor")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(usize::MAX as u64) as usize;
        self.selected = obj.get("selected").cloned().filter(|v| !v.is_null());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"{
        "format": "boudoir-catalogue/1",
        "version": 1,
        "entries": [
            {"id": "bounded-calendar-life-sim-skeleton", "family": "game-pattern",
             "format": "game-pattern-template/1", "path": "templates/bounded-calendar-life-sim-skeleton.json",
             "sha256": "aaaa", "content_label": "nsfw", "status": "enrolled",
             "provenance": {"source_workflow": "x", "record": "y", "date": "2026-12-01"},
             "pending_source": null},
            {"id": "merge-physics-minigame", "family": "game-pattern",
             "format": "game-pattern-template/1", "path": "templates/merge-physics-minigame.json",
             "sha256": "bbbb", "content_label": "nsfw", "status": "enrolled",
             "provenance": {"source_workflow": "x", "record": "y", "date": "2026-12-01"},
             "pending_source": null},
            {"id": "plain-garment", "family": "clothing",
             "format": "garment-template/1", "path": "templates/plain-garment.json",
             "sha256": "cccc", "content_label": "nsfw", "status": "enrolled",
             "provenance": {"source_workflow": "x", "record": "y", "date": "2026-12-01"},
             "pending_source": null}
        ]
    }"#;

    const FACETS: &str = r#"{
        "format": "ardor-catalogue-facets/1",
        "version": 1,
        "stack_profiles": [
            {"id": "lua-love", "languages": ["lua"], "frameworks": ["love2d"],
             "mode": "single", "purpose": "native desktop 2D games",
             "targets": ["windows", "linux", "macos"],
             "categories": ["2d", "pixel", "cel", "composite"]},
            {"id": "python-js-web", "languages": ["python", "javascript"],
             "frameworks": ["phaser", "flask"], "mode": "hybrid",
             "purpose": "web games: python services behind a javascript client",
             "targets": ["web"], "categories": ["2d", "pixel", "cel"]}
        ],
        "facets": [
            {"entry_id": "bounded-calendar-life-sim-skeleton", "genre": "life-sim",
             "animation": ["2d"], "stack_profile": null,
             "summary": "Life-sim skeleton on a bounded calendar.",
             "link_target": null},
            {"entry_id": "merge-physics-minigame", "genre": "puzzle",
             "animation": ["2d", "live2d"], "stack_profile": "lua-love",
             "summary": "Merge-physics minigame pattern.",
             "link_target": null},
            {"entry_id": "hypnosis-corruption-sidescroller-pipeline", "genre": "side-scroller",
             "animation": ["pixel", "2d"], "stack_profile": "lua-love",
             "summary": "Side-scroller pipeline cookbook.",
             "link_target": "boudoir catalogue (cookbook/1)"}
        ]
    }"#;

    fn browser() -> Browser {
        Browser::new(Catalogue::load(MANIFEST, FACETS).expect("load"))
    }

    // ---- validation ----

    #[test]
    fn load_joins_manifest_and_facets() {
        let b = browser();
        assert_eq!(b.catalogue.entries.len(), 3);
        assert_eq!(b.visible().len(), 3);
        assert_eq!(b.unfaceted_count(), 1);
        let (genres, anims, langs, modes) = b.catalogue.vocabulary();
        assert_eq!(genres, vec!["life-sim", "puzzle", "side-scroller"]);
        assert_eq!(anims, vec!["2d", "live2d", "pixel"]);
        assert_eq!(langs, vec!["javascript", "lua", "python"]);
        assert_eq!(modes, vec!["hybrid", "single"]);
    }

    #[test]
    fn filters_narrow_on_every_axis() {
        let mut b = browser();
        b.filters.genre = Some("life-sim".to_string());
        assert_eq!(b.visible().len(), 1);
        b.filters = Filters::default();
        b.filters.animation = Some("pixel".to_string());
        assert_eq!(b.visible().len(), 1);
        b.filters = Filters::default();
        b.filters.language = Some("python".to_string());
        // The agnostic life-sim facet composes with the hybrid
        // web profile; the two lua-bound facets do not.
        assert_eq!(b.visible().len(), 1);
        assert_eq!(
            b.visible()[0].entry_id,
            "bounded-calendar-life-sim-skeleton"
        );
        b.filters.mode = Some(StackMode::Single);
        assert_eq!(b.visible().len(), 0);
    }

    #[test]
    fn select_composes_a_build_config() {
        let mut b = browser();
        let config = b
            .select("merge-physics-minigame", None, &["2d".to_string()])
            .expect("select");
        assert_eq!(config["format"], "ardor-build-config/1");
        assert_eq!(config["entry"]["id"], "merge-physics-minigame");
        assert_eq!(config["entry"]["sha256"], "bbbb");
        assert_eq!(config["genre"], "puzzle");
        assert_eq!(config["stack"]["profile"], "lua-love");
        assert_eq!(config["stack"]["mode"], "single");
        assert_eq!(b.selected.as_ref(), Some(&config));
    }

    #[test]
    fn state_round_trips_through_json() {
        let mut b = browser();
        b.filters.genre = Some("puzzle".to_string());
        b.cursor = 1;
        let _ = b
            .select("merge-physics-minigame", None, &["2d".to_string()])
            .expect("select");
        let state = b.state_json();
        let text = serde_json::to_string(&state).expect("serialise");
        let mut b2 = browser();
        b2.restore_state(&serde_json::from_str(&text).expect("parse"))
            .expect("restore");
        assert_eq!(b2.state_json(), state);
        assert_eq!(b2.visible().len(), 1);
    }

    #[test]
    fn twin_run_config_bytes_are_identical() {
        let run = || {
            let mut b = browser();
            let config = b
                .select(
                    "bounded-calendar-life-sim-skeleton",
                    Some("python-js-web"),
                    &["2d".to_string()],
                )
                .expect("select");
            serde_json::to_string(&config).expect("serialise")
        };
        assert_eq!(run(), run());
    }

    // ---- adversarial ----

    #[test]
    fn empty_catalogue_loads_and_selects_nothing() {
        let manifest = r#"{"format": "boudoir-catalogue/1", "version": 1, "entries": []}"#;
        let facets = r#"{"format": "ardor-catalogue-facets/1", "version": 1,
                         "stack_profiles": [], "facets": []}"#;
        let mut b = Browser::new(Catalogue::load(manifest, facets).expect("load"));
        assert!(b.visible().is_empty());
        let err = b
            .select("anything", None, &["2d".to_string()])
            .expect_err("no facet");
        assert!(err.starts_with("CAT-SELECT-NOFACET"), "{err}");
    }

    #[test]
    fn filter_with_no_matches_is_empty_not_an_error() {
        let mut b = browser();
        b.filters.genre = Some("shmup".to_string());
        assert!(b.visible().is_empty());
        b.filters.animation = Some("3d".to_string());
        assert!(b.visible().is_empty());
    }

    #[test]
    fn hybrid_stack_mislabelled_single_is_refused_at_load() {
        let bad = FACETS.replace("\"mode\": \"hybrid\"", "\"mode\": \"single\"");
        let err = Catalogue::load(MANIFEST, &bad).expect_err("mislabelled hybrid");
        assert!(err.starts_with("CAT-STACK-MODE"), "{err}");
        // And the mirror image: one language labelled hybrid.
        let bad2 = FACETS.replace("\"mode\": \"single\"", "\"mode\": \"hybrid\"");
        let err = Catalogue::load(MANIFEST, &bad2).expect_err("mislabelled single");
        assert!(err.starts_with("CAT-STACK-MODE"), "{err}");
    }

    #[test]
    fn incompatible_stack_and_category_pairs_refuse() {
        let mut b = browser();
        // Bound entry composed against a different profile.
        let err = b
            .select(
                "merge-physics-minigame",
                Some("python-js-web"),
                &["2d".to_string()],
            )
            .expect_err("bound stack");
        assert!(err.starts_with("CAT-SELECT-STACK"), "{err}");
        // Category the entry does not serve.
        let err = b
            .select("merge-physics-minigame", None, &["3d".to_string()])
            .expect_err("entry category");
        assert!(err.starts_with("CAT-SELECT-CATEGORY"), "{err}");
        // Category the entry serves but its stack cannot
        // carry: the minigame facet serves live2d, lua-love
        // does not carry it.
        let err = b
            .select("merge-physics-minigame", None, &["live2d".to_string()])
            .expect_err("stack category");
        assert!(err.starts_with("CAT-SELECT-CATEGORY"), "{err}");
        assert!(err.contains("cannot carry"), "{err}");
        // Stack-agnostic entry with no profile named.
        let err = b
            .select(
                "bounded-calendar-life-sim-skeleton",
                None,
                &["2d".to_string()],
            )
            .expect_err("no stack");
        assert!(err.starts_with("CAT-SELECT-NOSTACK"), "{err}");
        assert!(b.selected.is_none(), "refusals never leave a selection");
    }

    #[test]
    fn facet_for_a_missing_entry_is_pending_and_unselectable() {
        let mut b = browser();
        let lines = b.detail_lines("hypnosis-corruption-sidescroller-pipeline");
        assert!(
            lines
                .iter()
                .any(|l| l.contains("not present in this catalogue")),
            "{lines:?}"
        );
        let err = b
            .select(
                "hypnosis-corruption-sidescroller-pipeline",
                None,
                &["pixel".to_string()],
            )
            .expect_err("pending entry");
        assert!(err.starts_with("CAT-SELECT-PENDING"), "{err}");
    }

    #[test]
    fn unknown_animation_category_is_refused_at_load() {
        let bad = FACETS.replace("\"animation\": [\"2d\"]", "\"animation\": [\"hologram\"]");
        let err = Catalogue::load(MANIFEST, &bad).expect_err("bad category");
        assert!(err.starts_with("CAT-ANIM"), "{err}");
    }
}
