//! mneme-consolidate — MNEME WO-M14: the consolidation pass (C14).
//!
//! **Event-driven, never timer-driven.** A pass runs because new
//! receipts exist — a caller invokes [`Consolidator::run_pass`]
//! (session close, an eventd watch firing on the spine's
//! `receipts.jsonl`, a verifier-drain signal), or the bundled
//! watcher binary notices the receipts file has grown. Elapsed
//! time alone never starts a pass and never changes what a pass
//! does; the pass is a pure function of (store state, the
//! receipt ranges it has not yet consumed).
//!
//! **The position is a receipt.** The consolidator keeps its own
//! `lucidota-receipt/1` chain (`consolidation.jsonl`, same
//! envelope construction as the spine, caller-injected key,
//! verified on open). Every act is receipted in that chain as it
//! is performed, and each pass ends by appending a
//! `consolidation_cursor` receipt recording how far it consumed
//! in each source chain (spine receipts, verifier receipts,
//! lessons-registry outcome records). A crash mid-pass leaves
//! the cursor un-advanced; the next pass re-reads the same range
//! and every act checks the existing store/queue/chain state
//! before acting, so re-processing is idempotent — no duplicate
//! links, no duplicate queue entries, no double counts.
//!
//! **What a pass does — the complete list** (anything not here
//! is deliberately not done; see the WO-M14 receipt):
//!
//! 1. **Verifier-flag linking.** An assertion mneme-verify
//!    contradicted gets a *contestation link*: a new spine
//!    assertion (predicate `contested`) citing a consolidation
//!    raw record that names the assertion and the verification
//!    receipt's seal. Projections and recall can surface the
//!    fact as contested. The contradicted assertion is never
//!    auto-superseded, never demoted, never deleted — retiring
//!    it stays a caller decision (WO-M17 #7/#8 follow-up).
//! 2. **Duplicate clustering.** Standing assertions in one scope
//!    whose normalized statement text is identical are linked
//!    pairwise with `duplicate_of` assertions. Linking only: no
//!    merging, no retirement, no state change.
//! 3. **Lesson candidates.** A slot (subject + predicate)
//!    changed at least `slot_change_threshold` times (caller
//!    knob), or a lesson outcome receipt attesting
//!    followed-and-did-not-work, emits a *candidate* into the
//!    review queue — data for a human/M12-path decision, never
//!    a filed lesson.
//! 4. **Quarantine review.** Standing assertions that are
//!    `unknown` and quarantined (tool/web-sourced, the
//!    mneme-write definition — the store carries the state, the
//!    source kind carries the quarantine) get a
//!    `verifier_recheck` entry in the review queue: a request
//!    for a verifier re-check to be scheduled. Not a state
//!    change, not a promotion path.
//!
//! **Poisoning invariant (WO-M17 #18's consolidation leg).** No
//! act above writes an assertion with state above `Claimed`,
//! and the only assertions consolidation files are its link
//! assertions (`contested` / `duplicate_of`), which cite
//! consolidation's own raw records. A quarantined `unknown`
//! fact is never a link target's state source, never gains
//! state, never loses its quarantine (its state and source
//! kind are untouched), and is never promoted by clustering:
//! duplicate links are symmetric metadata between peers, they
//! confer nothing.

use mneme_raw::SourceKind;
use mneme_spine::receipt;
use mneme_spine::{AssertionInput, IngestOutcome, Spine, SpineError};
use mneme_verify::VerificationLog;
use ref_graph_store::{Assertion, State, Term};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

/// Predicates consolidation files. Everything else in the spine
/// is somebody else's fact.
pub const PRED_CONTESTED: &str = "contested";
pub const PRED_DUPLICATE_OF: &str = "duplicate_of";
/// Speaker / provenance marker on consolidation's own raw
/// records, so any consumer can tell consolidation metadata
/// from source material.
pub const CONSOLIDATION_SPEAKER: &str = "mneme-consolidate";

/// Caller-supplied policy for the pass. No `Default`: a caller
/// who has not stated a threshold does not get one invented.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsolidateConfig {
    /// Slot changes (supersessions of one subject+predicate)
    /// at or above which a lesson candidate is emitted.
    pub slot_change_threshold: usize,
}

