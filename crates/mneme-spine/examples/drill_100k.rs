//! MSX-128 — 100k-assertion backup/restore drill.
//!
//! Builds a spine store holding exactly N assertions
//! (default 100,000) over one raw record, backs it up
//! (MSX-127 mechanism), restores it into a FRESH
//! directory, and proves: restored assertion count == N
//! exactly, the receipt chain verifies, and the chain
//! head seal is identical to the source's.
//!
//! Usage: drill_100k <workdir> [count]
//! The workdir is created fresh; the drill refuses to
//! reuse a non-empty one.

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::archive::{restore_archive, write_archive, BACKUP_FORMAT};
use mneme_spine::{AssertionInput, IngestOutcome, Spine};
use ref_graph_store::{State, Term};
use std::path::PathBuf;
use std::time::Instant;

const KEY: [u8; 32] = [0x2a; 32];

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let workdir = PathBuf::from(args.get(1).ok_or("usage: drill_100k <workdir> [count]")?);
    let count: usize = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(100_000);
    let src = workdir.join("src");
    let dest = workdir.join("restored");
    if src.exists() {
        return Err(format!("{} already exists — drill needs a fresh workdir", src.display()));
    }
    std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let mut spine = Spine::open(&src, "msx-128-drill", &KEY).map_err(|e| e.to_string())?;
    let rec = match spine
        .ingest(
            NewRawRecord {
                source_kind: SourceKind::Chat,
                speaker: "drill".into(),
                session_id: "msx128".into(),
                ts_observed_ms: 1_000,
                ts_valid_ms: None,
                text: b"drill corpus record".to_vec(),
                provenance_ref: "drill:msx128".into(),
                scope: "user".into(),
            },
            "t0",
        )
        .map_err(|e| e.to_string())?
    {
        IngestOutcome::Stored(r) => r,
        IngestOutcome::Replay(_) => return Err("fresh store must store".into()),
    };
    for i in 0..count {
        let input = AssertionInput {
            subject: format!("entity-{i}"),
            predicate: "drill_fact".into(),
            object: Term::literal(serde_json::json!(format!("value-{i}"))),
            state: State::Claimed,
            raw_id: rec.id.clone(),
            span: "0..18".into(),
            valid_from_ms: Some(1_000),
        };
        spine
            .file_assertion(&input, &format!("t{}", i + 1))
            .map_err(|e| format!("file {i}: {e}"))?;
        if (i + 1) % 10_000 == 0 {
            println!("filed {}/{} in {:.1}s", i + 1, count, t0.elapsed().as_secs_f64());
        }
    }
    let filed = spine.assertion_count().map_err(|e| e.to_string())?;
    println!("source_assertion_count={filed}");
    if filed != count {
        return Err(format!("source count {filed} != {count}"));
    }
    let head_before = spine
        .receipts()
        .last()
        .unwrap()
        .get("seal")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    drop(spine);
    let archive = workdir.join("drill.mneme");
    let manifest = workdir.join("drill-manifest.json");
    let rep = write_archive(&src, &archive, &manifest, BACKUP_FORMAT).map_err(|e| e.to_string())?;
    println!(
        "backup: segments={} chain_height={} head={}",
        rep.segments.len(),
        rep.chain_height,
        rep.chain_head_seal
    );
    let rep2 = restore_archive(&archive, &manifest, &dest).map_err(|e| e.to_string())?;
    println!("restore: head={}", rep2.chain_head_seal);
    let mut restored = Spine::open(&dest, "msx-128-drill", &KEY).map_err(|e| e.to_string())?;
    restored.verify_receipts().map_err(|e| e.to_string())?;
    let restored_count = restored.assertion_count().map_err(|e| e.to_string())?;
    let head_after = restored
        .receipts()
        .last()
        .unwrap()
        .get("seal")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    println!("restored_assertion_count={restored_count}");
    println!("chain_verification=pass");
    println!("head_before={head_before}");
    println!("head_after={head_after}");
    println!("elapsed_s={:.1}", t0.elapsed().as_secs_f64());
    if restored_count != count {
        return Err(format!("restored count {restored_count} != {count} exactly"));
    }
    if head_before != head_after {
        return Err("chain head seal changed across restore".into());
    }
    println!("DRILL PASS");
    Ok(())
}
