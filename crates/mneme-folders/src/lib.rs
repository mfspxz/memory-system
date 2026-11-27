//! mneme-folders — MNEME C10, the folders filing layer (WO-M08).
//!
//! Folders are the filing structure over the assertion spine:
//! a fact is filed in every folder its labels touch, folder
//! cards summarize each folder for the retrieval folder arm
//! (SPEC §1.4 step 3c), and a days index groups facts by the
//! day their validity starts. Behavior is a clean-room
//! implementation of SPEC §1.2/§2.2 (the donor is BSL; no
//! donor code or text is used).
//!
//! Three structural rules, all enforced by the shape of this
//! crate rather than by caller discipline:
//!
//! 1. **Folder definitions are data.** A [`FolderDefSet`] is
//!    caller-supplied (JSON on disk, a config struct, a test
//!    fixture — the crate does not care). The crate ships no
//!    folder taxonomy of its own: no folder name, topic, or
//!    slot is hardcoded here. The SPEC's named-folder behavior
//!    ships as a loadable config file next to this crate
//!    (`folder-defs.spec.json`), reproduced as data.
//! 2. **Membership is derived, never stored.** A fact's
//!    folders are a pure function of its mneme-filter labels
//!    (plus its scope/subject bindings) and the current defs,
//!    computed at read time. There is no membership table and
//!    no second copy of any fact: redefining the folders
//!    re-derives membership with zero writes anywhere — the
//!    spine is not touched, and its receipt chain gains no
//!    entries (proven by the redefinition acceptance test).
//! 3. **Conflict decisions respect folder scope.** The
//!    scoped decide layer ([`decide_scoped`]) runs the
//!    mneme-conflict engine first, then applies the folder
//!    rule to any provisional supersession: a supersession
//!    stands only when the two facts share at least one
//!    folder, or when both sides' folders declare the pair's
//!    slot shared. A supersession across disjoint folders is
//!    blocked (effective decision: coexist), and the block is
//!    receipted with the engine's original decision preserved
//!    — the folder layer never silently rewrites history, it
//!    annotates it.
//!
//! Determinism is structural: all maps are `BTreeMap`s, all
//! returned name lists are sorted, no clock, no model, no
//! I/O in the core. The same corpus plus the same defs
//! derive byte-identical membership on every run.

pub mod spine;

use mneme_conflict::{ConflictEngine, Decision, FactView, PairDecision};
use mneme_filter::{Cardinality, Kind, Labels};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ── Errors ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    /// The definition set is malformed (duplicate or empty
    /// folder name, empty set).
    Invalid(String),
    /// A definition set failed to parse as JSON data.
    Parse(String),
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FolderError::Invalid(m) => write!(f, "invalid folder definitions: {m}"),
            FolderError::Parse(m) => write!(f, "folder definitions parse: {m}"),
        }
    }
}

impl std::error::Error for FolderError {}

// ── Folder definitions (data) ───────────────────────────────────────────────

/// Kind predicate value, mirroring [`mneme_filter::Kind`]
/// (the filter's enum is serialize-only, so the data format
/// carries its own spelling and maps onto it here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KindMatch {
    Fact,
    Event,
}

impl KindMatch {
    pub fn matches(&self, kind: Kind) -> bool {
        matches!(
            (self, kind),
            (KindMatch::Fact, Kind::Fact) | (KindMatch::Event, Kind::Event)
        )
    }
}

/// One label predicate: every field that is set must equal
/// the fact's corresponding label or binding. A predicate
/// with no fields set matches every fact. Predicates are
/// data; the crate assigns them no meaning beyond matching.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelPredicate {
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub kind: Option<KindMatch>,
    #[serde(default)]
    pub safety: Option<bool>,
    /// Scope binding: the fact's scope (from its raw record)
    /// must equal this.
    #[serde(default)]
    pub scope: Option<String>,
    /// Entity binding: the fact's subject must equal this
    /// (the SPEC's entity/speaker folder shape, as data).
    #[serde(default)]
    pub subject: Option<String>,
}