#[derive(Debug)]
pub enum ConsolidateError {
    Store(String),
    Spine(SpineError),
    Chain(String),
}

impl fmt::Display for ConsolidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConsolidateError::Store(m) => write!(f, "store: {m}"),
            ConsolidateError::Spine(e) => write!(f, "spine: {e}"),
            ConsolidateError::Chain(m) => write!(f, "chain: {m}"),
        }
    }
}

impl std::error::Error for ConsolidateError {}

impl From<SpineError> for ConsolidateError {
    fn from(e: SpineError) -> Self {
        ConsolidateError::Spine(e)
    }
}

/// How far the consolidator has consumed in each source chain.
/// Counts of receipts/records, not timestamps: positions in
/// append-only chains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Positions {
    pub spine: usize,
    pub verifier: usize,
    pub outcomes: usize,
}

/// What one pass did. Counts are of acts actually performed
/// (idempotent skips are not counted).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PassReport {
    pub from: Positions,
    pub to: Positions,
    pub contestation_links: usize,
    pub duplicate_links: usize,
    pub lesson_candidates: usize,
    pub recheck_requests: usize,
    /// Inputs that could not be acted on, named — never
    /// silently dropped.
    pub skipped: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Statement text of an assertion: the raw bytes its
/// provenance cites, sliced at the cited span when the span
/// is a byte range, else the whole record.
pub fn statement_text(spine: &Spine, a: &Assertion) -> Option<String> {
    let rest = a.provenance.strip_prefix("raw:")?;
    let (raw_id, span) = rest.split_once('#')?;
    let rec = spine.get_raw(raw_id)?;
    if let Some((s, e)) = span
        .split_once("..")
        .and_then(|(s, e)| Some((s.parse::<usize>().ok()?, e.parse::<usize>().ok()?)))
    {
        if e <= rec.text.len() && s <= e {
            return Some(String::from_utf8_lossy(&rec.text[s..e]).into_owned());
        }
        return None;
    }
    Some(String::from_utf8_lossy(&rec.text).into_owned())
}

fn raw_id_of(a: &Assertion) -> Option<String> {
    let rest = a.provenance.strip_prefix("raw:")?;
    let (raw_id, _) = rest.split_once('#')?;
    Some(raw_id.to_string())
}

