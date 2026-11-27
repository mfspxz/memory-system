//! mneme-raw — MNEME C1, the raw store (WO-M02).
//!
//! Immutable verbatim source records. A [`RawRecord`] preserves
//! the exact bytes it was given (stored hex-encoded, so any byte
//! sequence round-trips exactly), who said it, in which session,
//! when it was observed, what it is valid for, and where it came
//! from (`provenance_ref`). Nothing in a stored record is ever
//! edited: corrections are new records. The id is the sha256 of
//! the canonical content — same record, same id, every run.
//!
//! Persistence is an append-only JSONL file in the store
//! directory (`records.jsonl`), rebuilt into an id index on
//! open. Re-putting identical content is a replay: the stored
//! record is returned and nothing is appended.
//!
//! There is no erasure. The store is append-only: records
//! are never deleted, hidden, or made unreturnable, and an
//! erasure-shaped call is refused with a typed error
//! ([`RawError::ErasureRefused`]). Corrections are new
//! records; supersession lives in the assertion layer and
//! deletes nothing either.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

/// What kind of source a raw record came from (SPEC §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Chat,
    Email,
    Doc,
    Tool,
    Web,
    Manual,
}

/// One immutable verbatim record. `text` is the exact byte
/// sequence; it serializes as `text_hex` so the on-disk form is
/// byte-exact for arbitrary content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawRecord {
    /// sha256 of the canonical content (everything but the id).
    pub id: String,
    pub source_kind: SourceKind,
    pub speaker: String,
    pub session_id: String,
    /// When the record was observed, epoch milliseconds.
    pub ts_observed_ms: i64,
    /// What time the record speaks about, epoch milliseconds,
    /// when distinct from observation time.
    pub ts_valid_ms: Option<i64>,
    /// The exact bytes, hex-encoded in serialization.
    #[serde(with = "hex_bytes")]
    pub text: Vec<u8>,
    /// Where this record came from: ledger seq / file path /
    /// message id — the caller's reference vocabulary. Required,
    /// non-empty.
    pub provenance_ref: String,
    /// Owning scope (project / agent / user).
    pub scope: String,
}

mod hex_bytes {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        hex::decode(&s).map_err(serde::de::Error::custom)
    }
}

/// The fields a caller supplies to store a record; the id is
/// derived, never supplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRawRecord {
    pub source_kind: SourceKind,
    pub speaker: String,
    pub session_id: String,
    pub ts_observed_ms: i64,
    pub ts_valid_ms: Option<i64>,
    pub text: Vec<u8>,
    pub provenance_ref: String,
    pub scope: String,
}

impl NewRawRecord {
    /// Derive the content-hash id: sha256 over the canonical
    /// JSON of the content (serde_json maps are B-tree ordered
    /// in this build graph — the same construction org-033's
    /// `thing_id` uses).
    pub fn content_id(&self) -> String {
        let canonical = serde_json::json!({
            "source_kind": self.source_kind,
            "speaker": self.speaker,
            "session_id": self.session_id,
            "ts_observed_ms": self.ts_observed_ms,
            "ts_valid_ms": self.ts_valid_ms,
            "text_hex": hex::encode(&self.text),
            "provenance_ref": self.provenance_ref,
            "scope": self.scope,
        });
        let bytes = serde_json::to_vec(&canonical).expect("a Value serializes");
        hex::encode(Sha256::digest(&bytes))
    }

