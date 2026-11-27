//! mneme-spine — MNEME WO-M02: the raw + assertion spine.
//!
//! Composition, no new storage semantics of its own:
//!
//! * **Raw layer** — [`mneme_raw::RawStore`] (C1): immutable
//!   verbatim records, content-hash ids, append-only file.
//! * **Assertion layer** — org-033 `ref-graph-store` (C2) over
//!   its SQLite backend: typed triples where every assertion
//!   carries ternary state, required provenance (here: a
//!   `raw:<id>#<span>` citation into the raw layer), and a
//!   validity interval. No bare facts exist in this API either.
//! * **Receipts** — every state transition (raw stored,
//!   assertion filed, assertion superseded) appends
//!   one `lucidota-receipt/1` envelope to a hash-chained,
//!   sig-sealed chain (`receipts.jsonl`), verified on open.
//!   See [`receipt`] for where the shape comes from.
//! * **Head witnesses (WO-FIX-2)** — a hash chain proves
//!   any of its own prefixes, so a dropped tail receipt
//!   left no trace (M17 attack #12). Every receipt append
//!   therefore also appends a witness envelope — the same
//!   `lucidota-receipt/1` shape, chained among themselves
//!   in their own append-only file (`head-witness.jsonl`) —
//!   committing to the chain's height and head seal. Open
//!   verifies the chain against the latest witness: a
//!   chain shorter than the witnessed height, or with a
//!   different seal at that height, fails closed naming
//!   the truncation. A chain AHEAD of its witness is the
//!   crash window (receipt synced, witness not) and is
//!   re-witnessed on open; a store with no witness file
//!   (pre-FIX-2) gains its first witness on open.
//! * **Enumeration (WO-M04B)** — [`Spine::enumerate_assertions`]
//!   streams every assertion in receipt-chain order of first
//!   mention, each carrying its provenance and ternary state
//!   (there is no bare-fact form), optionally filtered to the
//!   scope of the raw record the assertion cites. It is the
//!   batch-consumer read the corpus backfill (WO-M16) and the
//!   index-reopen path build on; assertions are fetched one
//!   at a time, never preloaded.
//! * **Raw reconciliation (WO-FIX-5)** — [`Spine::ingest`]
//!   puts (and syncs) the raw record *before* appending
//!   its receipt, so a crash in that window left a record
//!   the chain never committed: held, citable, and flagged
//!   by nothing (M17 attack #13). Open now reconciles the
//!   raw layer against the chain: a held record with no
//!   committing `raw_stored` receipt is UNRECONCILED —
//!   still listed, never hidden (no-delete), but citations
//!   of it are refused with [`SpineError::Unreconciled`]
//!   and read paths mark it via [`RawCitation`]. The
//!   outcome is recorded in the chain itself as a
//!   `raw_reconcile` receipt whenever it changes. An
//!   ingest of an unreconciled record's exact content is
//!   its committing event: the missing receipt is
//!   appended and the record reconciles.
//!
//! **No erasure.** The spine is append-only + supersede-only:
//! there is no delete operation at either layer, and an
//! erasure-shaped call is refused with a typed error
//! ([`SpineError::ErasureRefused`]). The first build's
//! `raw_erased` / `assertion_erased` receipt kinds are
//! retired: no new chain ever contains them, and chain
//! verification is kind-agnostic (signature + seal +
//! prev_hash), so historical chains containing them still
//! verify.
//!
//! **Supersede on an insert-only store.** org-033 assertions
//! are immutable and content-addressed, so closing an interval
//! cannot mutate the original. Supersession therefore writes
//! three new assertions and touches nothing existing:
//! (1) a *closed version* — the original's exact triple, state,
//! and provenance with `valid_to_ms` set (a new content id);
//! (2) the *successor* assertion, valid from the close time;
//! (3) a *link* assertion `successor —supersedes→ original`.
//! The original stays in the store byte-intact; the spine's
//! read paths resolve lineage (a superseded original and its
//! closed version never double-count: the original is dropped
//! wherever a link names it, the closed version carries the
//! history, the successor carries the present).

pub mod archive;
pub mod receipt;

use mneme_raw::{NewRawRecord, PutOutcome, RawError, RawRecord, RawStore};
use ref_graph_store::{Assertion, GraphError, GraphStore, Query, SqliteStore, State, Term};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::fmt;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub use mneme_raw::SourceKind;
pub use ref_graph_store::State as AssertionState;

/// What a caller supplies to file an assertion. The provenance
/// is constructed by the spine from `raw_id` + `span` — a
/// caller cannot file an assertion that does not cite a raw
/// record held by this spine.
#[derive(Debug, Clone, PartialEq)]
pub struct AssertionInput {
    pub subject: String,
    pub predicate: String,
    pub object: Term,
    pub state: State,
    pub raw_id: String,
    /// Span within the raw record this fact was extracted
    /// from (e.g. `"0..31"` or `"line:3"` — the caller's span
    /// vocabulary, carried verbatim in the provenance).
    pub span: String,
    pub valid_from_ms: Option<i64>,
}

/// The three assertions a supersession writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Supersession {
    /// The original's exact content with its interval closed.
    pub closed: Assertion,
    /// The replacement assertion.
    pub successor: Assertion,
    /// `successor —supersedes→ original`.
    pub link: Assertion,
}

#[derive(Debug)]
pub enum SpineError {
    Invalid(String),
    Raw(RawError),
    Graph(GraphError),
    Receipt(String),
    Store(String),
    /// An erasure-shaped call was refused. The spine has no
    /// delete capability; the named record/assertion is
    /// untouched.
    ErasureRefused(String),
    /// A citation names a raw record that is held but
    /// UNRECONCILED: no `raw_stored` receipt in the chain
    /// commits its arrival (the put-before-receipt crash
    /// window, M17 attack #13). The record is untouched
    /// and still listed; it cannot be cited until an
    /// ingest commits it (WO-FIX-5).
    Unreconciled(String),
    /// The store on disk declares a schema version newer
    /// than this code understands (MSX-131 downgrade
    /// guard). Open refuses before touching any store
    /// file: a downgrade can never silently misread or
    /// mutate a newer store. Carries the store's version.
    SchemaTooNew(u32),
    /// An append hit a full volume (ENOSPC / EDQUOT,
    /// MSX-129 disk-full drill). The append wrote nothing
    /// to the chain; the on-disk chain stays valid and
    /// appends recover once space frees.
    NoSpace(String),
}

/// Map an io error from a store append to the typed
/// error: out-of-space conditions (ENOSPC 28, EDQUOT
/// 122) become [`SpineError::NoSpace`]; anything else is
/// a plain store error.
fn store_io(context: &str, e: std::io::Error) -> SpineError {
    match e.raw_os_error() {
        Some(28) | Some(122) => SpineError::NoSpace(format!("{context}: {e}")),
        _ => SpineError::Store(format!("{context}: {e}")),
    }
}

impl fmt::Display for SpineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpineError::Invalid(m) => write!(f, "invalid: {m}"),
            SpineError::Raw(e) => write!(f, "raw: {e}"),
            SpineError::Graph(e) => write!(f, "graph: {e}"),
            SpineError::Receipt(m) => write!(f, "receipt: {m}"),
            SpineError::Store(m) => write!(f, "store: {m}"),
            SpineError::ErasureRefused(id) => {
                write!(f, "erasure refused: {id} is never deleted")
            }
            SpineError::Unreconciled(id) => {
                write!(
                    f,
                    "unreconciled raw record: {id} is held but no raw_stored \
                     receipt commits it; citations refused until an ingest commits it"
                )
            }
            SpineError::SchemaTooNew(v) => {
                write!(
                    f,
                    "schema too new: store declares schema version {v}, \
                     this code understands at most {SCHEMA_VERSION}"
                )
            }
            SpineError::NoSpace(m) => write!(f, "no space: {m}"),
        }
    }
}

