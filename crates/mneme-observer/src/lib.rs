//! mneme-observer — the read-only observer for the memory system.
//!
//! It sees everything and has no hands. Every public function in
//! this crate does exactly one of three things: read a store or a
//! source, verify what was read against its own hashes and
//! chains, or report findings as data. There is no function that
//! files, supersedes, grants, seals, or writes — the observer
//! holds no such capability, in its API or in its implementation:
//! files are opened read-only, databases are opened with the
//! read-only flag, and report values are returned to the caller
//! (printing or persisting a report is the caller's act, never
//! this crate's).
//!
//! Role: this crate is the RFC-003 v2 Security Kernel
//! (~/workspace/rfc/RFC-003-v2-security-kernel.md, 2026-10-12)
//! `auditor` role built as a component — §2.3 freezes the role
//! in canon: may do "read everything", may never do "write
//! anything". §2.3.1 compartmentalization gives the auditor the
//! clearance no other role holds (an executor sees only its
//! task contract, a verifier the contract plus evidence) —
//! which is why the full-graph read surface exists only here,
//! and why it is paired with the total absence of hands.
//! §2.3.3 absolute blindness binds doers; the observer is not a
//! doer: it activates no session, holds no token, addresses no
//! other component, and dispatches nothing — its reports are
//! data returned to its caller. The relevance-scoped ancestor
//! is the Auditor Memory Pack (Drive, 2026-03-18): an auditor
//! watching all output and verifying it; this crate is that
//! role with the hands removed entirely (the Pack's auditor
//! still appended its own logs).
//!
//! Sources are read at 100% and mutated never. Verification
//! surfaces are: the spine receipt chain (the estate
//! `lucidota-receipt/1` envelope chain, verified with the
//! caller-supplied key) together with its chain-head
//! witnesses (WO-FIX-2: the height + head-seal commitment
//! that makes tail truncation detectable), raw-record content hashes, the
//! raw-vs-chain reconciliation (WO-FIX-5: held raw records
//! cross-checked against the `raw_stored` receipts that
//! commit them — a record no receipt commits is reported
//! UNRECONCILED by id), graph-store
//! invariants (provenance present, intervals sane), generic
//! SQLite integrity for any read-only database view, the
//! append-only ledger file's sequence structure, and projection
//! manifests (Amendment 01: field completeness plus hash
//! self-consistency).

use mneme_raw::{NewRawRecord, RawRecord};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// One observed problem. Empty findings = the check passed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub check: String,
    pub detail: String,
}

/// Receipt-chain verification outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChainReport {
    pub envelopes: usize,
    pub ok: bool,
    pub first_error: Option<String>,
    pub head_seal: Option<String>,
    pub kinds: BTreeMap<String, usize>,
}

/// Chain-head witness verification outcome (WO-FIX-2). The
/// witness is the spine's external head commitment: a chain
/// of `lucidota-receipt/1` envelopes in `head-witness.jsonl`
/// committing to the receipt chain's height and head seal.
/// It is what makes tail truncation — a dropped last
/// receipt leaving a perfectly valid shorter chain —
/// detectable at all (M17 attack #12).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WitnessReport {
    /// A witness file was present next to the chain.
    pub present: bool,
    /// Witness envelopes read.
    pub envelopes: usize,
    pub ok: bool,
    /// The latest witnessed chain height, if any witness
    /// verified.
    pub witnessed_height: Option<usize>,
    /// The head seal the latest witness commits to.
    pub witnessed_head_seal: Option<String>,
    /// Receipt envelopes actually present in the chain.
    pub chain_envelopes: usize,
    pub first_error: Option<String>,
}

/// Raw-record audit outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RawAudit {
    pub records: usize,
    pub id_verified: usize,
    pub id_mismatches: Vec<String>,
    pub duplicate_ids: usize,
    pub empty_provenance: usize,
    pub unparseable_lines: Vec<usize>,
    pub ok: bool,
}

/// Graph-database audit outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GraphAudit {
    pub assertions: usize,
    pub nodes: usize,
    pub states: BTreeMap<String, usize>,
    pub supersedes_links: usize,
    pub empty_provenance: usize,
    pub interval_violations: usize,
    pub ok: bool,
    pub error: Option<String>,
}

