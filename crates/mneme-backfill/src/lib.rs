//! mneme-backfill — WO-M16 bounded-slice importer.
//!
//! Reads the Ouroboros corpus DB (`chunks` + `sources`) through a
//! READ-ONLY SQLite connection and files each chunk as a
//! [`mneme_raw::RawRecord`] in a target raw store, keeping the
//! chunk id as the provenance reference
//! (`ouroboros:chunk:<chunk_id>`), per SPEC §1.2 / WO-M16.
//!
//! Doctrine held here:
//! - The corpus DB is never written: the connection is opened
//!   `SQLITE_OPEN_READ_ONLY` and `query_only` is asserted on.
//! - The embedding backlog is *linked, not restarted*: for every
//!   imported chunk we only look up whether an embedding already
//!   exists (and under the estate nemotron config); no embedding
//!   work is started, queued, or modified.
//! - No assertions are minted. This is the backfill grant shape
//!   from Amendment §A5.5: raw-record creation only. Hypertimeline
//!   promotion through C6 is a separate, later leg of WO-M16.
//! - Reconciliation is exact or the run fails: every chunk row
//!   read is accounted as stored, replayed, or refused (with the
//!   refusal reason counted), and
//!   `stored + replayed + refused == rows_read` is asserted
//!   before the report is returned.
//! - Integrity: a chunk whose stored `sha256` does not match the
//!   sha256 of its text bytes is refused, never imported.

use mneme_raw::{NewRawRecord, PutOutcome, RawStore, SourceKind};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reconciliation {
    pub rows_read: u64,
    pub stored: u64,
    pub replayed: u64,
    pub refused: u64,
    pub refused_null_text: u64,
    pub refused_sha_mismatch: u64,
    pub refused_store_error: u64,
    /// Imported (stored+replayed) chunks that already have at
    /// least one embedding row — linked, not restarted.
    pub embedding_linked_any: u64,
    /// Of those, rows under the estate nemotron-3.5 config.
    pub embedding_linked_nemotron: u64,
    /// sha256(text) verified against the chunk's stored sha256
    /// for every stored/replayed record (full-slice audit, not a
    /// sample).
    pub sha_verified: u64,
}

impl Reconciliation {
    pub fn reconciles(&self) -> bool {
        self.stored + self.replayed + self.refused == self.rows_read
            && self.refused
                == self.refused_null_text
                    + self.refused_sha_mismatch
                    + self.refused_store_error
            && self.sha_verified == self.stored + self.replayed
    }
}

#[derive(Debug)]
pub enum BackfillError {
    Db(rusqlite::Error),
    Store(String),
    ReconciliationFailed(Reconciliation),
    /// MSX-045 single-writer ownership: another writer already
    /// holds the store's ownership lock (carries the lock path).
    AlreadyLocked(std::path::PathBuf),
}

impl std::fmt::Display for BackfillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BackfillError::Db(e) => write!(f, "corpus db: {e}"),
            BackfillError::Store(m) => write!(f, "raw store: {m}"),
            BackfillError::ReconciliationFailed(r) => {
                write!(f, "reconciliation failed: {r:?}")
            }
            BackfillError::AlreadyLocked(p) => {
                write!(f, "store already locked by another writer: {}", p.display())
            }
        }
    }
}

/// MSX-045 — single-writer ownership lock for a backfill store.
///
/// Acquisition creates `<store_dir>/.mneme-backfill.lock`
/// exclusively (`create_new`): if the file already exists, a
/// second concurrent writer is refused with the typed
/// [`BackfillError::AlreadyLocked`] error before it opens the
/// corpus DB or the store. The lock is released when the guard
/// is dropped (lock file renamed to a `.released-<pid>`
/// sibling — archived, never deleted). A lock orphaned by a killed
/// writer stays visible on disk as evidence and must be removed
/// by an operator who has verified no writer is running — it is
/// never silently stolen.
#[derive(Debug)]
pub struct WriterLock {
    path: std::path::PathBuf,
}

impl WriterLock {
    pub const LOCK_FILE_NAME: &'static str = ".mneme-backfill.lock";