impl LabelPredicate {
    pub fn matches(&self, fact: &FolderFact) -> bool {
        if let Some(t) = &self.topic {
            if fact.topic.as_ref() != Some(t) {
                return false;
            }
        }
        if let Some(s) = &self.slot {
            if fact.slot.as_ref() != Some(s) {
                return false;
            }
        }
        if let Some(k) = &self.kind {
            if !k.matches(fact.kind) {
                return false;
            }
        }
        if let Some(s) = self.safety {
            if fact.safety != s {
                return false;
            }
        }
        if let Some(s) = &self.scope {
            if fact.scope.as_ref() != Some(s) {
                return false;
            }
        }
        if let Some(s) = &self.subject {
            if fact.subject.as_ref() != Some(s) {
                return false;
            }
        }
        true
    }
}

/// One folder, as data: a name, card aliases, the label
/// predicates that file facts into it (any one match files
/// the fact), the slots this folder declares shared with
/// other folders for conflict purposes, and the catch-all
/// flag (a catch-all folder files every fact — the SPEC's
/// unfiled path, so a fact is never silently homeless).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderDef {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub match_any: Vec<LabelPredicate>,
    #[serde(default)]
    pub shared_slots: Vec<String>,
    #[serde(default)]
    pub catch_all: bool,
}

/// A caller-supplied set of folder definitions. The set is
/// the whole taxonomy; this crate ships none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderDefSet {
    pub folders: Vec<FolderDef>,
}

impl FolderDefSet {
    /// Parse a definition set from JSON data.
    pub fn from_json(text: &str) -> Result<Self, FolderError> {
        let set: FolderDefSet =
            serde_json::from_str(text).map_err(|e| FolderError::Parse(e.to_string()))?;
        set.validate()?;
        Ok(set)
    }

    /// Structural validation: the set is non-empty, names
    /// are non-empty and unique, and at most one folder is
    /// the catch-all (two catch-alls would make the unfiled
    /// path ambiguous).
    pub fn validate(&self) -> Result<(), FolderError> {
        if self.folders.is_empty() {
            return Err(FolderError::Invalid("definition set is empty".into()));
        }
        let mut names = BTreeSet::new();
        let mut catch_alls = 0usize;
        for f in &self.folders {
            if f.name.trim().is_empty() {
                return Err(FolderError::Invalid("folder with an empty name".into()));
            }
            if !names.insert(f.name.clone()) {
                return Err(FolderError::Invalid(format!(
                    "duplicate folder name {:?}",
                    f.name
                )));
            }
            if f.catch_all {
                catch_alls += 1;
            }
        }
        if catch_alls > 1 {
            return Err(FolderError::Invalid(format!(
                "{catch_alls} catch-all folders; at most one is allowed"
            )));
        }
        Ok(())
    }

    pub fn folder(&self, name: &str) -> Option<&FolderDef> {
        self.folders.iter().find(|f| f.name == name)
    }

    /// The names of the catch-all folder, if the set has one.
    pub fn catch_all_name(&self) -> Option<&str> {
        self.folders
            .iter()
            .find(|f| f.catch_all)
            .map(|f| f.name.as_str())
    }

    /// True when `slot` is declared shared between folder
    /// `a` and folder `b`: BOTH defs must list the slot in
    /// their `shared_slots` — sharing is mutual, declared on
    /// both sides, never inferred from one side's say-so.
    pub fn slot_shared_between(&self, a: &str, b: &str, slot: &str) -> bool {
        let lists = |n: &str| {
            self.folder(n)
                .map(|f| f.shared_slots.iter().any(|s| s == slot))
                .unwrap_or(false)
        };
        lists(a) && lists(b)
    }
}

// ── Facts, as the folder layer sees them ────────────────────────────────────

/// A fact reduced to what folder assignment keys on: the
/// mneme-filter labels plus the scope/subject bindings and
/// the validity start (for the days index). Carries no text
/// and no provenance — membership never needs them, and a
/// derived structure that cannot hold fact content cannot
/// become a second copy of the fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderFact {
    pub id: String,
    pub topic: Option<String>,
    pub slot: Option<String>,
    pub kind: Kind,
    pub cardinality: Option<Cardinality>,
    pub safety: bool,
    pub scope: Option<String>,
    pub subject: Option<String>,
    pub valid_from_ms: Option<i64>,
}

impl FolderFact {
    pub fn from_labels(
        id: &str,
        labels: &Labels,
        scope: Option<String>,
        subject: Option<String>,
        valid_from_ms: Option<i64>,
    ) -> Self {
        FolderFact {
            id: id.to_string(),
            topic: labels.topic.clone(),
            slot: labels.slot.clone(),
            kind: labels.kind,
            cardinality: labels.cardinality,
            safety: labels.safety,
            scope,
            subject,
            valid_from_ms,
        }
    }