/// Generic read-only SQLite inspection outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DatabaseReport {
    pub integrity: String,
    pub tables: BTreeMap<String, usize>,
    pub ok: bool,
    pub error: Option<String>,
}

/// Ledger-file structural verification outcome. The ledger's
/// chain is its sequence: post-repair, an entry's seq equals its
/// physical line number; historical anomalies are reported as
/// counts, never smoothed over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LedgerReport {
    pub lines: usize,
    pub parsed: usize,
    pub unparseable_lines: Vec<usize>,
    pub seq_present: usize,
    pub seq_missing: usize,
    pub seq_line_mismatches: usize,
    pub first_seq: Option<i64>,
    pub last_seq: Option<i64>,
    pub truncated_view: bool,
    pub ok: bool,
}

/// Projection-manifest audit outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ManifestAudit {
    pub fields_present: Vec<String>,
    pub fields_missing: Vec<String>,
    pub hash_field: Option<String>,
    pub hash_matches_canonical: Option<bool>,
    pub ok: bool,
}

/// Raw-vs-chain reconciliation outcome (WO-FIX-5): the raw
/// records a store holds, cross-checked against the
/// `raw_stored` receipts that commit their arrival. A held
/// record with no committing receipt is UNRECONCILED — the
/// put-before-receipt crash window of M17 attack #13. The
/// record is reported by id, never hidden.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReconcileReport {
    pub raw_records: usize,
    pub raw_stored_receipts: usize,
    pub unreconciled: Vec<String>,
    pub ok: bool,
}

/// Composite report over one spine store directory.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreReport {
    pub chain: ChainReport,
    pub witness: WitnessReport,
    pub raw: RawAudit,
    pub reconcile: ReconcileReport,
    pub graph: GraphAudit,
    pub ok: bool,
}

/// The crate's role, in the canon's own words (RFC-003 §2.3).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoleAttestation {
    pub role: &'static str,
    pub may_do: &'static str,
    pub may_never_do: &'static str,
    pub canon: &'static str,
}

/// Attest the role this crate implements: RFC-003 §2.3's
/// `auditor` — read everything, write anything (never).
pub fn role_attestation() -> RoleAttestation {
    RoleAttestation {
        role: "auditor",
        may_do: "read everything",
        may_never_do: "write anything",
        canon: "RFC-003 v2 Security Kernel, section 2.3 (roles frozen in canon)",
    }
}

/// What one public function of this crate does. Every entry is
/// read, verify, or report — the complete capability surface.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capability {
    pub function: &'static str,
    pub kind: &'static str,
}

fn finding(check: &str, detail: String) -> Finding {
    Finding {
        check: check.to_string(),
        detail,
    }
}

/// The complete public capability surface of this crate, as
/// data. There is no write-shaped entry; there never will be.
pub fn capability_audit() -> Vec<Capability> {
    let rows: &[(&str, &str)] = &[
        ("role_attestation", "report"),
        ("capability_audit", "report"),
        ("verify_receipt_envelopes", "verify"),
        ("verify_receipt_chain", "verify"),
        ("verify_chain_head_witness", "verify"),
        ("audit_raw_records", "verify"),
        ("audit_raw_reconciliation", "verify"),
        ("audit_graph_database", "verify"),
        ("inspect_database", "verify"),
        ("verify_ledger_file", "verify"),
        ("audit_projection_manifest", "verify"),
        ("observe_spine_store", "verify"),
        ("store_findings", "report"),
    ];
    rows.iter()
        .map(|(function, kind)| Capability { function, kind })
        .collect()
}

/// Verify an in-memory sequence of receipt envelopes against
/// `key`: every envelope's signature, seal, and payload hash,
/// plus the prev-hash linkage of the whole chain.
pub fn verify_receipt_envelopes(envs: &[Map<String, Value>], key: &[u8]) -> ChainReport {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for e in envs {
        let kind = e
            .get("payload")
            .and_then(|p| p.get("kind"))
            .and_then(|k| k.as_str())
            .unwrap_or("<none>")
            .to_string();
        *kinds.entry(kind).or_insert(0) += 1;
    }
    let head_seal = envs
        .last()
        .and_then(|e| e.get("seal"))
        .and_then(|s| s.as_str())
        .map(|s| s.to_string());
    match mneme_spine::receipt::verify_chain_with(key, envs) {
        Ok(()) => ChainReport {
            envelopes: envs.len(),
            ok: true,
            first_error: None,
            head_seal,
            kinds,
        },
        Err(m) => ChainReport {
            envelopes: envs.len(),
            ok: false,
            first_error: Some(m),
            head_seal,
            kinds,
        },
    }
}