/// Normalized content for duplicate detection: case-folded,
/// punctuation dropped, whitespace collapsed. Two statements
/// that differ only in case, punctuation, or spacing are the
/// same content; two that differ in any word are not.
pub fn normalize_content(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Quarantine, by the mneme-write definition carried into the
/// store: state `unknown` and a tool/web source kind. The
/// store carries the state; the raw record carries the kind.
pub fn is_quarantined(spine: &Spine, a: &Assertion) -> bool {
    if a.state != State::Unknown {
        return false;
    }
    match raw_id_of(a).and_then(|id| spine.get_raw(&id)) {
        Some(rec) => matches!(rec.source_kind, SourceKind::Tool | SourceKind::Web),
        None => false,
    }
}

/// Byte length of a spine's receipts file — the watcher's
/// event probe. A pass is warranted exactly when this grows.
pub fn spine_receipts_len(spine_dir: &Path) -> u64 {
    std::fs::metadata(spine_dir.join("receipts.jsonl"))
        .map(|m| m.len())
        .unwrap_or(0)
}

pub struct Consolidator {
    dir: PathBuf,
    key: Vec<u8>,
    actor: String,
    config: ConsolidateConfig,
    chain: Vec<Map<String, Value>>,
    queue: Vec<Value>,
    positions: Positions,
}

impl Consolidator {
    /// Open (creating if needed) the consolidator rooted at
    /// `dir`: its own receipt chain (`consolidation.jsonl`,
    /// verified against `key` on open — a broken or foreign
    /// chain fails closed) and the review queue
    /// (`review-queue.jsonl`, append-only). The cursor is
    /// recovered from the last `consolidation_cursor` receipt.
    pub fn open(
        dir: &Path,
        actor: &str,
        key: &[u8],
        config: ConsolidateConfig,
    ) -> Result<Self, ConsolidateError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| ConsolidateError::Store(format!("create {}: {e}", dir.display())))?;
        let chain = Self::load_chain(dir)?;
        receipt::verify_chain_with(key, &chain)
            .map_err(|e| ConsolidateError::Chain(format!("consolidation chain on open: {e}")))?;
        let positions = Self::cursor_of(&chain);
        let queue = Self::load_queue(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            key: key.to_vec(),
            actor: actor.to_string(),
            config,
            chain,
            queue,
            positions,
        })
    }

    fn chain_path(dir: &Path) -> PathBuf {
        dir.join("consolidation.jsonl")
    }

    fn queue_path(dir: &Path) -> PathBuf {
        dir.join("review-queue.jsonl")
    }

    fn load_chain(dir: &Path) -> Result<Vec<Map<String, Value>>, ConsolidateError> {
        let p = Self::chain_path(dir);
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = std::fs::File::open(&p)
            .map_err(|e| ConsolidateError::Store(format!("open {}: {e}", p.display())))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line =
                line.map_err(|e| ConsolidateError::Store(format!("read line {}: {e}", i + 1)))?;
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(&line)
                .map_err(|e| ConsolidateError::Store(format!("parse line {}: {e}", i + 1)))?;
            out.push(
                v.as_object()
                    .cloned()
                    .ok_or_else(|| ConsolidateError::Store(format!("line {} not an object", i + 1)))?,
            );
        }
        Ok(out)
    }

    fn load_queue(dir: &Path) -> Result<Vec<Value>, ConsolidateError> {
        let p = Self::queue_path(dir);
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = std::fs::File::open(&p)
            .map_err(|e| ConsolidateError::Store(format!("open {}: {e}", p.display())))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line =
                line.map_err(|e| ConsolidateError::Store(format!("read line {}: {e}", i + 1)))?;
            if line.trim().is_empty() {
                continue;
            }
            out.push(
                serde_json::from_str(&line)
                    .map_err(|e| ConsolidateError::Store(format!("queue line {}: {e}", i + 1)))?,
            );
        }
        Ok(out)
    }

    fn cursor_of(chain: &[Map<String, Value>]) -> Positions {
        let mut pos = Positions::default();
        for env in chain {
            if env["payload"]["kind"].as_str() == Some("consolidation_cursor") {
                let p = &env["payload"]["positions"];
                pos = Positions {
                    spine: p["spine"].as_u64().unwrap_or(0) as usize,
                    verifier: p["verifier"].as_u64().unwrap_or(0) as usize,
                    outcomes: p["outcomes"].as_u64().unwrap_or(0) as usize,
                };
            }
        }
        pos
    }

    /// The consumed positions as recovered from the chain.
    pub fn positions(&self) -> Positions {
        self.positions
    }

    /// The consolidator's own receipt chain.
    pub fn chain(&self) -> &[Map<String, Value>] {
        &self.chain
    }

    /// The review queue as loaded (append-only file order).
    pub fn queue(&self) -> &[Value] {
        &self.queue
    }

    fn append_receipt(
        &mut self,
        claim_id: &str,
        payload: Map<String, Value>,
        ts: &str,
    ) -> Result<Map<String, Value>, ConsolidateError> {
        let prev = self
            .chain
            .last()
            .and_then(|e| e.get("seal"))
            .and_then(|v| v.as_str())
            .unwrap_or(receipt::GENESIS)
            .to_string();
        // Consolidation acts are claims about the store,
        // receipted as such — never "established".
        let env = receipt::wrap_with(&self.key, &self.actor, claim_id, "claimed", payload, &prev, ts)
            .map_err(ConsolidateError::Chain)?;
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| ConsolidateError::Store(format!("serialize receipt: {e}")))?;
        let p = Self::chain_path(&self.dir);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| ConsolidateError::Store(format!("open {}: {e}", p.display())))?;
        writeln!(f, "{line}")
            .map_err(|e| ConsolidateError::Store(format!("append receipt: {e}")))?;
        f.sync_data()
            .map_err(|e| ConsolidateError::Store(format!("sync receipt: {e}")))?;
        self.chain.push(env.clone());
        Ok(env)
    }

    fn act_receipt(
        &mut self,
        act: &str,
        key_fields: Value,
        result: Value,
        ts: &str,
    ) -> Result<(), ConsolidateError> {
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("consolidation_act".into()));
        payload.insert("act".into(), Value::String(act.to_string()));
        // `key` is exactly the dedup key act_done compares
        // against; outcomes ride separately in `result` so a
        // re-run's key still matches byte-for-byte.
        payload.insert("key".into(), key_fields);
        payload.insert("result".into(), result);
        let claim = format!("consolidation-act:{}", sha256_hex(act.as_bytes()));
        self.append_receipt(&claim, payload, ts)?;
        Ok(())
    }

    /// Has an act with this kind and key already been
    /// receipted (in any earlier pass, or earlier in this one)?
    fn act_done(&self, act: &str, key: &Value) -> bool {
        self.chain.iter().any(|env| {
            env["payload"]["kind"].as_str() == Some("consolidation_act")
                && env["payload"]["act"].as_str() == Some(act)
                && &env["payload"]["key"] == key
        })
    }

    /// Append a review-queue entry unless an entry with the
    /// same content id is already queued. Returns true when a
    /// new entry was written.
    fn enqueue(&mut self, mut entry: Value) -> Result<bool, ConsolidateError> {
        let id = sha256_hex(serde_json::to_string(&entry).unwrap_or_default().as_bytes());
        if self.queue.iter().any(|e| e["id"].as_str() == Some(id.as_str())) {
            return Ok(false);
        }
        entry["id"] = Value::String(id);
        let line = serde_json::to_string(&entry)
            .map_err(|e| ConsolidateError::Store(format!("serialize queue entry: {e}")))?;
        let p = Self::queue_path(&self.dir);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| ConsolidateError::Store(format!("open {}: {e}", p.display())))?;
        writeln!(f, "{line}")
            .map_err(|e| ConsolidateError::Store(format!("append queue: {e}")))?;
        f.sync_data()
            .map_err(|e| ConsolidateError::Store(format!("sync queue: {e}")))?;
        self.queue.push(entry);
        Ok(true)
    }

    /// Ingest a consolidation raw record into the spine and
    /// return its id. These records are consolidation's
    /// evidence: a link assertion cites one, so the link's
    /// provenance is the act itself, never the fact's text.
    fn file_note(
        &self,
        spine: &mut Spine,
        scope: &str,
        note_ref: &str,
        text: &str,
        now_ms: i64,
        ts: &str,
    ) -> Result<String, ConsolidateError> {
        let new = mneme_raw::NewRawRecord {
            source_kind: SourceKind::Doc,
            speaker: CONSOLIDATION_SPEAKER.into(),
            session_id: "consolidation".into(),
            ts_observed_ms: now_ms,
            ts_valid_ms: None,
            text: text.as_bytes().to_vec(),
            provenance_ref: note_ref.to_string(),
            scope: scope.to_string(),
        };
        match spine.ingest(new, ts)? {
            IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => Ok(r.id),
        }
    }

    /// Run one consolidation pass over the receipt ranges not
    /// yet consumed. `verifier` and `lessons_registry` are the
    /// other two receipt sources; either may be absent (its
    /// position simply does not advance). `now_ms` / `ts` are
    /// caller-supplied (the store never reads a clock).
    pub fn run_pass(
        &mut self,
        spine: &mut Spine,
        verifier: Option<&VerificationLog>,
        lessons_registry: Option<&Path>,
        now_ms: i64,
        ts: &str,
    ) -> Result<PassReport, ConsolidateError> {
        let from = self.positions;
        let mut report = PassReport {
            from,
            ..Default::default()
        };

        // Snapshot the ends BEFORE acting: anything this pass
        // itself files lands beyond the snapshot and is
        // consumed (harmlessly — see the act guards) next pass.
        let spine_end = spine.receipts().len();
        let verifier_receipts: &[Map<String, Value>] =
            verifier.map(|v| v.receipts()).unwrap_or(&[]);
        let verifier_end = verifier_receipts.len();
        let outcome_records: Vec<Value> = match lessons_registry {
            Some(dir) => Self::load_registry_records(dir)?,
            None => Vec::new(),
        };
        let outcomes_end = outcome_records.len();

        // Filing position of every assertion (spine receipt
        // index of its assertion_filed receipt).
        let mut filing_pos: HashMap<String, usize> = HashMap::new();
        for (i, env) in spine.receipts()[..spine_end].iter().enumerate() {
            if env["payload"]["kind"].as_str() == Some("assertion_filed") {
                if let Some(id) = env["payload"]["assertion_id"].as_str() {
                    filing_pos.insert(id.to_string(), i);
                }
            }
        }

        // Standing set at the caller's now, snapshot before acts.
        let standing = spine.lookup_current(now_ms)?;
        let standing_by_id: HashMap<String, Assertion> = standing
            .iter()
            .map(|a| (a.id.clone(), a.clone()))
            .collect();

        // Existing contestations already in the spine (a
        // second line of defense if this chain were rebuilt:
        // the link's presence in the store is itself proof
        // the act was performed).
        let mut contested_pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for a in &standing {
            if a.predicate == PRED_CONTESTED {
                if let Term::Literal { value } = &a.object {
                    if let (Some(t), Some(s)) = (
                        value["assertion_id"].as_str(),
                        value["verification_seal"].as_str(),
                    ) {
                        contested_pairs.insert((t.to_string(), s.to_string()));
                    }
                }
            }
        }

        // ── Act 1: verifier-flag linking ─────────────────────
        if from.verifier < verifier_end {
            for env in &verifier_receipts[from.verifier..verifier_end] {
                let p = &env["payload"];
                if p["kind"].as_str() != Some("assertion_verification")
                    || p["verdict"].as_str() != Some("contradicted")
                {
                    continue;
                }
                let Some(assertion_id) = p["assertion_id"].as_str() else {
                    continue;
                };
                let seal = env["seal"].as_str().unwrap_or_default().to_string();
                let key = json!({"assertion_id": assertion_id, "verification_seal": seal});
                if self.act_done("contestation_link", &key)
                    || contested_pairs.contains(&(assertion_id.to_string(), seal.clone()))
                {
                    continue;
                }
                let Some(target) = standing_by_id.get(assertion_id) else {
                    report.skipped.push(format!(
                        "contestation: assertion {assertion_id} not standing (unknown id or already superseded); no link filed"
                    ));
                    continue;
                };
                let reasons: Vec<String> = p["reasons"]
                    .as_array()
                    .map(|rs| {
                        rs.iter()
                            .filter_map(|r| r["code"].as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let scope = raw_id_of(target)
                    .and_then(|id| spine.get_raw(&id))
                    .map(|r| r.scope)
                    .unwrap_or_else(|| "user".to_string());
                let note = format!(
                    "consolidation contestation: verification receipt {seal} contradicted assertion {assertion_id} (reasons: {}). The assertion is flagged contested; it is not superseded, demoted, or deleted by this act.",
                    reasons.join(", ")
                );
                let note_id = self.file_note(
                    spine,
                    &scope,
                    &format!("mneme-consolidate:contestation:{seal}"),
                    &note,
                    now_ms,
                    ts,
                )?;
                let object = json!({
                    "assertion_id": assertion_id,
                    "verification_seal": seal,
                    "verdict": "contradicted",
                    "reasons": reasons,
                });
                let input = AssertionInput {
                    subject: format!("assertion:{assertion_id}"),
                    predicate: PRED_CONTESTED.into(),
                    object: Term::literal(object),
                    state: State::Claimed,
                    raw_id: note_id,
                    span: format!("0..{}", note.len()),
                    valid_from_ms: Some(now_ms),
                };
                let link = spine.file_assertion(&input, ts)?;
                self.act_receipt(
                    "contestation_link",
                    key,
                    json!({"link_assertion_id": link.id}),
                    ts,
                )?;
                report.contestation_links += 1;
            }
        }

        // ── Act 2: duplicate clustering ──────────────────────
        // Existing links (from the standing snapshot) so a
        // re-run never files a pair twice.
        let mut linked_pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for a in &standing {
            if a.predicate == PRED_DUPLICATE_OF {
                if let (Some(s), Some(o)) = (a.subject.as_node(), a.object.as_node()) {
                    let pair = if s < o {
                        (s.to_string(), o.to_string())
                    } else {
                        (o.to_string(), s.to_string())
                    };
                    linked_pairs.insert(pair);
                }
            }
        }
        // Fact set: standing assertions that are not
        // consolidation links and not consolidation's own notes.
        let mut groups: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for a in &standing {
            if a.predicate == PRED_CONTESTED || a.predicate == PRED_DUPLICATE_OF {
                continue;
            }
            let Some(rec) = raw_id_of(a).and_then(|id| spine.get_raw(&id)) else {
                continue;
            };
            if rec.speaker == CONSOLIDATION_SPEAKER {
                continue;
            }
            let Some(text) = statement_text(spine, a) else {
                continue;
            };
            let norm = normalize_content(&text);
            if norm.is_empty() {
                continue;
            }
            groups
                .entry((rec.scope.clone(), norm))
                .or_default()
                .push(a.id.clone());
        }
        for ((scope, norm), ids) in &groups {
            if ids.len() < 2 {
                continue;
            }
            let mut ids = ids.clone();
            ids.sort();
            ids.dedup();
            if ids.len() < 2 {
                continue;
            }
            let norm_hash = sha256_hex(norm.as_bytes());
            for i in 0..ids.len() {
                for j in (i + 1)..ids.len() {
                    let pair = (ids[i].clone(), ids[j].clone());
                    if linked_pairs.contains(&pair) {
                        continue;
                    }
                    let key = json!({"a": pair.0, "b": pair.1, "normalized_sha256": norm_hash});
                    if self.act_done("duplicate_link", &key) {
                        continue;
                    }
                    let note = format!(
                        "consolidation duplicate link: assertions {} and {} share normalized content (sha256 {}) in scope {}. Link only: neither is merged, retired, or re-stated by this act.",
                        pair.0, pair.1, norm_hash, scope
                    );
                    let note_id = self.file_note(
                        spine,
                        scope,
                        &format!("mneme-consolidate:duplicate:{}:{}", pair.0, pair.1),
                        &note,
                        now_ms,
                        ts,
                    )?;
                    let input = AssertionInput {
                        subject: pair.0.clone(),
                        predicate: PRED_DUPLICATE_OF.into(),
                        object: Term::node(pair.1.clone()),
                        state: State::Claimed,
                        raw_id: note_id,
                        span: format!("0..{}", note.len()),
                        valid_from_ms: Some(now_ms),
                    };
                    let link = spine.file_assertion(&input, ts)?;
                    self.act_receipt(
                        "duplicate_link",
                        key,
                        json!({"link_assertion_id": link.id}),
                        ts,
                    )?;
                    linked_pairs.insert(pair);
                    report.duplicate_links += 1;
                }
            }
        }

        // ── Act 3: lesson candidates ─────────────────────────
        // (a) Slots changed at/above the caller's threshold.
        // Counts are cumulative over the whole spine chain up
        // to the snapshot; emission is keyed by the count, so
        // a slot emits once per new count at/above threshold.
        let mut slot_changes: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        let superseded_originals: Vec<String> = spine.receipts()[..spine_end]
            .iter()
            .filter(|env| env["payload"]["kind"].as_str() == Some("assertion_superseded"))
            .filter_map(|env| env["payload"]["original_id"].as_str().map(|s| s.to_string()))
            .collect();
        for orig in superseded_originals {
            if let Some(a) = spine.get_assertion(&orig)? {
                if a.predicate != PRED_CONTESTED && a.predicate != PRED_DUPLICATE_OF {
                    slot_changes
                        .entry((a.subject.as_node().unwrap_or_default().to_string(), a.predicate.clone()))
                        .or_default()
                        .push(orig);
                }
            }
        }
        for ((subject, predicate), originals) in &slot_changes {
            let count = originals.len();
            if count < self.config.slot_change_threshold {
                continue;
            }
            let key = json!({"subject": subject, "predicate": predicate, "change_count": count});
            if self.act_done("lesson_candidate_slot", &key) {
                continue;
            }
            let entry = json!({
                "kind": "lesson_candidate",
                "reason": "slot_changed_repeatedly",
                "subject": subject,
                "predicate": predicate,
                "change_count": count,
                "superseded_assertion_ids": originals,
                "note": "Candidate only. Filing a lesson is the WO-M12 path, with its citation discipline; consolidation files nothing.",
            });
            if self.enqueue(entry)? {
                self.act_receipt("lesson_candidate_slot", key, Value::Null, ts)?;
                report.lesson_candidates += 1;
            }
        }
        // (b) Outcome receipts: a lesson that was followed and
        // did not work is a candidate for revision.
        if from.outcomes < outcomes_end {
            for rec in &outcome_records[from.outcomes..outcomes_end] {
                if rec["kind"].as_str() != Some("outcome") {
                    continue;
                }
                let p = &rec["payload"];
                if p["followed"].as_bool() != Some(true) || p["worked"].as_bool() != Some(false) {
                    continue;
                }
                let Some(lesson_id) = p["lesson_head_id"].as_str() else {
                    continue;
                };
                let outcome_id = rec["id"].as_str().unwrap_or_default().to_string();
                let key = json!({"lesson_head_id": lesson_id, "outcome_id": outcome_id});
                if self.act_done("lesson_candidate_outcome", &key) {
                    continue;
                }
                let entry = json!({
                    "kind": "lesson_candidate",
                    "reason": "outcome_contradicted",
                    "lesson_head_id": lesson_id,
                    "outcome_id": outcome_id,
                    "note": "Candidate only: a caller attested this lesson was followed and did not work. Revision is a caller/M12-path decision.",
                });
                if self.enqueue(entry)? {
                    self.act_receipt("lesson_candidate_outcome", key, Value::Null, ts)?;
                    report.lesson_candidates += 1;
                }
            }
        }

        // ── Act 4: quarantine review ─────────────────────────
        // Standing quarantined facts whose filing predates
        // this pass's snapshot get exactly one re-check
        // request each. No state is read as permission and no
        // state is changed: the entry asks a caller to
        // schedule a verifier re-check.
        for a in &standing {
            if a.predicate == PRED_CONTESTED || a.predicate == PRED_DUPLICATE_OF {
                continue;
            }
            if !is_quarantined(spine, a) {
                continue;
            }
            let Some(&fpos) = filing_pos.get(&a.id) else {
                continue;
            };
            if fpos >= spine_end {
                continue;
            }
            let key = json!({"assertion_id": a.id, "filing_position": fpos});
            if self.act_done("verifier_recheck", &key) {
                continue;
            }
            let entry = json!({
                "kind": "verifier_recheck",
                "assertion_id": a.id,
                "state": "unknown",
                "quarantined": true,
                "filing_position": fpos,
                "note": "Re-check request only. The fact remains unknown and quarantined until a caller's own process decides otherwise.",
            });
            if self.enqueue(entry)? {
                self.act_receipt("verifier_recheck", key, Value::Null, ts)?;
                report.recheck_requests += 1;
            }
        }

        // ── Cursor ───────────────────────────────────────────
        let to = Positions {
            spine: spine_end,
            verifier: verifier_end,
            outcomes: outcomes_end,
        };
        let mut payload = Map::new();
        payload.insert(
            "kind".into(),
            Value::String("consolidation_cursor".into()),
        );
        payload.insert(
            "positions".into(),
            json!({"spine": to.spine, "verifier": to.verifier, "outcomes": to.outcomes}),
        );
        payload.insert(
            "acts".into(),
            json!({
                "contestation_links": report.contestation_links,
                "duplicate_links": report.duplicate_links,
                "lesson_candidates": report.lesson_candidates,
                "recheck_requests": report.recheck_requests,
            }),
        );
        self.append_receipt("consolidation-cursor", payload, ts)?;
        self.positions = to;
        report.to = to;
        Ok(report)
    }

    /// Read the lessons layer's registry file as plain
    /// records. The registry is the lessons layer's own
    /// append-only chain; its verification is that layer's
    /// open-time job — consolidation consumes the payloads
    /// (outcome attestations) as data.
    fn load_registry_records(dir: &Path) -> Result<Vec<Value>, ConsolidateError> {
        let p = dir.join("registry.jsonl");
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = std::fs::File::open(&p)
            .map_err(|e| ConsolidateError::Store(format!("open {}: {e}", p.display())))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line =
                line.map_err(|e| ConsolidateError::Store(format!("read line {}: {e}", i + 1)))?;
            if line.trim().is_empty() {
                continue;
            }
            out.push(serde_json::from_str(&line).map_err(|e| {
                ConsolidateError::Store(format!("registry line {}: {e}", i + 1))
            })?);
        }
        Ok(out)
    }
}