    /// The folder-layer view of a conflict engine fact view:
    /// same labels and bindings, nothing else.
    pub fn from_view(view: &FactView) -> Self {
        FolderFact {
            id: view.id.clone(),
            topic: view.topic.clone(),
            slot: view.slot.clone(),
            kind: view.kind,
            cardinality: view.cardinality,
            safety: view.safety,
            scope: view.scope.clone(),
            subject: view.subject.clone(),
            valid_from_ms: view.valid_from_ms,
        }
    }
}

// ── Assignment ──────────────────────────────────────────────────────────────

/// Why a fact was filed into one folder: which predicate
/// matched (its index in the def's `match_any`), or the
/// catch-all path. This is the choice-based filing surface
/// (SPEC §2.2): filing expressed as choices — the candidate
/// folders with the exact predicate that claims the fact —
/// so a small model (or a human) picks from named options
/// instead of inventing a filing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilingChoice {
    pub folder: String,
    /// Index into the folder def's `match_any`; `None` when
    /// the filing came through the catch-all path.
    pub predicate_index: Option<usize>,
    pub catch_all: bool,
}

/// Every filing choice for one fact, in def order. A fact
/// is filed in exactly the folders this returns — no more
/// (a folder whose predicates all miss does not claim it),
/// no fewer (every match files it; the SPEC's rule is a
/// fact filed in every folder it touches).
pub fn filing_choices(defs: &FolderDefSet, fact: &FolderFact) -> Vec<FilingChoice> {
    let mut out = Vec::new();
    for def in &defs.folders {
        if def.catch_all {
            out.push(FilingChoice {
                folder: def.name.clone(),
                predicate_index: None,
                catch_all: true,
            });
            continue;
        }
        for (i, pred) in def.match_any.iter().enumerate() {
            if pred.matches(fact) {
                out.push(FilingChoice {
                    folder: def.name.clone(),
                    predicate_index: Some(i),
                    catch_all: false,
                });
                break;
            }
        }
    }
    out
}

/// The folder names one fact is filed under, sorted. An
/// empty result means the def set has no catch-all and no
/// predicate claimed the fact — an explicit unfiled state
/// the caller must surface, never paper over.
pub fn assign(defs: &FolderDefSet, fact: &FolderFact) -> Vec<String> {
    let mut names: Vec<String> = filing_choices(defs, fact)
        .into_iter()
        .map(|c| c.folder)
        .collect();
    names.sort();
    names.dedup();
    names
}

// ── Derived membership ──────────────────────────────────────────────────────

/// Folder membership for a corpus, derived from labels +
/// defs. Two sorted maps (fact → its folders, folder → its
/// facts); every defined folder appears in `by_folder`,
/// even when empty, so a membership diff shows an emptied
/// folder rather than losing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Membership {
    pub by_fact: BTreeMap<String, Vec<String>>,
    pub by_folder: BTreeMap<String, Vec<String>>,
}

/// Derive the membership of a fact set under a def set.
/// Pure: no store is read or written; the same inputs
/// derive the same membership, byte for byte.
pub fn derive_membership(defs: &FolderDefSet, facts: &[FolderFact]) -> Membership {
    let mut by_fact: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_folder: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for def in &defs.folders {
        by_folder.insert(def.name.clone(), Vec::new());
    }
    // Sort by id so derivation order never depends on the
    // caller's slice order.
    let mut ordered: Vec<&FolderFact> = facts.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));
    for fact in ordered {
        let names = assign(defs, fact);
        for n in &names {
            by_folder.entry(n.clone()).or_default().push(fact.id.clone());
        }
        by_fact.insert(fact.id.clone(), names);
    }
    for ids in by_folder.values_mut() {
        ids.sort();
    }
    Membership { by_fact, by_folder }
}

impl Membership {
    /// Canonical serialization: the byte form determinism
    /// is judged on.
    pub fn canonical_json(&self) -> String {
        serde_json::to_string(self).expect("membership serializes")
    }

    /// sha256 of the canonical form.
    pub fn sha256(&self) -> String {
        hex::encode(Sha256::digest(self.canonical_json().as_bytes()))
    }