/// Read an envelope file (one envelope JSON per line),
/// read-only. A line that does not parse is an error, not
/// a skipped line.
fn read_envelope_file(path: &Path) -> Result<Vec<Map<String, Value>>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut envs: Vec<Map<String, Value>> = Vec::new();
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("read line {}: {e}", i + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            Ok(Value::Object(m)) => envs.push(m),
            _ => return Err(format!("line {} is not an envelope object", i + 1)),
        }
    }
    Ok(envs)
}

/// Read a receipts file (one envelope JSON per line) and verify
/// the chain end to end. The file is opened read-only; a line
/// that does not parse is itself a finding, reported in
/// `first_error`.
pub fn verify_receipt_chain(path: &Path, key: &[u8]) -> ChainReport {
    let empty = |msg: String| ChainReport {
        envelopes: 0,
        ok: false,
        first_error: Some(msg),
        head_seal: None,
        kinds: BTreeMap::new(),
    };
    match read_envelope_file(path) {
        Ok(envs) => verify_receipt_envelopes(&envs, key),
        Err(m) => empty(m),
    }
}

/// Verify a receipt chain against its chain-head witnesses
/// (WO-FIX-2): read `receipts_path` and `witness_path`
/// read-only and cross-check them. The witness chain must
/// itself verify (signature, seal, linkage, well-formed
/// commitments), and the receipt chain must reach the
/// witnessed height with the witnessed head seal. A chain
/// shorter than the witnessed height fails with an error
/// naming the tail truncation and the missing count. A
/// chain LONGER than the witnessed height is the benign
/// crash window (receipt synced, witness not) and passes,
/// with both heights reported so the caller can see the
/// witness lag. No witness file beside a non-empty chain
/// is a failure: the chain's completeness is unwitnessed.
/// No witness file beside an EMPTY chain passes — nothing
/// has been committed, so nothing can have been lost.
pub fn verify_chain_head_witness(
    receipts_path: &Path,
    witness_path: &Path,
    key: &[u8],
) -> WitnessReport {
    let base = WitnessReport {
        present: false,
        envelopes: 0,
        ok: false,
        witnessed_height: None,
        witnessed_head_seal: None,
        chain_envelopes: 0,
        first_error: None,
    };
    let envs = match read_envelope_file(receipts_path) {
        Ok(e) => e,
        Err(m) => {
            return WitnessReport {
                first_error: Some(format!("receipt chain unreadable: {m}")),
                ..base
            }
        }
    };
    let mut report = WitnessReport {
        chain_envelopes: envs.len(),
        ..base
    };
    if !witness_path.exists() {
        if envs.is_empty() {
            report.ok = true;
        } else {
            report.first_error = Some(format!(
                "chain head witness absent: {} not found beside a {}-envelope chain — \
                 the chain's completeness is unwitnessed",
                witness_path.display(),
                envs.len()
            ));
        }
        return report;
    }
    report.present = true;
    let witnesses = match read_envelope_file(witness_path) {
        Ok(w) => w,
        Err(m) => {
            report.first_error = Some(format!("witness chain unreadable: {m}"));
            return report;
        }
    };
    report.envelopes = witnesses.len();
    match mneme_spine::receipt::witnessed_head(key, &witnesses) {
        Ok(Some((height, head_seal))) => {
            report.witnessed_height = Some(height as usize);
            report.witnessed_head_seal = Some(head_seal);
        }
        Ok(None) => {}
        Err(m) => {
            report.first_error = Some(m);
            return report;
        }
    }
    match mneme_spine::receipt::verify_against_witness(key, &envs, &witnesses) {
        Ok(()) => {
            report.ok = true;
            report
        }
        Err(m) => {
            report.first_error = Some(m);
            report
        }
    }
}