impl std::error::Error for SpineError {}

impl From<RawError> for SpineError {
    fn from(e: RawError) -> Self {
        SpineError::Raw(e)
    }
}

impl From<GraphError> for SpineError {
    fn from(e: GraphError) -> Self {
        SpineError::Graph(e)
    }
}

/// Outcome of an ingest: fresh store (receipted) or replay of
/// the record already held (no new receipt, nothing appended).
#[derive(Debug, Clone, PartialEq)]
pub enum IngestOutcome {
    Stored(RawRecord),
    Replay(RawRecord),
}

/// Citation status of a raw record held by this spine
/// (WO-FIX-5). The record itself is returned either way —
/// reconciliation never hides a record; it marks whether a
/// `raw_stored` receipt commits the record's arrival.
#[derive(Debug, Clone, PartialEq)]
pub enum RawCitation {
    /// Held, and a `raw_stored` receipt commits it.
    Reconciled(RawRecord),
    /// Held, but no receipt commits it (the
    /// put-before-receipt crash window, M17 attack #13).
    /// Citations of this record are refused.
    Unreconciled(RawRecord),
}

/// The outcome of reconciling the raw layer against the
/// receipt chain (WO-FIX-5): computed on open, maintained
/// as the spine runs, and recorded in the chain as a
/// `raw_reconcile` receipt whenever it changes.
#[derive(Debug, Clone, PartialEq)]
pub struct ReconcileReport {
    /// Raw records held by the store.
    pub raw_records: usize,
    /// Held records a `raw_stored` receipt commits.
    pub receipted_records: usize,
    /// Held records no receipt commits, sorted by id.
    pub unreconciled: Vec<String>,
}

/// The cited span's text: the `start..end` byte range of `text`
/// when the span parses as one (clamped to the text), otherwise
/// the whole text. Used by the supersede relevance pre-check
/// (MSX-088), which errs toward scanning more text, never less.
fn span_slice<'a>(text: &'a str, span: &str) -> &'a str {
    if let Some((a, b)) = span.split_once("..") {
        if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
            let a = a.min(text.len());
            let b = b.min(text.len());
            if a <= b {
                return &text[a..b];
            }
        }
    }
    text
}

fn receipt_status(state: State) -> &'static str {
    match state {
        State::Proven => "established",
        State::Claimed | State::Unknown => "claimed",
    }
}

/// On-disk store schema version this code writes and
/// understands (MSX-131). Recorded in `schema.json` at
/// store creation. A store declaring a higher version is
/// refused at open with [`SpineError::SchemaTooNew`]
/// before any store file is touched.
pub const SCHEMA_VERSION: u32 = 1;

fn schema_path(dir: &Path) -> PathBuf {
    dir.join("schema.json")
}

/// The downgrade guard: if `schema.json` exists and
/// declares a version newer than [`SCHEMA_VERSION`],
/// refuse. Runs before the raw/graph layers are opened,
/// so a refused open mutates zero files.
fn check_schema(dir: &Path) -> Result<(), SpineError> {
    let p = schema_path(dir);
    if !p.exists() {
        return Ok(());
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| SpineError::Store(format!("read {}: {e}", p.display())))?;
    let v: Value = serde_json::from_str(&raw)
        .map_err(|e| SpineError::Store(format!("parse {}: {e}", p.display())))?;
    let declared = v
        .get("schema_version")
        .and_then(|x| x.as_u64())
        .ok_or_else(|| SpineError::Store(format!("{} has no schema_version", p.display())))?;
    if declared > SCHEMA_VERSION as u64 {
        return Err(SpineError::SchemaTooNew(declared as u32));
    }
    Ok(())
}

/// Stamp a brand-new store with its schema version.
/// Only called when the store has no receipts and no
/// schema file yet, so legacy stores are never mutated
/// by gaining one retroactively.
fn stamp_schema(dir: &Path) -> Result<(), SpineError> {
    let body = serde_json::json!({
        "format": "mneme-spine-store",
        "schema_version": SCHEMA_VERSION,
    });
    std::fs::write(schema_path(dir), format!("{body}\n"))
        .map_err(|e| store_io(&format!("write {}", schema_path(dir).display()), e))
}

pub struct Spine {
    dir: PathBuf,
    raw: RawStore,
    graph: GraphStore<SqliteStore>,
    receipts: Vec<Map<String, Value>>,
    witnesses: Vec<Map<String, Value>>,
    /// Held raw ids no `raw_stored` receipt commits
    /// (WO-FIX-5). Computed by reconciliation on open and
    /// maintained by `ingest`.
    unreconciled: BTreeSet<String>,
    key: Vec<u8>,
    actor: String,
}