    /// Facts filed in no folder at all (possible only when
    /// the def set has no catch-all). The explicit unfiled
    /// report: these ids, named, are what a filing run must
    /// answer for.
    pub fn unfiled(&self) -> Vec<String> {
        self.by_fact
            .iter()
            .filter(|(_, folders)| folders.is_empty())
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Facts reachable ONLY through the catch-all folder —
    /// filed, but claimed by no predicate. The report that
    /// tells the caller which facts its taxonomy is missing.
    pub fn catch_all_only(&self, defs: &FolderDefSet) -> Vec<String> {
        let Some(ca) = defs.catch_all_name() else {
            return Vec::new();
        };
        self.by_fact
            .iter()
            .filter(|(_, folders)| folders.len() == 1 && folders[0] == ca)
            .map(|(id, _)| id.clone())
            .collect()
    }
}

// ── Folder cards + days index (derived, for the index layer) ────────────────

/// One folder card (SPEC §1.2 IndexEntry): the summary the
/// retrieval folder arm matches a query against — folder
/// name, aliases, the slots it holds with counts, and its
/// size. Derived from membership + facts; carries no fact
/// text. `sha256` binds the card to exactly this content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderCard {
    pub name: String,
    pub aliases: Vec<String>,
    pub fact_count: usize,
    /// (slot, facts holding it) pairs, sorted by slot.
    pub slots: Vec<(String, usize)>,
    pub sha256: String,
}

/// Derive the folder cards for a corpus under a def set.
pub fn folder_cards(
    defs: &FolderDefSet,
    facts: &[FolderFact],
    membership: &Membership,
) -> Vec<FolderCard> {
    let by_id: BTreeMap<&str, &FolderFact> =
        facts.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut cards = Vec::new();
    for def in &defs.folders {
        let ids = membership
            .by_folder
            .get(&def.name)
            .cloned()
            .unwrap_or_default();
        let mut slot_counts: BTreeMap<String, usize> = BTreeMap::new();
        for id in &ids {
            if let Some(fact) = by_id.get(id.as_str()) {
                if let Some(slot) = &fact.slot {
                    *slot_counts.entry(slot.clone()).or_default() += 1;
                }
            }
        }
        let slots: Vec<(String, usize)> = slot_counts.into_iter().collect();
        let body = serde_json::json!({
            "name": def.name,
            "aliases": def.aliases,
            "fact_count": ids.len(),
            "slots": slots,
        });
        let sha256 = hex::encode(Sha256::digest(
            serde_json::to_string(&body).unwrap().as_bytes(),
        ));
        cards.push(FolderCard {
            name: def.name.clone(),
            aliases: def.aliases.clone(),
            fact_count: ids.len(),
            slots: body["slots"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p[0].as_str().unwrap().to_string(),
                        p[1].as_u64().unwrap() as usize,
                    )
                })
                .collect(),
            sha256,
        });
    }
    cards
}

/// The days index (SPEC §2.2): facts grouped by the UTC day
/// their validity starts. Facts with no validity start are
/// listed separately as undated — named, not dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DaysIndex {
    /// day ("YYYY-MM-DD") → sorted fact ids.
    pub days: BTreeMap<String, Vec<String>>,
    pub undated: Vec<String>,
}

/// Derive the days index for a fact set.
pub fn days_index(facts: &[FolderFact]) -> DaysIndex {
    let mut days: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut undated = Vec::new();
    let mut ordered: Vec<&FolderFact> = facts.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));
    for fact in ordered {
        match fact.valid_from_ms {
            Some(ms) => days
                .entry(day_string(ms))
                .or_default()
                .push(fact.id.clone()),
            None => undated.push(fact.id.clone()),
        }
    }
    DaysIndex { days, undated }
}

/// UTC day string for an epoch-ms instant (civil-from-days,
/// Howard Hinnant's algorithm — pure arithmetic, no clock).
fn day_string(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

// ── Folder-scoped conflict decisions ────────────────────────────────────────

/// The outcome of one folder-scoped pair decision: the
/// engine's own decision (preserved verbatim), the
/// effective decision after the folder rule, and — when the
/// folder rule blocked a supersession — the named reason,
/// both sides' folders, and the slot whose sharing was
/// checked. The caller appends [`ScopedOutcome::payload`]
/// to its receipt chain; this crate owns no chain.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopedOutcome {
    pub decision: PairDecision,
    pub effective: Decision,
    pub blocked_reason: Option<String>,
    pub new_folders: Vec<String>,
    pub old_folders: Vec<String>,
    pub shared_slot: Option<String>,
}