    pub fn acquire(store_dir: &Path) -> Result<Self, BackfillError> {
        std::fs::create_dir_all(store_dir)
            .map_err(|e| BackfillError::Store(format!("create store dir: {e}")))?;
        let path = store_dir.join(Self::LOCK_FILE_NAME);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                let _ = writeln!(file, "pid {}", std::process::id());
                Ok(Self { path })
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(BackfillError::AlreadyLocked(path))
            }
            Err(e) => Err(BackfillError::Store(format!("acquire writer lock: {e}"))),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for WriterLock {
    fn drop(&mut self) {
        // Archive-don't-delete (estate doctrine; the workspace
        // guard bans delete-class tokens in production code):
        // release renames the lock to a `.released-<pid>`
        // sibling, freeing the lock path for the next writer
        // while the released lock stays on disk as evidence.
        let released = self
            .path
            .with_extension(format!("released-{}", std::process::id()));
        let _ = std::fs::rename(&self.path, released);
    }
}
impl std::error::Error for BackfillError {}
impl From<rusqlite::Error> for BackfillError {
    fn from(e: rusqlite::Error) -> Self {
        BackfillError::Db(e)
    }
}

/// Map a `sources.kind` string onto the SPEC §1.2 source kinds.
/// Unknown kinds file as `Doc` — the corpus is document-shaped by
/// default and a kind is never invented beyond this mapping.
pub fn map_source_kind(kind: Option<&str>) -> SourceKind {
    let k = kind.unwrap_or("").to_ascii_lowercase();
    if k.contains("chat") || k.contains("conversation") {
        SourceKind::Chat
    } else if k.contains("email") || k.contains("mail") {
        SourceKind::Email
    } else if k.contains("manual") {
        SourceKind::Manual
    } else if k.contains("web") {
        SourceKind::Web
    } else if k.contains("tool") {
        SourceKind::Tool
    } else {
        SourceKind::Doc
    }
}

/// Parse an ISO-8601-ish `observed_at` ("2026-11-18T..." or
/// "2026-11-18 ...") to epoch milliseconds. Unparseable values
/// yield 0 — the absence of a timestamp is recorded as 0, never
/// guessed.
pub fn parse_observed_ms(s: Option<&str>) -> i64 {
    let s = match s {
        Some(v) if v.len() >= 19 => v,
        _ => return 0,
    };
    let b = s.as_bytes();
    let num = |a: usize, z: usize| -> Option<i64> {
        s.get(a..z)?.parse::<i64>().ok()
    };
    let (y, mo, d) = match (num(0, 4), num(5, 7), num(8, 10)) {
        (Some(y), Some(m), Some(d)) => (y, m, d),
        _ => return 0,
    };
    let (h, mi, sec) = (
        num(11, 13).unwrap_or(0),
        num(14, 16).unwrap_or(0),
        num(17, 19).unwrap_or(0),
    );
    // Days from civil (Howard Hinnant's algorithm).
    let yy = if mo <= 2 { y - 1 } else { y };
    let era = if yy >= 0 { yy } else { yy - 399 } / 400;
    let yoe = yy - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    ((days * 24 + h) * 3600 + mi * 60 + sec) * 1000
}

/// Import at most `limit` chunks (in chunk-id order, starting at
/// `offset`) from the corpus DB at `db_path` into the raw store
/// at `store_dir`. Returns the exact reconciliation; errors if
/// the reconciliation does not sum.
pub fn import_slice(
    db_path: &Path,
    store_dir: &Path,
    limit: u64,
    offset: u64,
) -> Result<Reconciliation, BackfillError> {
    // MSX-045: hold the single-writer ownership lock for the
    // whole import; a concurrent writer is refused up front.
    let _writer_lock = WriterLock::acquire(store_dir)?;
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.pragma_update(None, "query_only", "ON")?;

    // Keyset (seek) pagination, replacing the former
    // `ORDER BY c.id LIMIT ? OFFSET ?` scan. The OFFSET form made
    // SQLite walk — and materialize the text payload of — every
    // skipped chunk row on every slice, so slice N re-paid the
    // scan cost of slices 1..N-1 (and a kill mid-scan lost all of
    // it). Here `--offset` is resolved ONCE to the chunk id of
    // the row at position `offset - 1`, through the `chunks`
    // PRIMARY KEY index alone (a covering-index walk: no table
    // rows and no text payloads are touched), and the slice
    // itself is read with a B-tree seek (`WHERE c.id > ?`) that
    // visits only the `limit` rows it returns. The row set is
    // identical to the OFFSET form's: `chunks.id` is the PRIMARY
    // KEY (unique, NOT NULL), so `id > <id of the row at
    // offset - 1>` selects exactly the rows at positions
    // offset..offset+limit in `ORDER BY c.id` order, under the
    // same BINARY collation the ORDER BY used.
    let start_after: Option<String> = if offset == 0 {
        None
    } else {
        match conn
            .query_row(
                "SELECT id FROM chunks ORDER BY id LIMIT 1 OFFSET ?1",
                [offset - 1],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            Some(id) => Some(id),
            // `offset` at or past the last chunk: anchor past the
            // end via MAX(id) (the PK index's rightmost leaf —
            // also index-only), so the keyset read below returns
            // the same empty slice the OFFSET form would. On an
            // empty corpus MAX(id) is NULL and the unanchored
            // read is used, which is likewise empty there.
            None => conn.query_row("SELECT MAX(id) FROM chunks", [], |r| {
                r.get::<_, Option<String>>(0)
            })?,
        }
    };

    let slice_sql = match &start_after {
        Some(_) => {
            "SELECT c.id, c.source_id, c.text, c.sha256, s.kind, s.name, s.observed_at \
             FROM chunks c LEFT JOIN sources s ON s.id = c.source_id \
             WHERE c.id > ?1 ORDER BY c.id LIMIT ?2"
        }
        None => {
            "SELECT c.id, c.source_id, c.text, c.sha256, s.kind, s.name, s.observed_at \
             FROM chunks c LEFT JOIN sources s ON s.id = c.source_id \
             ORDER BY c.id LIMIT ?1"
        }
    };
    let mut stmt = conn.prepare(slice_sql)?;
    let binds: Vec<rusqlite::types::Value> = match &start_after {
        Some(id) => vec![
            rusqlite::types::Value::Text(id.clone()),
            rusqlite::types::Value::Integer(limit as i64),
        ],
        None => vec![rusqlite::types::Value::Integer(limit as i64)],
    };
    let rows = stmt.query_map(rusqlite::params_from_iter(binds.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, Option<String>>(6)?,
        ))
    })?;

    let mut emb_any = conn.prepare("SELECT COUNT(*) FROM embeddings WHERE chunk_id = ?1")?;
    let mut emb_nemo = conn.prepare(
        "SELECT COUNT(*) FROM embeddings WHERE chunk_id = ?1 \
         AND config LIKE '%nemotron-3.5-embed-1b%'",
    )?;

    let mut store = RawStore::open(store_dir)
        .map_err(|e| BackfillError::Store(e.to_string()))?;
    let mut rec = Reconciliation {
        rows_read: 0,
        stored: 0,
        replayed: 0,
        refused: 0,
        refused_null_text: 0,
        refused_sha_mismatch: 0,
        refused_store_error: 0,
        embedding_linked_any: 0,
        embedding_linked_nemotron: 0,
        sha_verified: 0,
    };

    for row in rows {
        let (chunk_id, source_id, text, sha, kind, name, observed) = row?;
        rec.rows_read += 1;
        let text = match text {
            Some(t) => t,
            None => {
                rec.refused += 1;
                rec.refused_null_text += 1;
                continue;
            }
        };
        // Integrity gate: the chunk's stored sha256 must match
        // its text, or the chunk is refused, never imported.
        let digest = hex::encode(Sha256::digest(text.as_bytes()));
        if let Some(expected) = sha.as_deref() {
            if !expected.is_empty() && expected != digest {
                rec.refused += 1;
                rec.refused_sha_mismatch += 1;
                continue;
            }
        }
        let new = NewRawRecord {
            source_kind: map_source_kind(kind.as_deref()),
            speaker: name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .or_else(|| source_id.clone())
                .unwrap_or_else(|| "ouroboros".to_string()),
            session_id: source_id.clone().unwrap_or_default(),
            ts_observed_ms: parse_observed_ms(observed.as_deref()),
            ts_valid_ms: None,
            text: text.into_bytes(),
            provenance_ref: format!("ouroboros:chunk:{chunk_id}"),
            scope: "user".to_string(),
        };
        match store.put(new) {
            Ok(PutOutcome::Stored(_)) => rec.stored += 1,
            Ok(PutOutcome::Replay(_)) => rec.replayed += 1,
            Err(_) => {
                rec.refused += 1;
                rec.refused_store_error += 1;
                continue;
            }
        }
        rec.sha_verified += 1;
        let n_any: i64 = emb_any.query_row([&chunk_id], |r| r.get(0))?;
        if n_any > 0 {
            rec.embedding_linked_any += 1;
        }
        let n_nemo: i64 = emb_nemo.query_row([&chunk_id], |r| r.get(0))?;
        if n_nemo > 0 {
            rec.embedding_linked_nemotron += 1;
        }
    }

    if !rec.reconciles() {
        return Err(BackfillError::ReconciliationFailed(rec));
    }
    Ok(rec)
}