impl Spine {
    /// Open (creating if needed) a spine rooted at `dir`:
    /// `raw/` (mneme-raw), `graph.sqlite` (org-033 SQLite),
    /// `receipts.jsonl` (the chain — verified against `key`
    /// on open; a broken or foreign chain fails closed) and
    /// `head-witness.jsonl` (the chain-head witnesses —
    /// the chain is verified against the latest witness on
    /// open; a chain shorter than the witnessed height
    /// fails closed naming the tail truncation).
    pub fn open(dir: &Path, actor: &str, key: &[u8]) -> Result<Self, SpineError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| SpineError::Store(format!("create {}: {e}", dir.display())))?;
        // Downgrade guard first (MSX-131): a newer-format
        // store is refused before any layer opens, so the
        // refused open mutates zero files.
        check_schema(dir)?;
        if !schema_path(dir).exists() && !Self::receipts_path(dir).exists() {
            stamp_schema(dir)?;
        }
        let raw = RawStore::open(&dir.join("raw"))?;
        let sqlite = SqliteStore::open(&dir.join("graph.sqlite"))?;
        let graph = GraphStore::new(sqlite);
        let receipts = Self::load_receipts(dir)?;
        let witnesses = Self::load_witnesses(dir)?;
        receipt::verify_against_witness(key, &receipts, &witnesses)
            .map_err(|e| SpineError::Receipt(format!("receipt chain on open: {e}")))?;
        let mut spine = Self {
            dir: dir.to_path_buf(),
            raw,
            graph,
            receipts,
            witnesses,
            unreconciled: BTreeSet::new(),
            key: key.to_vec(),
            actor: actor.to_string(),
        };
        // Witness catch-up: a chain ahead of its latest
        // witness (crash between the receipt sync and the
        // witness sync), or a pre-FIX-2 store with no
        // witness file at all, gains a witness for its
        // current head now. The witness is timestamped with
        // the head receipt's own ts — the store never reads
        // a clock.
        let witnessed_height = receipt::witnessed_head(key, &spine.witnesses)
            .map_err(SpineError::Receipt)?
            .map(|(h, _)| h)
            .unwrap_or(0);
        if (spine.receipts.len() as i64) > witnessed_height {
            if let Some(head) = spine.receipts.last().cloned() {
                let ts = head
                    .get("ts")
                    .and_then(|t| t.as_str())
                    .unwrap_or("genesis")
                    .to_string();
                spine.append_witness(&head, &ts)?;
            }
        }
        // Raw reconciliation (WO-FIX-5): cross-check the
        // raw layer against the chain. A held record with
        // no committing `raw_stored` receipt is the
        // put-before-receipt crash window (M17 attack
        // #13): it becomes UNRECONCILED — listed, never
        // hidden, but uncitable. The outcome is recorded
        // in the chain as a `raw_reconcile` receipt
        // whenever it differs from the last recorded
        // outcome, so repeated opens of an unchanged store
        // append nothing. The receipt is timestamped with
        // the head receipt's own ts — the store never
        // reads a clock.
        let receipted = spine.receipted_raw_ids();
        spine.unreconciled = spine
            .raw
            .list()
            .into_iter()
            .map(|r| r.id)
            .filter(|id| !receipted.contains(id))
            .collect();
        let last_recorded = spine.last_recorded_reconcile()?;
        let changed = match &last_recorded {
            Some(prev) => *prev != spine.unreconciled,
            None => !spine.unreconciled.is_empty(),
        };
        if changed {
            let ts = spine
                .receipts
                .last()
                .and_then(|e| e.get("ts"))
                .and_then(|t| t.as_str())
                .unwrap_or("genesis")
                .to_string();
            spine.append_reconcile_receipt(&ts)?;
        }
        Ok(spine)
    }

    /// Raw ids committed by a `raw_stored` receipt in the
    /// chain.
    fn receipted_raw_ids(&self) -> BTreeSet<String> {
        self.receipts
            .iter()
            .filter(|e| {
                e.get("payload")
                    .and_then(|p| p.get("kind"))
                    .and_then(|k| k.as_str())
                    == Some("raw_stored")
            })
            .filter_map(|e| {
                e.get("payload")
                    .and_then(|p| p.get("record_id"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
            .collect()
    }

    /// The unreconciled set recorded by the chain's latest
    /// `raw_reconcile` receipt, if any.
    fn last_recorded_reconcile(&self) -> Result<Option<BTreeSet<String>>, SpineError> {
        let Some(env) = self.receipts.iter().rev().find(|e| {
            e.get("payload")
                .and_then(|p| p.get("kind"))
                .and_then(|k| k.as_str())
                == Some(receipt::RECONCILE_KIND)
        }) else {
            return Ok(None);
        };
        let payload = env
            .get("payload")
            .and_then(|p| p.as_object())
            .ok_or_else(|| SpineError::Receipt("reconcile receipt payload is not an object".into()))?;
        receipt::reconcile_unreconciled(payload)
            .map(Some)
            .map_err(SpineError::Receipt)
    }

    /// Append a `raw_reconcile` receipt recording the
    /// current reconciliation outcome (see `open`).
    fn append_reconcile_receipt(&mut self, ts: &str) -> Result<Map<String, Value>, SpineError> {
        let receipted = self.receipted_raw_ids();
        let unreconciled: Vec<String> = self.unreconciled.iter().cloned().collect();
        let payload = receipt::reconcile_payload(
            self.raw.len() as i64,
            receipted.len() as i64,
            &unreconciled,
        );
        // The claim names the first unreconciled record,
        // or the reconcile itself when the outcome is
        // clean (a previously dirty store healed).
        let claim_id = unreconciled
            .first()
            .cloned()
            .unwrap_or_else(|| "raw-reconcile".to_string());
        self.append_receipt(&claim_id, "established", payload, ts)
    }

    fn receipts_path(dir: &Path) -> PathBuf {
        dir.join("receipts.jsonl")
    }

    fn witness_path(dir: &Path) -> PathBuf {
        dir.join("head-witness.jsonl")
    }

    fn load_envelope_lines(p: &Path) -> Result<Vec<Map<String, Value>>, SpineError> {
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = std::fs::File::open(p)
            .map_err(|e| SpineError::Store(format!("open {}: {e}", p.display())))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line = line.map_err(|e| SpineError::Store(format!("read line {}: {e}", i + 1)))?;
            if line.trim().is_empty() {
                continue;
            }
            // MSX-130: the receipt-chain parse rejects
            // duplicate object keys — serde_json's
            // last-wins collapse would otherwise let a
            // duplicate-key splice verify against bytes
            // it does not re-serialize to.
            let obj = receipt::parse_envelope(&line)
                .map_err(|e| SpineError::Store(format!("parse line {}: {e}", i + 1)))?;
            out.push(obj);
        }
        Ok(out)
    }

    fn load_receipts(dir: &Path) -> Result<Vec<Map<String, Value>>, SpineError> {
        Self::load_envelope_lines(&Self::receipts_path(dir))
    }

    fn load_witnesses(dir: &Path) -> Result<Vec<Map<String, Value>>, SpineError> {
        Self::load_envelope_lines(&Self::witness_path(dir))
    }

    /// Append one receipt for a state transition and persist
    /// it. `ts` is caller-supplied (the store never reads a
    /// clock — org-033 doctrine).
    fn append_receipt(
        &mut self,
        claim_id: &str,
        status: &str,
        payload: Map<String, Value>,
        ts: &str,
    ) -> Result<Map<String, Value>, SpineError> {
        let prev = self
            .receipts
            .last()
            .and_then(|e| e.get("seal"))
            .and_then(|v| v.as_str())
            .unwrap_or(receipt::GENESIS)
            .to_string();
        let env = receipt::wrap_with(&self.key, &self.actor, claim_id, status, payload, &prev, ts)
            .map_err(SpineError::Receipt)?;
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| SpineError::Store(format!("serialize receipt: {e}")))?;
        let p = Self::receipts_path(&self.dir);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| store_io(&format!("open {}", p.display()), e))?;
        writeln!(f, "{line}").map_err(|e| store_io("append receipt", e))?;
        f.sync_data().map_err(|e| store_io("sync receipt", e))?;
        self.receipts.push(env.clone());
        // Witness the new head in the same transition: the
        // receipt is durable first, its witness second —
        // a crash between the two leaves the chain ahead of
        // its witness, which open re-witnesses (see `open`).
        self.append_witness(&env, ts)?;
        Ok(env)
    }

    /// Append one head witness for the receipt `head`
    /// (which must be the chain's current last envelope)
    /// and persist it to `head-witness.jsonl`. The witness
    /// is an ordinary `lucidota-receipt/1` envelope whose
    /// payload commits to the chain height + head seal,
    /// chained to the previous witness by `prev_hash`.
    fn append_witness(
        &mut self,
        head: &Map<String, Value>,
        ts: &str,
    ) -> Result<Map<String, Value>, SpineError> {
        let head_seal = head
            .get("seal")
            .and_then(|s| s.as_str())
            .ok_or_else(|| SpineError::Receipt("head envelope has no seal".into()))?
            .to_string();
        let prev = self
            .witnesses
            .last()
            .and_then(|e| e.get("seal"))
            .and_then(|v| v.as_str())
            .unwrap_or(receipt::GENESIS)
            .to_string();
        let payload = receipt::witness_payload(
            self.receipts.len() as i64,
            &head_seal,
            "receipts.jsonl",
        );
        let env = receipt::wrap_with(
            &self.key,
            &self.actor,
            &head_seal,
            "established",
            payload,
            &prev,
            ts,
        )
        .map_err(SpineError::Receipt)?;
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| SpineError::Store(format!("serialize witness: {e}")))?;
        let p = Self::witness_path(&self.dir);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| store_io(&format!("open {}", p.display()), e))?;
        writeln!(f, "{line}").map_err(|e| store_io("append witness", e))?;
        f.sync_data().map_err(|e| store_io("sync witness", e))?;
        self.witnesses.push(env.clone());
        Ok(env)
    }

    /// The full receipt chain, in order.
    pub fn receipts(&self) -> &[Map<String, Value>] {
        &self.receipts
    }

    /// The head witnesses, in order.
    pub fn witnesses(&self) -> &[Map<String, Value>] {
        &self.witnesses
    }

    /// Verify the in-memory chain against the spine's key.
    pub fn verify_receipts(&self) -> Result<(), SpineError> {
        receipt::verify_chain_with(&self.key, &self.receipts).map_err(SpineError::Receipt)
    }

    /// Verify the in-memory chain against its head
    /// witnesses (chain validity + witnessed completeness).
    pub fn verify_witness(&self) -> Result<(), SpineError> {
        receipt::verify_against_witness(&self.key, &self.receipts, &self.witnesses)
            .map_err(SpineError::Receipt)
    }

    // ---------------------------------------------------------
    // Raw layer.
    // ---------------------------------------------------------

    fn raw_stored_payload(rec: &RawRecord) -> Map<String, Value> {
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("raw_stored".into()));
        payload.insert("record_id".into(), Value::String(rec.id.clone()));
        payload.insert(
            "provenance_ref".into(),
            Value::String(rec.provenance_ref.clone()),
        );
        payload.insert("scope".into(), Value::String(rec.scope.clone()));
        payload
    }

    /// Ingest a raw record. A fresh store is receipted; a
    /// replay of a committed record returns the original
    /// registration and appends nothing — no record, no
    /// receipt. One exception (WO-FIX-5): a replay of a
    /// record that is held but UNRECONCILED (its original
    /// ingest died in the put-before-receipt window) is
    /// that record's committing event — the missing
    /// `raw_stored` receipt is appended now and the
    /// outcome is `Stored`, because the chain transition
    /// is new even though the record is not.
    pub fn ingest(&mut self, new: NewRawRecord, ts: &str) -> Result<IngestOutcome, SpineError> {
        match self.raw.put(new)? {
            PutOutcome::Stored(rec) => {
                let payload = Self::raw_stored_payload(&rec);
                self.append_receipt(&rec.id, "claimed", payload, ts)?;
                Ok(IngestOutcome::Stored(rec))
            }
            PutOutcome::Replay(rec) => {
                if self.unreconciled.remove(&rec.id) {
                    let payload = Self::raw_stored_payload(&rec);
                    self.append_receipt(&rec.id, "claimed", payload, ts)?;
                    return Ok(IngestOutcome::Stored(rec));
                }
                Ok(IngestOutcome::Replay(rec))
            }
        }
    }

    /// Store access to a raw record, reconciled or not:
    /// reconciliation never hides a record (no-delete).
    /// Callers that need to know whether the record may be
    /// cited use [`Spine::get_raw_status`].
    pub fn get_raw(&self, id: &str) -> Option<RawRecord> {
        self.raw.get(id)
    }

    /// A held raw record with its citation status marked:
    /// `Reconciled` records may be cited; `Unreconciled`
    /// records are visible but uncitable (WO-FIX-5).
    pub fn get_raw_status(&self, id: &str) -> Option<RawCitation> {
        let rec = self.raw.get(id)?;
        if self.unreconciled.contains(id) {
            Some(RawCitation::Unreconciled(rec))
        } else {
            Some(RawCitation::Reconciled(rec))
        }
    }

    /// Whether a held raw record is committed by a
    /// `raw_stored` receipt and may be cited.
    pub fn is_reconciled(&self, id: &str) -> bool {
        self.raw.get(id).is_some() && !self.unreconciled.contains(id)
    }

    /// The held raw ids no receipt commits, sorted
    /// (WO-FIX-5).
    pub fn unreconciled_raw(&self) -> Vec<String> {
        self.unreconciled.iter().cloned().collect()
    }

    /// The current reconciliation outcome (WO-FIX-5).
    pub fn reconciliation(&self) -> ReconcileReport {
        ReconcileReport {
            raw_records: self.raw.len(),
            receipted_records: self.receipted_raw_ids().len(),
            unreconciled: self.unreconciled_raw(),
        }
    }

    pub fn raw_len(&self) -> usize {
        self.raw.len()
    }

    /// Erasure-shaped call: always refused with a typed
    /// error. The spine has no delete capability; no receipt
    /// is appended and the record is untouched.
    pub fn erase_raw(&mut self, id: &str, _ts: &str) -> Result<bool, SpineError> {
        Err(SpineError::ErasureRefused(id.to_string()))
    }

    // ---------------------------------------------------------
    // Assertion layer.
    // ---------------------------------------------------------

    fn provenance_of(input: &AssertionInput) -> String {
        format!("raw:{}#{}", input.raw_id, input.span)
    }

    fn assert_internal(&mut self, input: &AssertionInput) -> Result<Assertion, SpineError> {
        if self.unreconciled.contains(&input.raw_id) {
            return Err(SpineError::Unreconciled(input.raw_id.clone()));
        }
        if self.raw.get(&input.raw_id).is_none() {
            return Err(SpineError::Invalid(format!(
                "raw record {} is not held by this spine; an assertion \
                 must cite a held raw record",
                input.raw_id
            )));
        }
        if input.span.trim().is_empty() {
            return Err(SpineError::Invalid(
                "span must be non-empty; provenance is raw record + span".to_string(),
            ));
        }
        let a = self.graph.assert(
            Term::node(input.subject.clone()),
            input.predicate.clone(),
            input.object.clone(),
            input.state,
            Self::provenance_of(input),
            input.valid_from_ms,
            None,
        )?;
        Ok(a)
    }

    /// File an assertion citing a held raw record. Receipted.
    /// A citation of a held but UNRECONCILED record (no
    /// committing receipt — the crash window of M17 attack
    /// #13) is refused with [`SpineError::Unreconciled`].
    pub fn file_assertion(
        &mut self,
        input: &AssertionInput,
        ts: &str,
    ) -> Result<Assertion, SpineError> {
        let a = self.assert_internal(input)?;
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("assertion_filed".into()));
        payload.insert("assertion_id".into(), Value::String(a.id.clone()));
        payload.insert("raw_id".into(), Value::String(input.raw_id.clone()));
        payload.insert("span".into(), Value::String(input.span.clone()));
        self.append_receipt(&a.id, receipt_status(a.state), payload, ts)?;
        Ok(a)
    }

    /// Fetch one assertion by id.
    pub fn get_assertion(&mut self, id: &str) -> Result<Option<Assertion>, SpineError> {
        Ok(self.graph.get(id)?)
    }

    /// Ids that have been superseded (named as the object of a
    /// `supersedes` link).
    fn superseded_ids(&mut self) -> Result<BTreeSet<String>, SpineError> {
        let mut out = BTreeSet::new();
        for a in self.graph.by_predicate("supersedes", None)? {
            if let Some(id) = a.object.as_node() {
                out.insert(id.to_string());
            }
        }
        Ok(out)
    }

    /// Standing assertions at `at_ms`: org-033 temporal lookup
    /// with lineage resolution — superseded originals and
    /// `supersedes` link assertions are not facts and never
    /// surface as such; closed versions surface for times
    /// inside their interval; successors surface from their
    /// `valid_from_ms`.
    pub fn lookup_current(&mut self, at_ms: i64) -> Result<Vec<Assertion>, SpineError> {
        let superseded = self.superseded_ids()?;
        let hits = self.graph.lookup(&Query::new().at(at_ms))?;
        Ok(hits
            .into_iter()
            .filter(|a| a.predicate != "supersedes")
            .filter(|a| !superseded.contains(&a.id))
            .collect())
    }

    /// Every version and successor of an assertion, in chain
    /// order: the original, its closed version (same triple +
    /// provenance, interval closed), then each successor with
    /// its own versions, following `supersedes` links.
    pub fn lineage(&mut self, id: &str) -> Result<Vec<Assertion>, SpineError> {
        let mut out: Vec<Assertion> = Vec::new();
        let mut frontier = vec![id.to_string()];
        while let Some(cur) = frontier.pop() {
            let Some(root) = self.graph.get(&cur)? else {
                continue;
            };
            // Versions of this assertion: identical triple,
            // state, and provenance (the closed version differs
            // only in valid_to_ms, hence only in id).
            let mut versions: Vec<Assertion> = self
                .graph
                .list()?
                .into_iter()
                .filter(|a| {
                    a.subject == root.subject
                        && a.predicate == root.predicate
                        && a.object == root.object
                        && a.state == root.state
                        && a.provenance == root.provenance
                })
                .collect();
            versions.sort_by_key(|a| a.valid_to_ms.is_some());
            for v in versions {
                if !out.iter().any(|x| x.id == v.id) {
                    out.push(v);
                }
            }
            // Successors: links whose object is any version id.
            let version_ids: BTreeSet<String> = out.iter().map(|a| a.id.clone()).collect();
            for link in self.graph.by_predicate("supersedes", None)? {
                if let (Some(obj), Some(subj)) = (link.object.as_node(), link.subject.as_node()) {
                    if version_ids.contains(obj) && !version_ids.contains(subj) {
                        frontier.push(subj.to_string());
                    }
                }
            }
        }
        Ok(out)
    }

    /// Supersede an assertion: close its interval at
    /// `close_at_ms` and link its successor. The original is
    /// never modified. One receipt covers the whole
    /// transition. Refuses if the target is already superseded,
    /// or if `close_at_ms` is not after the
    /// original's `valid_from_ms`.
    pub fn supersede(
        &mut self,
        old_id: &str,
        replacement: &AssertionInput,
        close_at_ms: i64,
        ts: &str,
    ) -> Result<Supersession, SpineError> {
        let old = self
            .graph
            .get(old_id)?
            .ok_or_else(|| SpineError::Invalid(format!("assertion {old_id} not found")))?;
        if self.superseded_ids()?.contains(old_id) {
            return Err(SpineError::Invalid(format!(
                "assertion {old_id} is already superseded; supersede the chain head"
            )));
        }
        if let Some(from) = old.valid_from_ms {
            if close_at_ms <= from {
                return Err(SpineError::Invalid(format!(
                    "close_at_ms {close_at_ms} must be after valid_from_ms {from}"
                )));
            }
        }
        // Citation-relevance pre-check (MSX-088): the successor's
        // cited span must be about the fact it retires — it must
        // mention the superseded assertion's subject or predicate,
        // or state the successor's own object value. A successor
        // citing an unrelated record is refused here, before
        // anything is written. A structured (non-string) object
        // states its value as a body, not a scalar, so for those
        // the object leg reads: the span is quoted verbatim from
        // the object's serialized body — the only form in which
        // a body can be stated inside a span. (Without this leg
        // no structured-object successor could ever pass: its
        // scalar object text is empty by construction, and its
        // subject/predicate are structural identifiers that
        // natural evidence text does not contain — the lessons
        // layer's supersede path was categorically refused.)
        {
            let raw = self.get_raw(&replacement.raw_id).ok_or_else(|| {
                SpineError::Invalid(format!(
                    "raw record {} is not held by this spine; an assertion \
                     must cite a held raw record",
                    replacement.raw_id
                ))
            })?;
            let text = String::from_utf8_lossy(&raw.text).to_lowercase();
            let span_text = span_slice(&text, &replacement.span);
            let (object_text, object_body) = match &replacement.object {
                Term::Literal { value } => (
                    value
                        .as_str()
                        .map(|s| s.to_lowercase())
                        .unwrap_or_default(),
                    if value.is_string() {
                        String::new()
                    } else {
                        value.to_string().to_lowercase()
                    },
                ),
                Term::Node { id } => (id.to_lowercase(), String::new()),
            };
            let subject_text = match &old.subject {
                Term::Literal { value } => value
                    .as_str()
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default(),
                Term::Node { id } => id.to_lowercase(),
            };
            let relevant = span_text.contains(&subject_text)
                || span_text.contains(&old.predicate.to_lowercase())
                || (!object_text.is_empty() && span_text.contains(&object_text))
                || (!object_body.is_empty()
                    && !span_text.is_empty()
                    && object_body.contains(span_text));
            if !relevant {
                return Err(SpineError::Invalid(format!(
                    "successor citation is not relevant to the superseded \
                     assertion: the cited span mentions neither subject {:?} \
                     nor predicate {:?} nor the successor's object value",
                    old.subject, old.predicate
                )));
            }
        }
        // Successor first (validates the raw citation before
        // anything is written).
        let mut succ_input = replacement.clone();
        succ_input.valid_from_ms = Some(close_at_ms);
        let successor = self.assert_internal(&succ_input)?;
        // Closed version of the original: identical content,
        // interval closed — a new assertion, the original
        // untouched.
        let closed = Assertion::new(
            old.subject.clone(),
            old.predicate.clone(),
            old.object.clone(),
            old.state,
            old.provenance.clone(),
            old.valid_from_ms,
            Some(close_at_ms),
        )?;
        let closed = self.graph.assert_raw(closed)?;
        // The link.
        let link = self.graph.assert(
            Term::node(successor.id.clone()),
            "supersedes",
            Term::node(old.id.clone()),
            successor.state,
            successor.provenance.clone(),
            Some(close_at_ms),
            None,
        )?;
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("assertion_superseded".into()));
        payload.insert("original_id".into(), Value::String(old.id.clone()));
        payload.insert("closed_id".into(), Value::String(closed.id.clone()));
        payload.insert("successor_id".into(), Value::String(successor.id.clone()));
        payload.insert("link_id".into(), Value::String(link.id.clone()));
        payload.insert("close_at_ms".into(), Value::from(close_at_ms));
        self.append_receipt(old_id, receipt_status(successor.state), payload, ts)?;
        Ok(Supersession {
            closed,
            successor,
            link,
        })
    }

    /// Erasure-shaped call: always refused with a typed
    /// error. The spine has no delete capability; no receipt
    /// is appended and the assertion is untouched.
    pub fn erase_assertion(&mut self, id: &str, _ts: &str) -> Result<bool, SpineError> {
        Err(SpineError::ErasureRefused(id.to_string()))
    }

    /// Assertion counts by state (org-033 stats, unfiltered —
    /// store-level telemetry).
    pub fn stats(&mut self) -> Result<ref_graph_store::Stats, SpineError> {
        Ok(self.graph.stats()?)
    }

    /// Total number of assertions held in the graph store.
    ///
    /// This is the graph's own count, independent of the
    /// receipt chain. On any store written only through the
    /// spine's public API every graph assertion is
    /// chain-named, so this equals the number of items
    /// yielded by [`Spine::enumerate_assertions`] with
    /// `scope = None`.
    pub fn assertion_count(&mut self) -> Result<usize, SpineError> {
        Ok(self.stats()?.assertions)
    }

    /// Stream assertions in receipt-chain order of first
    /// mention, optionally filtered to a single raw scope.
    ///
    /// Ordering: receipts are walked in chain order. For
    /// each receipt the ids it names (see
    /// `chain_assertion_ids`) are queued in order; ids
    /// already yielded are skipped. The first receipt that
    /// mentions an assertion therefore fixes its position.
    ///
    /// Streaming: assertions are fetched from the graph one
    /// at a time, only when yielded. Nothing is preloaded,
    /// so a long chain does not materialise the whole graph
    /// — the shape a batch consumer (WO-M16's full-corpus
    /// run) needs.
    ///
    /// Scope filter: when `scope` is `Some(s)`, an
    /// assertion is yielded only if its provenance parses
    /// as `raw:<raw_id>#<span>`, the cited raw record
    /// exists, and that record's `scope` equals `s`.
    /// Assertions whose provenance does not parse or whose
    /// raw record is missing are skipped under a filter and
    /// yielded under `None`.
    ///
    /// Fail closed: if a chain-named id is absent from the
    /// graph, one [`SpineError::Store`] naming the id is
    /// yielded and iteration ends.
    ///
    /// Every yielded [`Assertion`] carries its provenance
    /// and state; there is no bare-fact form. On any store
    /// written only through the spine's public API every
    /// graph assertion is chain-named, so the number of
    /// items yielded with `scope = None` equals
    /// [`Spine::assertion_count`].
    pub fn enumerate_assertions(&mut self, scope: Option<&str>) -> AssertionEnumeration<'_> {
        AssertionEnumeration {
            graph: &mut self.graph,
            raw: &self.raw,
            receipts: &self.receipts,
            scope: scope.map(str::to_string),
            cursor: 0,
            pending: VecDeque::new(),
            seen: HashSet::new(),
            finished: false,
        }
    }
}

