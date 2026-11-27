//! WO-M16 slice acceptance on a synthetic corpus DB shaped
//! exactly like the estate DB (chunks + sources + embeddings).

use mneme_backfill::{import_slice, parse_observed_ms};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-backfill-test-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sha(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

fn build_db(dir: &PathBuf) -> PathBuf {
    let db = dir.join("corpus.sqlite");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE chunks(id TEXT PRIMARY KEY, source_id TEXT, source_hash TEXT, heading_json TEXT, line_start INTEGER, line_end INTEGER, text TEXT, sha256 TEXT);
         CREATE TABLE sources(id TEXT PRIMARY KEY, name TEXT, mime TEXT, kind TEXT, metadata_json TEXT, observed_at TEXT, status TEXT DEFAULT 'inventoried');
         CREATE TABLE embeddings(chunk_id TEXT, model TEXT, dimensions INTEGER, config TEXT, source_hash TEXT, vector BLOB, created_at TEXT, PRIMARY KEY(chunk_id, model, config));
         INSERT INTO sources VALUES ('src1','notes.md','text/markdown','doc','{}','2026-11-18T10:00:00Z','inventoried');
         INSERT INTO sources VALUES ('src2','chat export','text/plain','chat','{}','2026-11-19T12:30:00Z','inventoried');",
    )
    .unwrap();
    // 4 good chunks, 1 sha-corrupt chunk, 1 null-text chunk.
    for (id, src, text) in [
        ("c001", "src1", "alpha fact one"),
        ("c002", "src1", "beta fact two"),
        ("c003", "src2", "gamma chat three"),
        ("c004", "src2", "delta chat four"),
    ] {
        conn.execute(
            "INSERT INTO chunks VALUES (?1, ?2, '', '{}', 1, 1, ?3, ?4)",
            rusqlite::params![id, src, text, sha(text)],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO chunks VALUES ('c005','src1','','{}',1,1,'corrupt text','deadbeef')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO chunks (id, source_id, text, sha256) VALUES ('c006','src1',NULL,'')",
        [],
    )
    .unwrap();
    // c001 already embedded under the nemotron config; c002 under another.
    conn.execute(
        "INSERT INTO embeddings VALUES ('c001','nvidia/nemotron-3.5-embed-1b',2048,'nemotron-3.5-embed-1b/passage/float32','',X'00','2026-11-23T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO embeddings VALUES ('c002','mistral-embed',1024,'mistral-embed','',X'00','2026-11-23T00:00:00Z')",
        [],
    )
    .unwrap();
    db
}

#[test]
fn slice_reconciles_exactly_and_rerun_is_all_replays() {
    let dir = tmpdir("slice");
    let db = build_db(&dir);
    let store = dir.join("raw-store");

    let r1 = import_slice(&db, &store, 100, 0).unwrap();
    assert_eq!(r1.rows_read, 6);
    assert_eq!(r1.stored, 4);
    assert_eq!(r1.replayed, 0);
    assert_eq!(r1.refused, 2);
    assert_eq!(r1.refused_sha_mismatch, 1);
    assert_eq!(r1.refused_null_text, 1);
    assert_eq!(r1.sha_verified, 4);
    assert_eq!(r1.embedding_linked_any, 2);
    assert_eq!(r1.embedding_linked_nemotron, 1);
    assert!(r1.reconciles());

    // Stored records carry chunk-id provenance and byte-exact text.
    let raw = mneme_raw::RawStore::open(&store).unwrap();
    assert_eq!(raw.len(), 4);
    let provs: Vec<String> = raw.list().iter().map(|r| r.provenance_ref.clone()).collect();
    assert!(provs.contains(&"ouroboros:chunk:c001".to_string()));

    // Re-run: everything replays, nothing double-stores.
    let r2 = import_slice(&db, &store, 100, 0).unwrap();
    assert_eq!(r2.stored, 0);
    assert_eq!(r2.replayed, 4);
    assert_eq!(r2.refused, 2);
    assert!(r2.reconciles());
    let raw2 = mneme_raw::RawStore::open(&store).unwrap();
    assert_eq!(raw2.len(), 4);

    // Bounded slice: limit honoured.
    let store2 = dir.join("raw-store-2");
    let r3 = import_slice(&db, &store2, 2, 0).unwrap();
    assert_eq!(r3.rows_read, 2);
    assert_eq!(r3.stored, 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn second_concurrent_writer_is_refused_with_typed_error() {
    // MSX-045: while one writer holds the store's ownership lock,
    // a second import_slice against the same store is refused
    // with the typed BackfillError::AlreadyLocked error and
    // writes nothing; after the lock is released it proceeds.
    use mneme_backfill::{BackfillError, WriterLock};
    let dir = tmpdir("lock");
    let db = build_db(&dir);
    let store = dir.join("raw-store");

    let lock = WriterLock::acquire(&store).unwrap();
    assert!(lock.path().exists());
    // A second direct acquisition is refused too.
    assert!(matches!(
        WriterLock::acquire(&store),
        Err(BackfillError::AlreadyLocked(_))
    ));
    let err = import_slice(&db, &store, 100, 0).unwrap_err();
    assert!(
        matches!(err, BackfillError::AlreadyLocked(_)),
        "expected typed AlreadyLocked refusal, got: {err}"
    );
    drop(lock);

    // Lock released: the same import now succeeds and reconciles.
    let r = import_slice(&db, &store, 100, 0).unwrap();
    assert_eq!(r.stored, 4);
    assert!(r.reconciles());
    // And the successful run released its own lock on return.
    assert!(!store.join(WriterLock::LOCK_FILE_NAME).exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn observed_at_parsing() {
    assert_eq!(parse_observed_ms(Some("2026-11-18T10:00:00Z")), 1_794_996_000_000);
    assert_eq!(parse_observed_ms(Some("garbage")), 0);
    assert_eq!(parse_observed_ms(None), 0);
}