/// Audit a raw-record file: every line must parse as a record,
/// every record's id must recompute from its content, ids must
/// be unique, and provenance must be non-empty.
pub fn audit_raw_records(path: &Path) -> RawAudit {
    let mut audit = RawAudit {
        records: 0,
        id_verified: 0,
        id_mismatches: Vec::new(),
        duplicate_ids: 0,
        empty_provenance: 0,
        unparseable_lines: Vec::new(),
        ok: false,
    };
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return audit,
    };
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        let rec: RawRecord = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(_) => {
                if audit.unparseable_lines.len() < 20 {
                    audit.unparseable_lines.push(i + 1);
                }
                continue;
            }
        };
        audit.records += 1;
        *seen.entry(rec.id.clone()).or_insert(0) += 1;
        if rec.provenance_ref.trim().is_empty() {
            audit.empty_provenance += 1;
        }
        let new = NewRawRecord {
            source_kind: rec.source_kind,
            speaker: rec.speaker.clone(),
            session_id: rec.session_id.clone(),
            ts_observed_ms: rec.ts_observed_ms,
            ts_valid_ms: rec.ts_valid_ms,
            text: rec.text.clone(),
            provenance_ref: rec.provenance_ref.clone(),
            scope: rec.scope.clone(),
        };
        if new.content_id() == rec.id {
            audit.id_verified += 1;
        } else if audit.id_mismatches.len() < 20 {
            audit.id_mismatches.push(rec.id.clone());
        }
    }
    audit.duplicate_ids = seen.values().filter(|c| **c > 1).count();
    audit.ok = audit.id_mismatches.is_empty()
        && audit.duplicate_ids == 0
        && audit.empty_provenance == 0
        && audit.unparseable_lines.is_empty();
    audit
}

/// Reconcile a spine store's raw layer against its receipt
/// chain (WO-FIX-5): every raw record id held in
/// `raw/records.jsonl` must be committed by a `raw_stored`
/// receipt in `receipts.jsonl`. Held ids with no committing
/// receipt are returned as UNRECONCILED, by id. Read-only:
/// both files are only read; unparseable raw lines are the
/// raw audit's finding, not this check's, and are skipped
/// here (they cannot be matched to an id).
pub fn audit_raw_reconciliation(dir: &Path) -> ReconcileReport {
    let mut held: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if let Ok(file) = std::fs::File::open(dir.join("raw").join("records.jsonl")) {
        for line in BufReader::new(file).lines() {
            let Ok(line) = line else { continue };
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(rec) = serde_json::from_str::<RawRecord>(&line) {
                held.insert(rec.id);
            }
        }
    }
    let mut raw_stored_receipts = 0usize;
    let mut receipted: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if let Ok(envs) = read_envelope_file(&dir.join("receipts.jsonl")) {
        for e in &envs {
            let payload = e.get("payload");
            if payload.and_then(|p| p.get("kind")).and_then(|k| k.as_str()) == Some("raw_stored") {
                raw_stored_receipts += 1;
                if let Some(id) = payload
                    .and_then(|p| p.get("record_id"))
                    .and_then(|v| v.as_str())
                {
                    receipted.insert(id.to_string());
                }
            }
        }
    }
    let unreconciled: Vec<String> = held.difference(&receipted).cloned().collect();
    ReconcileReport {
        raw_records: held.len(),
        raw_stored_receipts,
        ok: unreconciled.is_empty(),
        unreconciled,
    }
}

fn open_readonly_db(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("open read-only {}: {e}", path.display()))
}

/// Inspect any SQLite database through a read-only connection:
/// integrity check plus per-table row counts.
pub fn inspect_database(path: &Path) -> DatabaseReport {
    let conn = match open_readonly_db(path) {
        Ok(c) => c,
        Err(m) => {
            return DatabaseReport {
                integrity: String::new(),
                tables: BTreeMap::new(),
                ok: false,
                error: Some(m),
            }
        }
    };
    inspect_connection(&conn)
}

fn inspect_connection(conn: &Connection) -> DatabaseReport {
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap_or_else(|e| format!("integrity_check failed: {e}"));
    let mut tables: BTreeMap<String, usize> = BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
    {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for n in rows.flatten() {
                if !n.starts_with("sqlite_") {
                    names.push(n);
                }
            }
        }
    }
    for name in names {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM \"{name}\""), [], |r| {
                r.get(0)
            })
            .unwrap_or(-1);
        tables.insert(name, count.max(0) as usize);
    }
    DatabaseReport {
        ok: integrity == "ok",
        integrity,
        tables,
        error: None,
    }
}