/// The assertion ids named by one receipt envelope, in
/// yield order.
///
/// Rules (matching the receipt payload shapes exactly —
/// the kind and ids live under the envelope's `payload`):
/// - `assertion_filed` names `[assertion_id]`.
/// - `assertion_superseded` names `[closed_id,
///   successor_id, link_id]` in that order. The
///   `original_id` is deliberately omitted: it was already
///   yielded when the original assertion was filed, and
///   re-yielding it would duplicate a graph assertion
///   under a second chain position.
/// - Every other kind, and any receipt missing the
///   expected fields, names nothing. A malformed receipt
///   therefore contributes no ids rather than aborting
///   enumeration; the graph lookup for a genuinely
///   chain-named id is where missing data is surfaced
///   (fail closed).
fn chain_assertion_ids(env: &Map<String, Value>) -> Vec<String> {
    let Some(payload) = env.get("payload").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let kind = payload.get("kind").and_then(Value::as_str).unwrap_or("");
    let mut ids = Vec::new();
    match kind {
        "assertion_filed" => {
            if let Some(id) = payload.get("assertion_id").and_then(Value::as_str) {
                ids.push(id.to_string());
            }
        }
        "assertion_superseded" => {
            for key in ["closed_id", "successor_id", "link_id"] {
                if let Some(id) = payload.get(key).and_then(Value::as_str) {
                    ids.push(id.to_string());
                }
            }
        }
        _ => {}
    }
    ids
}