    fn validate(&self) -> Result<(), RawError> {
        if self.provenance_ref.trim().is_empty() {
            return Err(RawError::Invalid(
                "provenance_ref must be a non-empty reference; a record without provenance \
                 does not enter the store"
                    .to_string(),
            ));
        }
        if self.scope.trim().is_empty() {
            return Err(RawError::Invalid("scope must be non-empty".to_string()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawError {
    Invalid(String),
    Store(String),
    /// An erasure-shaped call was refused. This store is
    /// append-only and has no delete capability; the named
    /// record is untouched.
    ErasureRefused(String),
}

impl fmt::Display for RawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RawError::Invalid(m) => write!(f, "invalid: {m}"),
            RawError::Store(m) => write!(f, "store: {m}"),
            RawError::ErasureRefused(id) => {
                write!(f, "erasure refused: record {id} is never deleted")
            }
        }
    }
}

impl std::error::Error for RawError {}

/// Outcome of a `put`: a fresh store, or a replay of the record
/// already stored under the same content id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PutOutcome {
    Stored(RawRecord),
    Replay(RawRecord),
}

/// The raw store: an append-only JSONL file in one directory,
/// indexed in memory by content id.
pub struct RawStore {
    dir: PathBuf,
    records: BTreeMap<String, RawRecord>,
}

impl RawStore {
    /// Open (creating if needed) the store in `dir` and rebuild
    /// the index from `records.jsonl`.
    pub fn open(dir: &Path) -> Result<Self, RawError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| RawError::Store(format!("create {}: {e}", dir.display())))?;
        let mut records = BTreeMap::new();
        let log = dir.join("records.jsonl");
        if log.exists() {
            let f = File::open(&log)
                .map_err(|e| RawError::Store(format!("open {}: {e}", log.display())))?;
            for (i, line) in BufReader::new(f).lines().enumerate() {
                let line = line.map_err(|e| RawError::Store(format!("read line {}: {e}", i + 1)))?;
                if line.trim().is_empty() {
                    continue;
                }
                let rec: RawRecord = serde_json::from_str(&line)
                    .map_err(|e| RawError::Store(format!("parse line {}: {e}", i + 1)))?;
                records.insert(rec.id.clone(), rec);
            }
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            records,
        })
    }

    /// Store a record. Identical content already present is a
    /// replay (stored record returned, nothing appended).
    pub fn put(&mut self, new: NewRawRecord) -> Result<PutOutcome, RawError> {
        new.validate()?;
        let id = new.content_id();
        if let Some(existing) = self.records.get(&id) {
            return Ok(PutOutcome::Replay(existing.clone()));
        }
        let rec = RawRecord {
            id: id.clone(),
            source_kind: new.source_kind,
            speaker: new.speaker,
            session_id: new.session_id,
            ts_observed_ms: new.ts_observed_ms,
            ts_valid_ms: new.ts_valid_ms,
            text: new.text,
            provenance_ref: new.provenance_ref,
            scope: new.scope,
        };
        let line = serde_json::to_string(&rec)
            .map_err(|e| RawError::Store(format!("serialize: {e}")))?;
        let log = self.dir.join("records.jsonl");
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .map_err(|e| RawError::Store(format!("open {}: {e}", log.display())))?;
        writeln!(f, "{line}").map_err(|e| RawError::Store(format!("append: {e}")))?;
        f.sync_data()
            .map_err(|e| RawError::Store(format!("sync: {e}")))?;
        self.records.insert(id, rec.clone());
        Ok(PutOutcome::Stored(rec))
    }

    /// Fetch one record by id.
    pub fn get(&self, id: &str) -> Option<RawRecord> {
        self.records.get(id).cloned()
    }

    /// Every record, sorted by id.
    pub fn list(&self) -> Vec<RawRecord> {
        self.records.values().cloned().collect()
    }

    /// Count of records.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Erasure-shaped call: always refused with a typed error.
    /// This store has no delete capability; the record (if
    /// any) is untouched and remains returnable.
    pub fn erase(&mut self, id: &str) -> Result<bool, RawError> {
        Err(RawError::ErasureRefused(id.to_string()))
    }
}

/// Outcome of a batched append (see [`RawAppender`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendOutcome {
    Stored,
    Replay,
}

/// A batched, append-only writer over the same `records.jsonl`
/// format [`RawStore`] maintains, built for bulk import.
///
/// Why this exists next to `RawStore`: `RawStore::put` opens the
/// log and fsyncs on EVERY record — the right durability shape
/// for one-off writes, and a hard throughput ceiling for bulk
/// transfer. `RawAppender` instead:
///
/// - scans the log ONCE on open, keeping only the id set (not
///   every record), so open cost and memory stay flat in record
///   size;
/// - appends through one buffered writer — no per-record file
///   open, no per-record fsync;
/// - makes durability explicit and batched: nothing appended is
///   durable until [`RawAppender::sync`] returns. The caller
///   pairs each sync with its own atomic checkpoint, and
///   recovery ([`RawAppender::open_recovering`]) truncates the
///   log back to the checkpointed record count, so after
///   recovery the file is exactly the checkpointed prefix —
///   recovery is a property of the writer, not of any external
///   supervisor.
///
/// Record format, content ids, and replay semantics are
/// identical to `RawStore`'s: a record whose content id is
/// already present is a replay and appends nothing.
pub struct RawAppender {
    ids: std::collections::HashSet<String>,
    writer: std::io::BufWriter<File>,
    records: u64,
    bytes: u64,
    last_provenance: Option<String>,
}

