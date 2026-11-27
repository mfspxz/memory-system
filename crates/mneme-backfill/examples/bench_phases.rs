//! Phase-attribution benchmark for the WO-M16 backfill hot path.
//!
//! Times, separately, the phases one old-style slice run pays:
//!   A  RawStore::open (full JSONL parse + hex decode + BTreeMap)
//!   B  corpus window read (keyset seek) + sha256 verify + record build
//!   C  NewRawRecord::content_id (canonical JSON + hex + sha256)
//!   D  per-record embedding COUNT lookups (2 per record, as the old loop does)
//!   E  RawStore::put stored-path (serialize + file open + append + fsync, per record)
//!
//! Usage: bench_phases --db <corpus.sqlite> --store <dir> [--offset N] [--limit N]
//! The store must be a COPY: phase E appends the window's records to it.

use mneme_backfill::{map_source_kind, parse_observed_ms};
use mneme_raw::{NewRawRecord, PutOutcome, RawStore};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut db = PathBuf::new();
    let mut store_dir = PathBuf::new();
    let mut offset: i64 = 370_000;
    let mut limit: i64 = 10_000;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--db" => { i += 1; db = PathBuf::from(&args[i]); }
            "--store" => { i += 1; store_dir = PathBuf::from(&args[i]); }
            "--offset" => { i += 1; offset = args[i].parse().unwrap(); }
            "--limit" => { i += 1; limit = args[i].parse().unwrap(); }
            other => { eprintln!("unknown arg: {other}"); std::process::exit(2); }
        }
        i += 1;
    }

    // Phase A — store open.
    let t = Instant::now();
    let mut store = RawStore::open(&store_dir).expect("open store copy");
    let open_secs = t.elapsed().as_secs_f64();
    println!("A open_store: {open_secs:.3}s records={}", store.len());

    // Phase B — corpus window read + sha verify + record build.
    let conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).expect("open db");
    conn.pragma_update(None, "query_only", "ON").unwrap();
    let start_after: Option<String> = if offset == 0 {
        None
    } else {
        conn.query_row(
            "SELECT id FROM chunks ORDER BY id LIMIT 1 OFFSET ?1",
            [offset - 1],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .unwrap()
    };
    let t = Instant::now();
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.source_id, c.text, c.sha256, s.kind, s.name, s.observed_at \
             FROM chunks c LEFT JOIN sources s ON s.id = c.source_id \
             WHERE c.id > ?1 ORDER BY c.id LIMIT ?2",
        )
        .unwrap();
    let raw_rows: Vec<(String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>)> = stmt
        .query_map(
            rusqlite::params![start_after.as_deref().unwrap_or(""), limit],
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
        )
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    drop(stmt);
    let mut news: Vec<NewRawRecord> = Vec::new();
    let mut chunk_ids: Vec<String> = Vec::new();
    let mut text_bytes: u64 = 0;
    for (chunk_id, source_id, text, sha, kind, name, observed) in &raw_rows {
        let text = match text {
            Some(t) => t,
            None => continue,
        };
        let digest = hex::encode(Sha256::digest(text.as_bytes()));
        if let Some(expected) = sha.as_deref() {
            assert!(expected.is_empty() || expected == digest, "sha mismatch in bench window");
        }
        text_bytes += text.len() as u64;
        chunk_ids.push(chunk_id.clone());
        news.push(NewRawRecord {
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
        });
    }
    let read_secs = t.elapsed().as_secs_f64();
    println!(
        "B read+sha+build: {read_secs:.3}s rows={} text_bytes={}",
        news.len(),
        text_bytes
    );

    // Phase C — content_id per record.
    let t = Instant::now();
    let mut sink = 0usize;
    for n in &news {
        sink += n.content_id().len();
    }
    let cid_secs = t.elapsed().as_secs_f64();
    println!("C content_id: {cid_secs:.3}s (sink {sink})");

    // Phase D — embedding lookups, exactly as the old loop performs them.
    let mut emb_any = conn
        .prepare("SELECT COUNT(*) FROM embeddings WHERE chunk_id = ?1")
        .unwrap();
    let mut emb_nemo = conn
        .prepare(
            "SELECT COUNT(*) FROM embeddings WHERE chunk_id = ?1 \
             AND config LIKE '%nemotron-3.5-embed-1b%'",
        )
        .unwrap();
    let t = Instant::now();
    let mut linked = 0u64;
    for cid in &chunk_ids {
        let a: i64 = emb_any.query_row([cid], |r| r.get(0)).unwrap();
        let n: i64 = emb_nemo.query_row([cid], |r| r.get(0)).unwrap();
        if a > 0 { linked += 1; }
        let _ = n;
    }
    let emb_secs = t.elapsed().as_secs_f64();
    println!("D embedding_counts_x2: {emb_secs:.3}s linked_any={linked}");

    // Phase E — old put path (serialize + open + append + sync_data per record).
    let t = Instant::now();
    let (mut stored, mut replayed) = (0u64, 0u64);
    for n in news {
        match store.put(n).unwrap() {
            PutOutcome::Stored(_) => stored += 1,
            PutOutcome::Replay(_) => replayed += 1,
        }
    }
    let put_secs = t.elapsed().as_secs_f64();
    println!("E put_old: {put_secs:.3}s stored={stored} replayed={replayed}");

    let total = open_secs + read_secs + cid_secs + emb_secs + put_secs;
    println!(
        "TOTAL attributed: {total:.3}s for limit={limit} (open is per-invocation; B–E are per-window)"
    );
}