/// Parse `raw:<raw_id>#<span>` and return `<raw_id>`.
///
/// Returns `None` if the provenance does not have the
/// expected shape: a `raw:` prefix, a non-empty id, a `#`
/// separator, and a non-empty span.
fn parse_provenance_raw_id(provenance: &str) -> Option<&str> {
    let rest = provenance.strip_prefix("raw:")?;
    let (raw_id, span) = rest.split_once('#')?;
    if raw_id.is_empty() || span.is_empty() {
        return None;
    }
    Some(raw_id)
}

/// Streaming enumerator over graph assertions in
/// receipt-chain order.
///
/// Constructed by [`Spine::enumerate_assertions`]. Holds a
/// mutable borrow of the graph store so each assertion is
/// fetched lazily at yield time; the raw store and receipt
/// slice are borrowed immutably for scope resolution and
/// ordering. See that method for the full ordering,
/// filtering, and fail-closed semantics.
pub struct AssertionEnumeration<'a> {
    /// Graph store, borrowed mutably so `get` can be
    /// called per yield.
    graph: &'a mut GraphStore<SqliteStore>,
    /// Raw store, used to resolve provenance to a scope
    /// under a filter.
    raw: &'a RawStore,
    /// Receipt chain, walked in order to fix assertion
    /// ordering.
    receipts: &'a [Map<String, Value>],
    /// Optional scope filter; `None` yields every
    /// chain-named assertion.
    scope: Option<String>,
    /// Index of the next receipt to inspect.
    cursor: usize,
    /// Ids named by the current receipt that have not yet
    /// been yielded.
    pending: VecDeque<String>,
    /// Ids already yielded, so later receipts cannot
    /// duplicate them.
    seen: HashSet<String>,
    /// Set once iteration has ended (chain exhausted or a
    /// fail-closed error was yielded).
    finished: bool,
}