/// Audit a graph-store database (read-only): assertion and node
/// counts, state distribution, supersession links, and the
/// invariants that no assertion lacks provenance and no closed
/// interval ends before it begins.
pub fn audit_graph_database(path: &Path) -> GraphAudit {
    let mut audit = GraphAudit {
        assertions: 0,
        nodes: 0,
        states: BTreeMap::new(),
        supersedes_links: 0,
        empty_provenance: 0,
        interval_violations: 0,
        ok: false,
        error: None,
    };
    let conn = match open_readonly_db(path) {
        Ok(c) => c,
        Err(m) => {
            audit.error = Some(m);
            return audit;
        }
    };
    let base = inspect_connection(&conn);
    if !base.ok {
        audit.error = Some(format!("integrity_check: {}", base.integrity));
        return audit;
    }
    audit.assertions = base.tables.get("assertions").copied().unwrap_or(0);
    audit.nodes = base.tables.get("nodes").copied().unwrap_or(0);
    if let Ok(mut stmt) = conn.prepare("SELECT state, COUNT(*) FROM assertions GROUP BY state") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for (state, count) in rows.flatten() {
                audit.states.insert(state, count.max(0) as usize);
            }
        }
    }
    audit.supersedes_links = conn
        .query_row(
            "SELECT COUNT(*) FROM assertions WHERE predicate = 'supersedes'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    audit.empty_provenance = conn
        .query_row(
            "SELECT COUNT(*) FROM assertions WHERE provenance = '' OR provenance = '\"\"'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    audit.interval_violations = conn
        .query_row(
            "SELECT COUNT(*) FROM assertions WHERE valid_to_ms IS NOT NULL \
             AND valid_from_ms IS NOT NULL AND valid_to_ms < valid_from_ms",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as usize;
    audit.ok = audit.empty_provenance == 0 && audit.interval_violations == 0;
    audit
}

/// Verify the append-only ledger file's structure: every line
/// parses, and sequence numbers are accounted for — present,
/// missing, or disagreeing with the physical line number (the
/// post-repair invariant). `limit` bounds the view to the first
/// N lines (a spot check); `None` reads the whole file.
pub fn verify_ledger_file(path: &Path, limit: Option<usize>) -> LedgerReport {
    let mut report = LedgerReport {
        lines: 0,
        parsed: 0,
        unparseable_lines: Vec::new(),
        seq_present: 0,
        seq_missing: 0,
        seq_line_mismatches: 0,
        first_seq: None,
        last_seq: None,
        truncated_view: limit.is_some(),
        ok: false,
    };
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return report,
    };
    for (i, line) in BufReader::new(file).lines().enumerate() {
        if let Some(n) = limit {
            if i >= n {
                break;
            }
        }
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        report.lines += 1;
        let value: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                if report.unparseable_lines.len() < 20 {
                    report.unparseable_lines.push(i + 1);
                }
                continue;
            }
        };
        report.parsed += 1;
        match value.get("seq").and_then(|s| s.as_i64()) {
            Some(seq) => {
                report.seq_present += 1;
                if report.first_seq.is_none() {
                    report.first_seq = Some(seq);
                }
                report.last_seq = Some(seq);
                if seq != (i + 1) as i64 {
                    report.seq_line_mismatches += 1;
                }
            }
            None => report.seq_missing += 1,
        }
    }
    report.ok = report.unparseable_lines.is_empty() && report.seq_line_mismatches == 0;
    report
}