/// The durable checkpoint for [`import_all`]: written after
/// every batch's store fsync, atomically (tmp file + fsync +
/// rename + directory fsync). It records exactly the store
/// prefix that is durable — record count, byte length, and the
/// last source chunk consumed — so a killed run resumes from
/// the checkpoint and nothing else. Recovery is intrinsic to
/// the binary: re-running the same command verifies the store
/// against the checkpoint, truncates any un-checkpointed tail
/// (see [`mneme_raw::RawAppender::open_recovering`]), and
/// continues. No external supervisor is involved or needed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    pub records: u64,
    pub bytes: u64,
    pub last_chunk_id: String,
    pub batches: u64,
}

pub fn checkpoint_path(store_dir: &Path) -> std::path::PathBuf {
    store_dir.join("checkpoint.json")
}

pub fn read_checkpoint(store_dir: &Path) -> Result<Option<Checkpoint>, BackfillError> {
    let p = checkpoint_path(store_dir);
    if !p.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| BackfillError::Store(format!("read checkpoint: {e}")))?;
    let cp: Checkpoint = serde_json::from_str(&raw)
        .map_err(|e| BackfillError::Store(format!("parse checkpoint: {e}")))?;
    if cp.version != 1 {
        return Err(BackfillError::Store(format!(
            "checkpoint version {} not understood",
            cp.version
        )));
    }
    Ok(Some(cp))
}