/// Extract a record id from one log line. Lines written by this
/// crate serialize `id` as the first field, so the common path
/// is a prefix scan; any other shape falls back to a full parse.
/// Returns None when the line carries no readable id (a torn
/// tail from a crash mid-append is the expected case).
fn scan_line_id(line: &[u8]) -> Option<String> {
    const PREFIX: &[u8] = b"{\"id\":\"";
    if line.starts_with(PREFIX) && line.len() >= PREFIX.len() + 64 {
        let cand = &line[PREFIX.len()..PREFIX.len() + 64];
        if cand.iter().all(|b| b.is_ascii_hexdigit()) {
            return String::from_utf8(cand.to_vec()).ok();
        }
    }
    serde_json::from_slice::<RawRecord>(line).ok().map(|r| r.id)
}

impl RawAppender {
    /// Open the store in `dir` with no checkpoint: the whole log
    /// must be valid (every line yields an id); a torn final
    /// line is truncated and reported in the returned recovery
    /// count. Used to bootstrap onto a store written by
    /// `RawStore::put` (which fsynced every record).
    pub fn open(dir: &Path) -> Result<(Self, u64), RawError> {
        Self::open_inner(dir, None)
    }

    /// Open the store in `dir` recovering to `checkpoint_records`:
    /// the log must hold at least that many valid records; any
    /// records past the checkpoint (synced but never
    /// checkpointed, or a torn tail) are truncated, leaving
    /// exactly the checkpointed prefix. Fewer valid records than
    /// the checkpoint is data loss and is refused loudly.
    pub fn open_recovering(dir: &Path, checkpoint_records: u64) -> Result<(Self, u64), RawError> {
        Self::open_inner(dir, Some(checkpoint_records))
    }