impl AssertionEnumeration<'_> {
    /// Whether `assertion` belongs to `scope` under the
    /// provenance rule: the provenance must parse as
    /// `raw:<raw_id>#<span>`, the raw record must exist,
    /// and its `scope` must equal `scope`. Any parse
    /// failure or missing record yields `false` (skipped
    /// under a filter).
    fn matches_scope(&self, assertion: &Assertion, scope: &str) -> bool {
        let raw_id = match parse_provenance_raw_id(&assertion.provenance) {
            Some(id) => id,
            None => return false,
        };
        match self.raw.get(raw_id) {
            Some(record) => record.scope == scope,
            None => false,
        }
    }
}

impl Iterator for AssertionEnumeration<'_> {
    type Item = Result<Assertion, SpineError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        loop {
            // Drain ids from the current receipt before
            // advancing the cursor.
            if let Some(id) = self.pending.pop_front() {
                if !self.seen.insert(id.clone()) {
                    continue;
                }
                let assertion = match self.graph.get(&id) {
                    Ok(Some(a)) => a,
                    Ok(None) => {
                        self.finished = true;
                        return Some(Err(SpineError::Store(format!(
                            "chain-named assertion {id} missing from graph store"
                        ))));
                    }
                    Err(e) => {
                        self.finished = true;
                        return Some(Err(SpineError::from(e)));
                    }
                };
                if let Some(scope) = &self.scope {
                    if !self.matches_scope(&assertion, scope) {
                        continue;
                    }
                }
                return Some(Ok(assertion));
            }
            // Current receipt exhausted; advance to the
            // next one.
            if self.cursor >= self.receipts.len() {
                self.finished = true;
                return None;
            }
            let env = &self.receipts[self.cursor];
            self.cursor += 1;
            for id in chain_assertion_ids(env) {
                self.pending.push_back(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mneme_raw::SourceKind;

    const KEY: [u8; 32] = [0x07; 32];

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mneme-spine-test-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn raw(text: &str) -> NewRawRecord {
        NewRawRecord {
            source_kind: SourceKind::Chat,
            speaker: "zack".into(),
            session_id: "s1".into(),
            ts_observed_ms: 1_000,
            ts_valid_ms: None,
            text: text.as_bytes().to_vec(),
            provenance_ref: "msg:1".into(),
            scope: "user".into(),
        }
    }

    /// THE WO-M02 acceptance proof, end to end.
    #[test]
    fn acceptance_round_trip_supersede_receipts() {
        let dir = tmpdir("acceptance");
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();

        // Write a raw record.
        let text = "Zack is allergic to shellfish";
        let rec = match spine.ingest(raw(text), "t1").unwrap() {
            IngestOutcome::Stored(r) => r,
            IngestOutcome::Replay(_) => panic!("first ingest must store"),
        };
        assert_eq!(spine.receipts().len(), 1);

        // Restart: raw reads back byte-identical, chain verifies on open.
        drop(spine);
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        assert_eq!(spine.get_raw(&rec.id).unwrap().text, text.as_bytes());

        // File an assertion citing it.
        let input = AssertionInput {
            subject: "zack".into(),
            predicate: "allergic_to".into(),
            object: Term::literal(serde_json::json!("shellfish")),
            state: State::Claimed,
            raw_id: rec.id.clone(),
            span: "21..30".into(),
            valid_from_ms: Some(1_000),
        };
        let a = spine.file_assertion(&input, "t2").unwrap();
        assert_eq!(a.state, State::Claimed);
        assert_eq!(a.provenance, format!("raw:{}#21..30", rec.id));
        assert_eq!(a.valid_from_ms, Some(1_000));
        assert_eq!(a.valid_to_ms, None);

        // Read back: the standing assertion at t=1500, with
        // state + provenance + interval attached.
        let hits = spine.lookup_current(1_500).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, a.id);

        // Replay of the same raw record: original registration,
        // nothing new stored, no new receipt.
        match spine.ingest(raw(text), "t2b").unwrap() {
            IngestOutcome::Replay(r) => assert_eq!(r.id, rec.id),
            IngestOutcome::Stored(_) => panic!("identical content must replay"),
        }
        assert_eq!(spine.raw_len(), 1);
        assert_eq!(spine.receipts().len(), 2);

        // Supersede it.
        let replacement = AssertionInput {
            state: State::Proven,
            span: "0..29".into(),
            ..input.clone()
        };
        let sup = spine.supersede(&a.id, &replacement, 2_000, "t3").unwrap();

        // Original still intact in the store, byte for byte.
        let orig = spine.get_assertion(&a.id).unwrap().unwrap();
        assert_eq!(orig, a);
        assert_eq!(orig.valid_to_ms, None);
        // Closed version: same content, interval closed.
        assert_eq!(sup.closed.valid_to_ms, Some(2_000));
        assert_eq!(sup.closed.subject, a.subject);
        assert_eq!(sup.closed.object, a.object);
        assert_eq!(sup.closed.provenance, a.provenance);
        // Successor linked.
        assert_eq!(sup.link.predicate, "supersedes");
        assert_eq!(sup.link.subject, Term::node(sup.successor.id.clone()));
        assert_eq!(sup.link.object, Term::node(a.id.clone()));
        assert_eq!(sup.successor.state, State::Proven);
        assert_eq!(sup.successor.valid_from_ms, Some(2_000));
        // Lineage: original + closed + successor.
        let lin = spine.lineage(&a.id).unwrap();
        assert_eq!(lin.len(), 3);
        assert!(lin.iter().any(|x| x.id == a.id));
        assert!(lin.iter().any(|x| x.id == sup.closed.id));
        assert!(lin.iter().any(|x| x.id == sup.successor.id));
        // Standing reads resolve: before the close, the closed
        // version stands; after, only the successor.
        let hits = spine.lookup_current(1_500).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, sup.closed.id);
        let hits = spine.lookup_current(2_500).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, sup.successor.id);
        assert_eq!(hits[0].state, State::Proven);

        // Both receipts (all three transitions) are in the
        // chain, and the chain verifies.
        assert_eq!(spine.receipts().len(), 3);
        let kinds: Vec<&str> = spine
            .receipts()
            .iter()
            .map(|e| e["payload"]["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            vec!["raw_stored", "assertion_filed", "assertion_superseded"]
        );
        spine.verify_receipts().unwrap();

        // Restart again: everything persists, chain re-verifies
        // on open, standing state is unchanged.
        drop(spine);
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        assert_eq!(spine.get_raw(&rec.id).unwrap().text, text.as_bytes());
        let hits = spine.lookup_current(2_500).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].state, State::Proven);
        spine.verify_receipts().unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn historical_erasure_receipts_still_verify() {
        // Chains written by the first build may contain the
        // retired `raw_erased` / `assertion_erased` kinds.
        // Verification is kind-agnostic (sig + seal +
        // prev_hash), so those chains remain valid history;
        // new chains simply never contain the kinds.
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("raw_erased".into()));
        payload.insert("record_id".into(), Value::String("abc".into()));
        let e1 = receipt::wrap_with(&KEY, "mneme-spine-test", "abc", "claimed", payload, receipt::GENESIS, "t0").unwrap();
        let seal = e1["seal"].as_str().unwrap().to_string();
        let mut payload2 = Map::new();
        payload2.insert("kind".into(), Value::String("assertion_erased".into()));
        payload2.insert("assertion_id".into(), Value::String("def".into()));
        let e2 = receipt::wrap_with(&KEY, "mneme-spine-test", "def", "claimed", payload2, &seal, "t1").unwrap();
        receipt::verify_chain_with(&KEY, &[e1, e2]).unwrap();
    }

    /// WO-FIX-2 acceptance: the head witness makes tail
    /// truncation detectable at open, by name.
    #[test]
    fn head_witness_detects_tail_truncation_on_open() {
        let src = tmpdir("witness-src");
        {
            let mut spine = Spine::open(&src, "mneme-spine-test", &KEY).unwrap();
            let rec = match spine.ingest(raw("fact one"), "t1").unwrap() {
                IngestOutcome::Stored(r) => r,
                _ => panic!(),
            };
            let input = AssertionInput {
                subject: "zack".into(),
                predicate: "likes".into(),
                object: Term::literal(serde_json::json!("tea")),
                state: State::Claimed,
                raw_id: rec.id.clone(),
                span: "0..4".into(),
                valid_from_ms: Some(100),
            };
            spine.file_assertion(&input, "t2").unwrap();
            assert_eq!(spine.receipts().len(), 2);
            assert_eq!(spine.witnesses().len(), 2, "one witness per receipt");
            spine.verify_witness().unwrap();
        }
        let copy_store = |dst: &PathBuf| {
            std::fs::create_dir_all(dst.join("raw")).unwrap();
            for (from, to) in [
                (src.join("receipts.jsonl"), dst.join("receipts.jsonl")),
                (
                    src.join("head-witness.jsonl"),
                    dst.join("head-witness.jsonl"),
                ),
                (
                    src.join("raw").join("records.jsonl"),
                    dst.join("raw").join("records.jsonl"),
                ),
                (src.join("graph.sqlite"), dst.join("graph.sqlite")),
            ] {
                std::fs::copy(from, to).unwrap();
            }
            for side in ["graph.sqlite-wal", "graph.sqlite-shm"] {
                let f = src.join(side);
                if f.exists() {
                    std::fs::copy(&f, dst.join(side)).unwrap();
                }
            }
        };
        let edit_lines = |p: &PathBuf, f: &dyn Fn(&mut Vec<String>)| {
            let mut lines: Vec<String> = std::fs::read_to_string(p)
                .unwrap()
                .lines()
                .map(|s| s.to_string())
                .collect();
            f(&mut lines);
            std::fs::write(p, lines.join("\n") + "\n").unwrap();
        };

        // Untampered copy: opens, witness verifies.
        let ok_dir = tmpdir("witness-ok");
        copy_store(&ok_dir);
        let spine = Spine::open(&ok_dir, "mneme-spine-test", &KEY).unwrap();
        spine.verify_witness().unwrap();
        drop(spine);

        // Tail truncation: drop the last receipt, keep the
        // witness — open refuses and names the truncation.
        let tail_dir = tmpdir("witness-tail");
        copy_store(&tail_dir);
        edit_lines(&tail_dir.join("receipts.jsonl"), &|lines| {
            lines.pop();
        });
        let err = Spine::open(&tail_dir, "mneme-spine-test", &KEY)
            .err()
            .expect("a tail-truncated chain must not open");
        assert!(
            err.to_string().contains("tail truncation"),
            "open error must name the truncation: {err}"
        );

        // Mid-chain drop: open refuses (chain linkage).
        let mid_dir = tmpdir("witness-mid");
        copy_store(&mid_dir);
        edit_lines(&mid_dir.join("receipts.jsonl"), &|lines| {
            lines.remove(0);
        });
        assert!(Spine::open(&mid_dir, "mneme-spine-test", &KEY).is_err());

        // Witness catch-up: drop the last WITNESS line
        // (the crash window — receipt synced, witness not).
        // Open succeeds and re-witnesses the head.
        let lag_dir = tmpdir("witness-lag");
        copy_store(&lag_dir);
        edit_lines(&lag_dir.join("head-witness.jsonl"), &|lines| {
            lines.pop();
        });
        let spine = Spine::open(&lag_dir, "mneme-spine-test", &KEY).unwrap();
        assert_eq!(spine.witnesses().len(), 2, "head re-witnessed on open");
        spine.verify_witness().unwrap();
        drop(spine);

        for d in [src, ok_dir, tail_dir, mid_dir, lag_dir] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// WO-FIX-5 acceptance: a raw record in the
    /// put-before-receipt window is flagged UNRECONCILED
    /// on open, stays listed, cannot be cited, the outcome
    /// is receipted exactly once per change, and an ingest
    /// of its exact content commits (heals) it.
    #[test]
    fn reconcile_flags_unreceipted_raw_refuses_citation_and_heals_on_ingest() {
        let dir = tmpdir("reconcile");
        let good = {
            let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
            match spine.ingest(raw("fact one"), "t1").unwrap() {
                IngestOutcome::Stored(r) => r,
                _ => panic!(),
            }
        };
        // Plant the crash-window state: a record put
        // directly into the raw store, no receipt.
        let orphan = {
            let mut raw_store = RawStore::open(&dir.join("raw")).unwrap();
            match raw_store
                .put(raw("Unreceipted evidence from the crash window"))
                .unwrap()
            {
                PutOutcome::Stored(r) => r,
                PutOutcome::Replay(_) => panic!("orphan must be fresh"),
            }
        };

        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        // Flagged by name; still held and listed.
        assert_eq!(spine.unreconciled_raw(), vec![orphan.id.clone()]);
        let report = spine.reconciliation();
        assert_eq!(report.raw_records, 2);
        assert_eq!(report.receipted_records, 1);
        assert_eq!(report.unreconciled, vec![orphan.id.clone()]);
        assert!(spine.get_raw(&orphan.id).is_some(), "never hidden");
        assert!(matches!(
            spine.get_raw_status(&orphan.id),
            Some(RawCitation::Unreconciled(_))
        ));
        assert!(matches!(
            spine.get_raw_status(&good.id),
            Some(RawCitation::Reconciled(_))
        ));
        assert!(!spine.is_reconciled(&orphan.id));
        assert!(spine.is_reconciled(&good.id));
        // Citations of the orphan are refused by name;
        // citations of the receipted record work as before.
        let orphan_input = AssertionInput {
            subject: "orphan".into(),
            predicate: "states".into(),
            object: Term::literal(serde_json::json!("citable without a receipt")),
            state: State::Claimed,
            raw_id: orphan.id.clone(),
            span: "0..20".into(),
            valid_from_ms: Some(1_000),
        };
        let err = spine
            .file_assertion(&orphan_input, "t2")
            .err()
            .expect("citation of an unreconciled record must be refused");
        assert!(matches!(err, SpineError::Unreconciled(_)), "{err:?}");
        assert!(err.to_string().contains(&orphan.id), "{err}");
        assert!(err.to_string().contains("unreconciled"), "{err}");
        let good_input = AssertionInput {
            raw_id: good.id.clone(),
            span: "0..4".into(),
            ..orphan_input.clone()
        };
        spine.file_assertion(&good_input, "t2").unwrap();
        // The outcome is receipted: exactly one
        // raw_reconcile receipt, naming the orphan.
        let reconciles: Vec<_> = spine
            .receipts()
            .iter()
            .filter(|e| e["payload"]["kind"] == "raw_reconcile")
            .collect();
        assert_eq!(reconciles.len(), 1);
        assert_eq!(
            reconciles[0]["payload"]["unreconciled"],
            serde_json::json!([orphan.id])
        );
        spine.verify_receipts().unwrap();
        let receipts_at_close = spine.receipts().len();
        drop(spine);

        // Reopen: same outcome, no new receipts appended.
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        assert_eq!(spine.receipts().len(), receipts_at_close);
        assert_eq!(spine.unreconciled_raw(), vec![orphan.id.clone()]);

        // Healing: an ingest of the orphan's exact content
        // is its committing event.
        match spine
            .ingest(raw("Unreceipted evidence from the crash window"), "t3")
            .unwrap()
        {
            IngestOutcome::Stored(r) => assert_eq!(r.id, orphan.id),
            IngestOutcome::Replay(_) => panic!("healing ingest must commit, not replay"),
        }
        assert!(spine.unreconciled_raw().is_empty());
        spine.file_assertion(&orphan_input, "t4").unwrap();
        drop(spine);

        // Reopen: reconciled, and the chain records the
        // closing (clean) outcome as a second reconcile
        // receipt.
        let spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        assert!(spine.unreconciled_raw().is_empty());
        let reconciles: Vec<_> = spine
            .receipts()
            .iter()
            .filter(|e| e["payload"]["kind"] == "raw_reconcile")
            .collect();
        assert_eq!(reconciles.len(), 2);
        assert_eq!(
            reconciles[1]["payload"]["unreconciled"],
            serde_json::json!([])
        );
        spine.verify_receipts().unwrap();
        drop(spine);

        // A clean store never grows reconcile receipts.
        let clean = tmpdir("reconcile-clean");
        {
            let mut spine = Spine::open(&clean, "mneme-spine-test", &KEY).unwrap();
            spine.ingest(raw("fact one"), "t1").unwrap();
        }
        let spine = Spine::open(&clean, "mneme-spine-test", &KEY).unwrap();
        assert_eq!(spine.receipts().len(), 1);
        assert!(spine
            .receipts()
            .iter()
            .all(|e| e["payload"]["kind"] != "raw_reconcile"));

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&clean);
    }

    #[test]
    fn assertion_requires_held_raw_citation() {
        let dir = tmpdir("citation");
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        let input = AssertionInput {
            subject: "zack".into(),
            predicate: "allergic_to".into(),
            object: Term::literal(serde_json::json!("shellfish")),
            state: State::Claimed,
            raw_id: "0".repeat(64),
            span: "0..1".into(),
            valid_from_ms: None,
        };
        assert!(spine.file_assertion(&input, "t1").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn double_supersede_refused_and_erasure_is_refused() {
        let dir = tmpdir("erasure");
        let mut spine = Spine::open(&dir, "mneme-spine-test", &KEY).unwrap();
        let rec = match spine.ingest(raw("zack likes tea"), "t1").unwrap() {
            IngestOutcome::Stored(r) => r,
            _ => panic!(),
        };
        let input = AssertionInput {
            subject: "zack".into(),
            predicate: "likes".into(),
            object: Term::literal(serde_json::json!("tea")),
            state: State::Claimed,
            raw_id: rec.id.clone(),
            span: "0..14".into(),
            valid_from_ms: Some(100),
        };
        let a = spine.file_assertion(&input, "t2").unwrap();
        let replacement = AssertionInput {
            object: Term::literal(serde_json::json!("coffee")),
            ..input.clone()
        };
        spine.supersede(&a.id, &replacement, 200, "t3").unwrap();
        // Superseding the retired original again is refused.
        assert!(spine.supersede(&a.id, &replacement, 300, "t4").is_err());
        // Erasure-shaped calls: typed refusal at both layers,
        // nothing hidden, nothing deleted, no receipt appended.
        let receipts_before = spine.receipts().len();
        assert!(matches!(
            spine.erase_assertion(&a.id, "t5"),
            Err(SpineError::ErasureRefused(_))
        ));
        assert!(spine.get_assertion(&a.id).unwrap().is_some());
        assert!(matches!(
            spine.erase_raw(&rec.id, "t7"),
            Err(SpineError::ErasureRefused(_))
        ));
        assert!(spine.get_raw(&rec.id).is_some());
        assert_eq!(spine.receipts().len(), receipts_before);
        // Re-ingest of the same content is an ordinary replay.
        assert!(matches!(
            spine.ingest(raw("zack likes tea"), "t8"),
            Ok(IngestOutcome::Replay(_))
        ));
        spine.verify_receipts().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