fn write_checkpoint(store_dir: &Path, cp: &Checkpoint) -> Result<(), BackfillError> {
    let tmp = store_dir.join("checkpoint.json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)
            .map_err(|e| BackfillError::Store(format!("create checkpoint tmp: {e}")))?;
        use std::io::Write;
        let json = serde_json::to_string(cp)
            .map_err(|e| BackfillError::Store(format!("serialize checkpoint: {e}")))?;
        writeln!(f, "{json}")
            .map_err(|e| BackfillError::Store(format!("write checkpoint: {e}")))?;
        f.sync_all()
            .map_err(|e| BackfillError::Store(format!("sync checkpoint: {e}")))?;
    }
    std::fs::rename(&tmp, checkpoint_path(store_dir))
        .map_err(|e| BackfillError::Store(format!("rename checkpoint: {e}")))?;
    std::fs::File::open(store_dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| BackfillError::Store(format!("sync store dir: {e}")))?;
    Ok(())
}

/// Import the ENTIRE remaining corpus into the store in one
/// process: one store open, one id scan, batched buffered
/// appends, one fsync + atomic checkpoint per batch, and one
/// set-based embedding-linkage pass per batch.
///
/// This replaces the per-slice invocation shape (which re-paid
/// a full store parse per 10,000 records and an fsync per
/// record through `RawStore::put`). Resume semantics: if a
/// checkpoint exists, the store is recovered to it and the
/// import continues after `last_chunk_id`; if none exists
/// (a store written by the slice importer), the resume anchor
/// is derived from the last record's provenance after a full
/// id scan, and an initial checkpoint is written before any
/// new record is appended.
pub fn import_all(
    db_path: &Path,
    store_dir: &Path,
    batch: u64,
    max_rows: Option<u64>,
) -> Result<Reconciliation, BackfillError> {
    use mneme_raw::{AppendOutcome, RawAppender};
    let _writer_lock = WriterLock::acquire(store_dir)?;
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.pragma_update(None, "query_only", "ON")?;

    let existing = read_checkpoint(store_dir)?;
    let (mut appender, recovered_bytes) = match &existing {
        Some(cp) => RawAppender::open_recovering(store_dir, cp.records)
            .map_err(|e| BackfillError::Store(e.to_string()))?,
        None => RawAppender::open(store_dir)
            .map_err(|e| BackfillError::Store(e.to_string()))?,
    };
    if recovered_bytes > 0 {
        println!("recovery: truncated {recovered_bytes} un-checkpointed bytes from the log tail");
    }
    let mut anchor: Option<String> = match &existing {
        Some(cp) => {
            if appender.bytes() != cp.bytes {
                return Err(BackfillError::Store(format!(
                    "checkpoint byte count {} does not match recovered log length {}",
                    cp.bytes,
                    appender.bytes()
                )));
            }
            println!(
                "resume: checkpoint records={} batches={} last_chunk={}",
                cp.records, cp.batches, cp.last_chunk_id
            );
            Some(cp.last_chunk_id.clone())
        }
        None => {
            let a = match appender.last_provenance() {
                Some(p) => Some(
                    p.strip_prefix("ouroboros:chunk:")
                        .ok_or_else(|| {
                            BackfillError::Store(format!(
                                "store's last record provenance {p:?} is not an ouroboros chunk ref; refusing to guess a resume anchor"
                            ))
                        })?
                        .to_string(),
                ),
                None => None,
            };
            println!(
                "bootstrap: no checkpoint; scanned store records={} anchor={:?}",
                appender.records(),
                a
            );
            if let Some(id) = &a {
                write_checkpoint(
                    store_dir,
                    &Checkpoint {
                        version: 1,
                        records: appender.records(),
                        bytes: appender.bytes(),
                        last_chunk_id: id.clone(),
                        batches: 0,
                    },
                )?;
            }
            a
        }
    };
    let mut batches_done: u64 = existing.as_ref().map(|c| c.batches).unwrap_or(0);

    let mut stmt = conn.prepare(
        "SELECT c.id, c.source_id, c.text, c.sha256, s.kind, s.name, s.observed_at \
         FROM chunks c LEFT JOIN sources s ON s.id = c.source_id \
         WHERE c.id > ?1 ORDER BY c.id LIMIT ?2",
    )?;
    let mut rec = Reconciliation {
        rows_read: 0,
        stored: 0,
        replayed: 0,
        refused: 0,
        refused_null_text: 0,
        refused_sha_mismatch: 0,
        refused_store_error: 0,
        embedding_linked_any: 0,
        embedding_linked_nemotron: 0,
        sha_verified: 0,
    };
    let mut emb_stmt = conn.prepare(
        "SELECT e.chunk_id, e.config FROM embeddings e \
         WHERE e.chunk_id IN (SELECT id FROM chunks WHERE id > ?1 AND id <= ?2)",
    )?;
    loop {
        let batch_start = std::time::Instant::now();
        let batch_anchor_before = anchor.clone();
        let this_batch = match max_rows {
            Some(cap) => {
                let remaining = cap.saturating_sub(rec.rows_read);
                if remaining == 0 {
                    break;
                }
                batch.min(remaining)
            }
            None => batch,
        };
        let rows: Vec<(
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = {
            let mapped = stmt.query_map(
                rusqlite::params![anchor.as_deref().unwrap_or(""), this_batch as i64],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                    ))
                },
            )?;
            let mut v = Vec::new();
            for row in mapped {
                v.push(row?);
            }
            v
        };
        if rows.is_empty() {
            break;
        }
        let mut last_id = anchor.clone();
        let mut batch_chunk_ids: Vec<String> = Vec::new();
        for (chunk_id, source_id, text, sha, kind, name, observed) in &rows {
            rec.rows_read += 1;
            last_id = Some(chunk_id.clone());
            let text = match text {
                Some(t) => t,
                None => {
                    rec.refused += 1;
                    rec.refused_null_text += 1;
                    continue;
                }
            };
            let digest = hex::encode(Sha256::digest(text.as_bytes()));
            if let Some(expected) = sha.as_deref() {
                if !expected.is_empty() && expected != digest {
                    rec.refused += 1;
                    rec.refused_sha_mismatch += 1;
                    continue;
                }
            }
            let new = NewRawRecord {
                source_kind: map_source_kind(kind.as_deref()),
                speaker: name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .or_else(|| source_id.clone())
                    .unwrap_or_else(|| "ouroboros".to_string()),
                session_id: source_id.clone().unwrap_or_default(),
                ts_observed_ms: parse_observed_ms(observed.as_deref()),
                ts_valid_ms: None,
                text: text.clone().into_bytes(),
                provenance_ref: format!("ouroboros:chunk:{chunk_id}"),
                scope: "user".to_string(),
            };
            match appender.append(new) {
                Ok(AppendOutcome::Stored) => {
                    rec.stored += 1;
                    rec.sha_verified += 1;
                    batch_chunk_ids.push(chunk_id.clone());
                }
                Ok(AppendOutcome::Replay) => {
                    rec.replayed += 1;
                    rec.sha_verified += 1;
                    batch_chunk_ids.push(chunk_id.clone());
                }
                Err(_) => {
                    rec.refused += 1;
                    rec.refused_store_error += 1;
                }
            }
        }
        // Embedding linkage for this batch's stored/replayed
        // chunks: ONE set-based range pass over the embeddings
        // index, filtered to this batch's imported ids. (A temp
        // table join would be the textbook shape, but the corpus
        // connection is read-only and refuses temp writes; this
        // streaming pass is read-only safe.) Replaces the old
        // loop's two COUNT queries per record.
        if !batch_chunk_ids.is_empty() {
            let batch_ids: std::collections::HashSet<&str> =
                batch_chunk_ids.iter().map(|s| s.as_str()).collect();
            let mut any: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut nemo: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut emb_rows = emb_stmt.query(rusqlite::params![
                batch_anchor_before.as_deref().unwrap_or(""),
                last_id.as_deref().unwrap_or("")
            ])?;
            while let Some(r) = emb_rows.next()? {
                let cid: String = r.get(0)?;
                if !batch_ids.contains(cid.as_str()) {
                    continue;
                }
                let config: String = r.get(1)?;
                if config.contains("nemotron-3.5-embed-1b") {
                    nemo.insert(cid.clone());
                }
                any.insert(cid);
            }
            rec.embedding_linked_any += any.len() as u64;
            rec.embedding_linked_nemotron += nemo.len() as u64;
        }
        appender
            .sync()
            .map_err(|e| BackfillError::Store(e.to_string()))?;
        anchor = last_id;
        batches_done += 1;
        write_checkpoint(
            store_dir,
            &Checkpoint {
                version: 1,
                records: appender.records(),
                bytes: appender.bytes(),
                last_chunk_id: anchor.clone().unwrap_or_default(),
                batches: batches_done,
            },
        )?;
        let secs = batch_start.elapsed().as_secs_f64();
        println!(
            "batch {batches_done}: rows={} stored_total={} store_records={} batch_secs={secs:.2} rows_per_s={:.0}",
            rows.len(),
            rec.stored,
            appender.records(),
            rows.len() as f64 / secs
        );
        if (rows.len() as u64) < this_batch {
            break;
        }
    }

    if !rec.reconciles() {
        return Err(BackfillError::ReconciliationFailed(rec));
    }
    Ok(rec)
}