    fn open_inner(
        dir: &Path,
        checkpoint: Option<u64>,
    ) -> Result<(Self, u64), RawError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| RawError::Store(format!("create {}: {e}", dir.display())))?;
        let log = dir.join("records.jsonl");
        let mut ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut extra_ids: Vec<String> = Vec::new();
        let mut kept: u64 = 0;
        let mut kept_bytes: u64 = 0;
        let mut last_kept_line: Vec<u8> = Vec::new();
        let mut recovered_bytes: u64 = 0;
        if log.exists() {
            let f = File::open(&log)
                .map_err(|e| RawError::Store(format!("open {}: {e}", log.display())))?;
            let mut reader = std::io::BufReader::new(f);
            let mut total_bytes: u64 = 0;
            loop {
                let mut raw: Vec<u8> = Vec::new();
                let n = std::io::BufRead::read_until(&mut reader, b'\n', &mut raw)
                    .map_err(|e| RawError::Store(format!("read log: {e}")))?;
                if n == 0 {
                    break;
                }
                let has_newline = raw.ends_with(b"\n");
                let line: &[u8] = if has_newline { &raw[..raw.len() - 1] } else { &raw[..] };
                total_bytes += n as u64;
                if line.is_empty() {
                    continue;
                }
                match scan_line_id(line) {
                    Some(id) => {
                        let within = checkpoint.map(|c| kept < c).unwrap_or(true);
                        if within {
                            ids.insert(id);
                            kept += 1;
                            kept_bytes = total_bytes;
                            last_kept_line = line.to_vec();
                        } else {
                            extra_ids.push(id);
                        }
                    }
                    None => {
                        // An unreadable line is only acceptable as
                        // a torn tail: final line, no newline, and
                        // every checkpointed record already seen.
                        let at_checkpoint =
                            checkpoint.map(|c| kept == c).unwrap_or(false);
                        if !has_newline && (checkpoint.is_none() || at_checkpoint) {
                            recovered_bytes = n as u64;
                            break;
                        }
                        return Err(RawError::Store(format!(
                            "log line {} has no readable id and is not a torn tail",
                            kept + extra_ids.len() as u64 + 1
                        )));
                    }
                }
            }
            if let Some(c) = checkpoint {
                if kept < c {
                    return Err(RawError::Store(format!(
                        "checkpoint claims {c} records but the log holds only {kept} valid ones"
                    )));
                }
                for id in &extra_ids {
                    if ids.contains(id) {
                        return Err(RawError::Store(format!(
                            "record id {id} appears both within and past the checkpoint; log violates the writer invariant"
                        )));
                    }
                }
                let excess = total_bytes - recovered_bytes - kept_bytes;
                if excess > 0 {
                    recovered_bytes += excess;
                }
            }
            if recovered_bytes > 0 {
                let wf = OpenOptions::new()
                    .write(true)
                    .open(&log)
                    .map_err(|e| RawError::Store(format!("open for recovery {}: {e}", log.display())))?;
                wf.set_len(kept_bytes)
                    .map_err(|e| RawError::Store(format!("truncate log: {e}")))?;
                wf.sync_data()
                    .map_err(|e| RawError::Store(format!("sync truncated log: {e}")))?;
            }
        }
        let last_provenance = if last_kept_line.is_empty() {
            None
        } else {
            Some(
                serde_json::from_slice::<RawRecord>(&last_kept_line)
                    .map_err(|e| RawError::Store(format!("parse last kept line: {e}")))?
                    .provenance_ref,
            )
        };
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .map_err(|e| RawError::Store(format!("open append {}: {e}", log.display())))?;
        Ok((
            Self {
                ids,
                writer: std::io::BufWriter::with_capacity(1 << 20, file),
                records: kept,
                bytes: kept_bytes,
                last_provenance,
            },
            recovered_bytes,
        ))
    }

    /// Append one record through the batch buffer. Durable only
    /// after [`RawAppender::sync`].
    pub fn append(&mut self, new: NewRawRecord) -> Result<AppendOutcome, RawError> {
        new.validate()?;
        let id = new.content_id();
        if self.ids.contains(&id) {
            return Ok(AppendOutcome::Replay);
        }
        let provenance = new.provenance_ref.clone();
        let rec = RawRecord {
            id: id.clone(),
            source_kind: new.source_kind,
            speaker: new.speaker,
            session_id: new.session_id,
            ts_observed_ms: new.ts_observed_ms,
            ts_valid_ms: new.ts_valid_ms,
            text: new.text,
            provenance_ref: new.provenance_ref,
            scope: new.scope,
        };
        let line = serde_json::to_string(&rec)
            .map_err(|e| RawError::Store(format!("serialize: {e}")))?;
        self.writer
            .write_all(line.as_bytes())
            .and_then(|_| self.writer.write_all(b"\n"))
            .map_err(|e| RawError::Store(format!("append: {e}")))?;
        self.ids.insert(id);
        self.records += 1;
        self.bytes += line.len() as u64 + 1;
        self.last_provenance = Some(provenance);
        Ok(AppendOutcome::Stored)
    }

    /// Flush the buffer and fsync: everything appended so far is
    /// durable when this returns.
    pub fn sync(&mut self) -> Result<(), RawError> {
        self.writer
            .flush()
            .map_err(|e| RawError::Store(format!("flush: {e}")))?;
        self.writer
            .get_ref()
            .sync_data()
            .map_err(|e| RawError::Store(format!("sync: {e}")))?;
        Ok(())
    }

    /// Records currently in the log (scanned + appended).
    pub fn records(&self) -> u64 {
        self.records
    }

    /// Log length in bytes, in step with `records`.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Provenance ref of the last record in the log, if any.
    pub fn last_provenance(&self) -> Option<&str> {
        self.last_provenance.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "mneme-raw-test-{}-{}",
            std::process::id(),
            tag
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sample() -> NewRawRecord {
        NewRawRecord {
            source_kind: SourceKind::Chat,
            speaker: "zack".into(),
            session_id: "s1".into(),
            ts_observed_ms: 1_700_000_000_000,
            ts_valid_ms: None,
            text: "Never eat shellfish, I'm allergic".into(),
            provenance_ref: "msg:42".into(),
            scope: "user".into(),
        }
    }

    #[test]
    fn round_trip_byte_identical_and_replay() {
        let dir = tmpdir("roundtrip");
        let mut store = RawStore::open(&dir).unwrap();
        let rec = match store.put(sample()).unwrap() {
            PutOutcome::Stored(r) => r,
            PutOutcome::Replay(_) => panic!("first put must store"),
        };
        // Exact bytes back, including non-UTF8 content.
        let mut weird = sample();
        weird.text = vec![0x00, 0xff, 0xfe, b'a', 0x80];
        weird.session_id = "s2".into();
        let w = match store.put(weird).unwrap() {
            PutOutcome::Stored(r) => r,
            PutOutcome::Replay(_) => panic!("distinct content must store"),
        };
        assert_eq!(store.get(&w.id).unwrap().text, vec![0x00, 0xff, 0xfe, b'a', 0x80]);
        // Replay: same content, same record, nothing appended.
        match store.put(sample()).unwrap() {
            PutOutcome::Replay(r) => assert_eq!(r.id, rec.id),
            PutOutcome::Stored(_) => panic!("identical content must replay"),
        }
        assert_eq!(store.len(), 2);
        // Restart: index rebuilt from disk, bytes identical.
        drop(store);
        let store2 = RawStore::open(&dir).unwrap();
        assert_eq!(store2.get(&rec.id).unwrap().text, sample().text);
        assert_eq!(store2.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_are_content_hashes() {
        let a = sample().content_id();
        assert_eq!(a.len(), 64);
        assert_eq!(a, sample().content_id());
        let mut b = sample();
        b.text = b"different".to_vec();
        assert_ne!(a, b.content_id());
    }

    #[test]
    fn provenance_required() {
        let dir = tmpdir("prov");
        let mut store = RawStore::open(&dir).unwrap();
        let mut bad = sample();
        bad.provenance_ref = "  ".into();
        assert!(store.put(bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn erasure_is_refused_and_record_survives() {
        let dir = tmpdir("erase");
        let mut store = RawStore::open(&dir).unwrap();
        let rec = match store.put(sample()).unwrap() {
            PutOutcome::Stored(r) => r,
            _ => panic!(),
        };
        // Erasure-shaped call: typed refusal, record untouched.
        assert!(matches!(
            store.erase(&rec.id),
            Err(RawError::ErasureRefused(_))
        ));
        assert_eq!(store.get(&rec.id).unwrap().text, sample().text);
        assert_eq!(store.len(), 1);
        // Re-import of the same content is an ordinary replay.
        assert!(matches!(
            store.put(sample()),
            Ok(PutOutcome::Replay(_))
        ));
        drop(store);
        let mut store2 = RawStore::open(&dir).unwrap();
        assert_eq!(store2.get(&rec.id).unwrap().text, sample().text);
        assert!(matches!(
            store2.erase(&rec.id),
            Err(RawError::ErasureRefused(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn appender_batches_and_recovers_to_checkpoint() {
        let dir = tmpdir("appender");
        let (mut app, recovered) = RawAppender::open(&dir).unwrap();
        assert_eq!(recovered, 0);
        assert_eq!(app.append(sample()).unwrap(), AppendOutcome::Stored);
        assert_eq!(app.append(sample()).unwrap(), AppendOutcome::Replay);
        let mut second = sample();
        second.session_id = "s2".into();
        second.text = b"second record".to_vec();
        assert_eq!(app.append(second.clone()).unwrap(), AppendOutcome::Stored);
        app.sync().unwrap();
        assert_eq!(app.records(), 2);
        let checkpoint_records = app.records();
        let checkpoint_bytes = app.bytes();
        drop(app);
        // An un-checkpointed third record lands, then "crashes".
        let (mut app2, _) = RawAppender::open(&dir).unwrap();
        let mut third = sample();
        third.session_id = "s3".into();
        third.text = b"third record".to_vec();
        assert_eq!(app2.append(third).unwrap(), AppendOutcome::Stored);
        app2.sync().unwrap();
        assert_eq!(app2.records(), 3);
        drop(app2);
        // Recovery to the checkpoint truncates the third record;
        // the log is exactly the checkpointed prefix again.
        let (mut app3, recovered3) =
            RawAppender::open_recovering(&dir, checkpoint_records).unwrap();
        assert!(recovered3 > 0);
        assert_eq!(app3.records(), checkpoint_records);
        assert_eq!(app3.bytes(), checkpoint_bytes);
        // The truncated record can be appended again (it was
        // never checkpointed, so it is not a replay).
        let mut third = sample();
        third.session_id = "s3".into();
        third.text = b"third record".to_vec();
        assert_eq!(app3.append(third).unwrap(), AppendOutcome::Stored);
        app3.sync().unwrap();
        drop(app3);
        // And the plain store reads all three back byte-exact.
        let store = RawStore::open(&dir).unwrap();
        assert_eq!(store.len(), 3);
        // A checkpoint beyond the log's valid records is refused.
        assert!(RawAppender::open_recovering(&dir, 99).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
