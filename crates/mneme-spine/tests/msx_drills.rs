//! MSX-127 / MSX-129 / MSX-131 drills against the spine:
//! backup→restore head-hash identity, the disk-full typed
//! error + recovery, and the schema downgrade guard.

use mneme_spine::archive::{restore_archive, write_archive, BACKUP_FORMAT};
use mneme_spine::{AssertionInput, IngestOutcome, Spine, SpineError};
use mneme_raw::{NewRawRecord, SourceKind};
use ref_graph_store::{State, Term};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const KEY: [u8; 32] = [0x07; 32];

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mneme-msx-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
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

fn seed_store(dir: &Path) -> String {
    let mut spine = Spine::open(dir, "msx-drill", &KEY).unwrap();
    let rec = match spine.ingest(raw("Zack is allergic to shellfish"), "t1").unwrap() {
        IngestOutcome::Stored(r) => r,
        IngestOutcome::Replay(_) => panic!("first ingest must store"),
    };
    let input = AssertionInput {
        subject: "zack".into(),
        predicate: "allergic_to".into(),
        object: Term::literal(serde_json::json!("shellfish")),
        state: State::Claimed,
        raw_id: rec.id.clone(),
        span: "21..30".into(),
        valid_from_ms: Some(1_000),
    };
    spine.file_assertion(&input, "t2").unwrap();
    let head = spine
        .receipts()
        .last()
        .unwrap()
        .get("seal")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    drop(spine);
    head
}

fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() && !p.is_symlink() {
                let bytes = std::fs::read(&p).unwrap();
                let mut h = Sha256::new();
                h.update(&bytes);
                out.insert(
                    p.strip_prefix(dir).unwrap().to_string_lossy().to_string(),
                    format!("{:x}", h.finalize()),
                );
            }
        }
    }
    out
}

/// MSX-127: backup → restore into a fresh directory yields
/// an identical chain head hash.
#[test]
fn backup_restore_yields_identical_chain_head() {
    let base = tmpdir("backup");
    let src = base.join("src");
    let head_before = seed_store(&src);
    let archive = base.join("store.mneme");
    let manifest = base.join("manifest.json");
    let rep = write_archive(&src, &archive, &manifest, BACKUP_FORMAT).unwrap();
    assert_eq!(rep.chain_head_seal, head_before);
    assert!(rep.segments.iter().any(|s| s.path == "receipts.jsonl"));
    assert!(rep.segments.iter().any(|s| s.path == "graph.sqlite"));
    let dest = base.join("restored");
    let rep2 = restore_archive(&archive, &manifest, &dest).unwrap();
    assert_eq!(rep2.chain_head_seal, head_before);
    assert_eq!(rep2.manifest_sha256, rep.manifest_sha256);
    let mut spine = Spine::open(&dest, "msx-drill", &KEY).unwrap();
    spine.verify_receipts().unwrap();
    let head_after = spine
        .receipts()
        .last()
        .unwrap()
        .get("seal")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(head_after, head_before, "restore-then-verify: identical chain head hash");
    let _ = std::fs::remove_dir_all(&base);
}

/// MSX-131: opening a newer-format store with older code
/// returns SchemaTooNew and mutates 0 files.
#[test]
fn schema_downgrade_guard_refuses_and_mutates_nothing() {
    let base = tmpdir("schema");
    let src = base.join("store");
    seed_store(&src);
    assert!(src.join("schema.json").exists(), "new stores are stamped");
    // Simulate a newer-format store.
    std::fs::write(
        src.join("schema.json"),
        "{\"format\": \"mneme-spine-store\", \"schema_version\": 999}\n",
    )
    .unwrap();
    let before = snapshot(&src);
    let err = match Spine::open(&src, "msx-drill", &KEY) {
        Ok(_) => panic!("newer-format store must be refused"),
        Err(e) => e,
    };
    assert!(
        matches!(err, SpineError::SchemaTooNew(999)),
        "expected SchemaTooNew(999), got {err:?}"
    );
    let after = snapshot(&src);
    assert_eq!(before, after, "refused open must mutate 0 files");
    let _ = std::fs::remove_dir_all(&base);
}

/// MSX-129: with the receipt file on a full device, an
/// append returns typed NoSpace, the chain stays valid,
/// and appends recover when space frees (the real file is
/// put back).
#[test]
fn disk_full_append_is_typed_nospace_and_recovers() {
    let base = tmpdir("diskfull");
    let src = base.join("store");
    seed_store(&src);
    let receipts_path = src.join("receipts.jsonl");
    let saved = std::fs::read(&receipts_path).unwrap();
    let mut spine = Spine::open(&src, "msx-drill", &KEY).unwrap();
    let receipts_before = spine.receipts().len();
    // Put the receipt chain on a full device.
    std::fs::remove_file(&receipts_path).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/dev/full", &receipts_path).unwrap();
    let err = spine
        .ingest(raw("a second fact"), "t3")
        .expect_err("append to a full device must fail");
    assert!(
        matches!(err, SpineError::NoSpace(_)),
        "expected typed NoSpace, got {err:?}"
    );
    assert_eq!(spine.receipts().len(), receipts_before, "failed append adds no receipt");
    spine.verify_receipts().unwrap();
    drop(spine);
    // Space frees: the real chain file returns.
    std::fs::remove_file(&receipts_path).unwrap();
    std::fs::write(&receipts_path, &saved).unwrap();
    let mut spine = Spine::open(&src, "msx-drill", &KEY).unwrap();
    spine.verify_receipts().unwrap();
    match spine.ingest(raw("a second fact"), "t3").unwrap() {
        IngestOutcome::Stored(_) => {}
        IngestOutcome::Replay(_) => panic!("recovery ingest must commit the record"),
    }
    spine.verify_receipts().unwrap();
    let _ = std::fs::remove_dir_all(&base);
}