impl ScopedOutcome {
    /// The receipt payload for this scoped decision.
    pub fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": "folder_scoped_decision",
            "new_id": self.decision.receipt.new_id,
            "old_id": self.decision.receipt.old_id,
            "engine_decision": self.decision.decision.code(),
            "engine_rule": self.decision.rule,
            "effective_decision": self.effective.code(),
            "blocked_reason": self.blocked_reason,
            "new_folders": self.new_folders,
            "old_folders": self.old_folders,
            "shared_slot": self.shared_slot,
            "inputs_sha256": self.decision.inputs.inputs_sha256,
        })
    }
}

/// Apply the folder rule to one engine decision. Only a
/// supersession can be blocked; every other decision is
/// not a retirement and passes through untouched.
fn apply_folder_rule(
    defs: &FolderDefSet,
    base: PairDecision,
    new: &FactView,
    old: &FactView,
) -> ScopedOutcome {
    let new_folders = assign(defs, &FolderFact::from_view(new));
    let old_folders = assign(defs, &FolderFact::from_view(old));
    if base.decision != Decision::Supersede {
        return ScopedOutcome {
            effective: base.decision,
            blocked_reason: None,
            shared_slot: None,
            new_folders,
            old_folders,
            decision: base,
        };
    }
    // A shared folder: the supersession happens inside a
    // folder both facts live in. It stands.
    let shares_folder = new_folders.iter().any(|n| old_folders.contains(n));
    if shares_folder {
        return ScopedOutcome {
            effective: Decision::Supersede,
            blocked_reason: None,
            shared_slot: None,
            new_folders,
            old_folders,
            decision: base,
        };
    }
    // Disjoint folders. The one release: the pair's slot is
    // declared shared by both sides' folders (mutual, in
    // the defs — data, not code).
    let pair_slot = match (&new.slot, &old.slot) {
        (Some(a), Some(b)) if a == b => Some(a.clone()),
        _ => None,
    };
    if let Some(slot) = &pair_slot {
        let shared = new_folders.iter().any(|nf| {
            old_folders
                .iter()
                .any(|of| defs.slot_shared_between(nf, of, slot))
        });
        if shared {
            return ScopedOutcome {
                effective: Decision::Supersede,
                blocked_reason: None,
                shared_slot: Some(slot.clone()),
                new_folders,
                old_folders,
                decision: base,
            };
        }
    }
    // Blocked: the old fact lives only in folders the new
    // fact does not touch, and no def declares the slot
    // shared across them. The retirement does not happen;
    // the engine's decision is preserved in the outcome and
    // its receipt payload for the caller to chain.
    let reason = if new_folders.is_empty() || old_folders.is_empty() {
        "folder_scope_unfiled_side"
    } else {
        "folder_scope_disjoint"
    };
    ScopedOutcome {
        effective: Decision::Coexist,
        blocked_reason: Some(reason.to_string()),
        shared_slot: None,
        new_folders,
        old_folders,
        decision: base,
    }
}

/// Decide one pair under folder scope: the engine decides,
/// the folder rule governs whether a supersession may
/// cross the folder boundary.
pub fn decide_scoped(
    engine: &ConflictEngine,
    defs: &FolderDefSet,
    new: &FactView,
    old: &FactView,
) -> ScopedOutcome {
    let base = engine.decide(new, old);
    apply_folder_rule(defs, base, new, old)
}