/// Audit a projection manifest (Amendment 01): the request must
/// name its reader, task, anchors, layers, depth, as-of, and
/// state ceiling; when a hash field is present it must be a
/// 64-hex digest, and when it is named `request_hash` over a
/// `request` object it is recomputed against the canonical
/// serialization and compared.
pub fn audit_projection_manifest(manifest: &Value) -> ManifestAudit {
    let mut audit = ManifestAudit {
        fields_present: Vec::new(),
        fields_missing: Vec::new(),
        hash_field: None,
        hash_matches_canonical: None,
        ok: false,
    };
    let obj = manifest.as_object();
    let request = obj
        .and_then(|o| o.get("request"))
        .filter(|r| r.is_object())
        .unwrap_or(manifest);
    let req = request.as_object();
    let required: &[(&str, &[&str])] = &[
        ("reader", &["reader", "reader_handle", "identity"]),
        ("task", &["task"]),
        ("anchors", &["anchors"]),
        ("layers", &["layers"]),
        ("depth", &["depth", "max_depth"]),
        ("as_of", &["as_of", "as_of_ms"]),
        ("state_ceiling", &["state_ceiling", "max_state"]),
    ];
    for (name, alternates) in required {
        let present = req
            .map(|r| alternates.iter().any(|a| r.contains_key(*a)))
            .unwrap_or(false);
        if present {
            audit.fields_present.push(name.to_string());
        } else {
            audit.fields_missing.push(name.to_string());
        }
    }
    let hash = obj
        .and_then(|o| o.get("request_hash"))
        .or_else(|| obj.and_then(|o| o.get("manifest_hash")))
        .and_then(|h| h.as_str())
        .map(|s| s.to_string());
    if let Some(h) = hash {
        let well_formed = h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit());
        audit.hash_field = Some(if well_formed {
            "well-formed".to_string()
        } else {
            "malformed".to_string()
        });
        if well_formed {
            if let Some(r) = obj.and_then(|o| o.get("request")) {
                if let Ok(canonical) = mneme_spine::receipt::canonical(r) {
                    let recomputed = hex::encode(Sha256::digest(canonical.as_bytes()));
                    audit.hash_matches_canonical = Some(recomputed == h);
                }
            }
        }
    }
    audit.ok = audit.fields_missing.is_empty()
        && audit.hash_matches_canonical != Some(false)
        && audit.hash_field.as_deref() != Some("malformed");
    audit
}

/// Observe one spine store directory end to end: its receipt
/// chain, its raw records, and its graph database — read,
/// verified, reported. Nothing in the store is opened writable,
/// and the store's own open path (which verifies on open) is
/// never invoked: observation must not need the store's
/// cooperation.
pub fn observe_spine_store(dir: &Path, key: &[u8]) -> StoreReport {
    let chain = verify_receipt_chain(&dir.join("receipts.jsonl"), key);
    let witness = verify_chain_head_witness(
        &dir.join("receipts.jsonl"),
        &dir.join("head-witness.jsonl"),
        key,
    );
    let raw = audit_raw_records(&dir.join("raw").join("records.jsonl"));
    let reconcile = audit_raw_reconciliation(dir);
    let graph = audit_graph_database(&dir.join("graph.sqlite"));
    StoreReport {
        ok: chain.ok && witness.ok && raw.ok && reconcile.ok && graph.ok,
        chain,
        witness,
        raw,
        reconcile,
        graph,
    }
}

/// Collect findings from a store report as a flat list, for
/// callers that render reports as findings rather than structs.
pub fn store_findings(report: &StoreReport) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    if !report.chain.ok {
        out.push(finding(
            "receipt_chain",
            report
                .chain
                .first_error
                .clone()
                .unwrap_or_else(|| "chain verification failed".to_string()),
        ));
    }
    if !report.witness.ok {
        out.push(finding(
            "chain_head_witness",
            report
                .witness
                .first_error
                .clone()
                .unwrap_or_else(|| "chain head witness verification failed".to_string()),
        ));
    }
    if !report.raw.ok {
        out.push(finding(
            "raw_records",
            format!(
                "{} records, {} id-verified, {} mismatches, {} duplicates, {} unparseable",
                report.raw.records,
                report.raw.id_verified,
                report.raw.id_mismatches.len(),
                report.raw.duplicate_ids,
                report.raw.unparseable_lines.len()
            ),
        ));
    }
    if !report.reconcile.ok {
        out.push(finding(
            "raw_reconcile",
            format!(
                "{} raw record(s) held with no committing raw_stored receipt \
                 (unreconciled): {}",
                report.reconcile.unreconciled.len(),
                report.reconcile.unreconciled.join(", ")
            ),
        ));
    }
    if !report.graph.ok {
        out.push(finding(
            "graph_database",
            report
                .graph
                .error
                .clone()
                .unwrap_or_else(|| "graph invariant violation".to_string()),
        ));
    }
    out
}