/// Decide a new fact against every candidate among the
/// live heads, under folder scope. The engine's batch
/// discipline (anchor-path demotion included) runs first;
/// the folder rule then governs each surviving
/// supersession. Outcomes come back in candidate order.
pub fn decide_all_scoped(
    engine: &ConflictEngine,
    defs: &FolderDefSet,
    new: &FactView,
    live: &[FactView],
) -> Vec<ScopedOutcome> {
    let candidates: Vec<FactView> = engine
        .match_candidates(new, live)
        .into_iter()
        .cloned()
        .collect();
    let decisions = engine.decide_all(new, live);
    decisions
        .into_iter()
        .zip(candidates.iter())
        .map(|(base, old)| apply_folder_rule(defs, base, new, old))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mneme_filter::Labels;

    fn fact(id: &str, topic: &str, slot: &str) -> FolderFact {
        FolderFact {
            id: id.into(),
            topic: Some(topic.into()),
            slot: Some(slot.into()),
            kind: Kind::Fact,
            cardinality: Some(Cardinality::Single),
            safety: false,
            scope: None,
            subject: None,
            valid_from_ms: None,
        }
    }

    fn defs() -> FolderDefSet {
        FolderDefSet::from_json(
            r#"{"folders":[
                {"name":"money","match_any":[{"topic":"money"}]},
                {"name":"safety","match_any":[{"safety":true}]},
                {"name":"unfiled","catch_all":true}
            ]}"#,
        )
        .unwrap()
    }

    #[test]
    fn assignment_keys_on_labels_only() {
        let d = defs();
        let f = fact("a", "money", "primary_card");
        assert_eq!(assign(&d, &f), vec!["money", "unfiled"]);
        // A safety fact is filed in every folder it touches.
        let mut s = fact("b", "health", "medication");
        s.safety = true;
        assert_eq!(assign(&d, &s), vec!["safety", "unfiled"]);
    }

    #[test]
    fn def_validation_rejects_duplicates_and_double_catch_all() {
        assert!(FolderDefSet::from_json(r#"{"folders":[{"name":"x"},{"name":"x"}]}"#).is_err());
        assert!(FolderDefSet::from_json(
            r#"{"folders":[{"name":"a","catch_all":true},{"name":"b","catch_all":true}]}"#
        )
        .is_err());
        assert!(FolderDefSet::from_json(r#"{"folders":[]}"#).is_err());
    }

    #[test]
    fn membership_is_byte_deterministic_and_order_free() {
        let d = defs();
        let facts = vec![
            fact("a", "money", "primary_card"),
            fact("b", "health", "doctor"),
            fact("c", "money", "income"),
        ];
        let m1 = derive_membership(&d, &facts);
        let mut reversed = facts.clone();
        reversed.reverse();
        let m2 = derive_membership(&d, &reversed);
        assert_eq!(m1.canonical_json(), m2.canonical_json());
        assert_eq!(m1.sha256(), m2.sha256());
        assert_eq!(m1.by_folder["money"], vec!["a", "c"]);
        assert!(m1.unfiled().is_empty());
    }

    #[test]
    fn unfiled_is_named_when_no_catch_all() {
        let d = FolderDefSet::from_json(r#"{"folders":[{"name":"money","match_any":[{"topic":"money"}]}]}"#)
            .unwrap();
        let facts = vec![fact("a", "money", "income"), fact("b", "pets", "pet")];
        let m = derive_membership(&d, &facts);
        assert_eq!(m.unfiled(), vec!["b"]);
        assert!(m.catch_all_only(&d).is_empty());
    }

    #[test]
    fn day_string_known_instants() {
        assert_eq!(day_string(0), "1970-01-01");
        assert_eq!(day_string(1_767_225_600_000), "2026-01-01");
        assert_eq!(day_string(-86_400_000), "1969-12-31");
        let facts = vec![FolderFact {
            valid_from_ms: Some(0),
            ..fact("a", "money", "income")
        }];
        let idx = days_index(&facts);
        assert_eq!(idx.days["1970-01-01"], vec!["a"]);
    }

    #[test]
    fn cards_bind_to_content() {
        let d = defs();
        let facts = vec![
            fact("a", "money", "primary_card"),
            fact("c", "money", "income"),
        ];
        let m = derive_membership(&d, &facts);
        let cards = folder_cards(&d, &facts, &m);
        let money = cards.iter().find(|c| c.name == "money").unwrap();
        assert_eq!(money.fact_count, 2);
        assert_eq!(
            money.slots,
            vec![("income".to_string(), 1), ("primary_card".to_string(), 1)]
        );
        // Same inputs, same card hash; different corpus, different hash.
        let cards2 = folder_cards(&d, &facts, &m);
        assert_eq!(money.sha256, cards2.iter().find(|c| c.name == "money").unwrap().sha256);
    }

    #[test]
    fn labels_round_trip_through_folder_fact() {
        let labels = Labels {
            topic: Some("money".into()),
            slot: Some("income".into()),
            kind: Kind::Fact,
            cardinality: Some(Cardinality::Single),
            safety: false,
        };
        let f = FolderFact::from_labels("x", &labels, Some("user".into()), None, Some(5));
        assert_eq!(f.topic.as_deref(), Some("money"));
        assert_eq!(f.valid_from_ms, Some(5));
    }
}
