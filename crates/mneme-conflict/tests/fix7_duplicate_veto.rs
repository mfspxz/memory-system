//! WO-FIX-7 regression — the untreated twin named in the
//! WO-FIX-6 receipt: the duplicate veto in
//! `mneme_conflict::spine::file_with_conflict`.
//!
//! Same shape as demo §13 defect 3.1, one layer down: a
//! successor filed as ordinary traffic first, then presented
//! through the conflict layer as a decided supersession,
//! produces TWO pair decisions — Duplicate against its own
//! already-filed copy and Supersede against the predecessor.
//! The any-Duplicate early return vetoed the whole filing.
//!
//! The fix mirrors WO-FIX-6 in `mneme-folders`: a Duplicate
//! decision suppresses a plain filing, but it cannot veto a
//! decided supersession. The control test pins the other
//! half: with no supersession decided, duplicate suppression
//! is exactly as strong as before.

use mneme_conflict::spine::file_with_conflict;
use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD,
};
use mneme_filter::FilterConfig;
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x17; 32];

const S5_TEXT: &str = "I usually work Friday to Sunday, 10am to 6pm, no night shifts.";
const S14_TEXT: &str =
    "I switched my regular shifts to Thursday to Monday, 9am to 5pm, because the weekend-only thing wasnt working.";
const RATE_TEXT: &str = "My rate at Harbour Loop is $28 an hour plus tips, paid every Friday.";

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-conflict-fix7-{}-{}-{}",
        std::process::id(),
        tag,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    d
}

fn engine() -> ConflictEngine {
    ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    })
}

fn fcfg() -> FilterConfig {
    FilterConfig { max_chars: 240 }
}

fn raw(text: &str, prov: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: SourceKind::Chat,
        speaker: "zack".into(),
        session_id: "s1".into(),
        ts_observed_ms: 1_000,
        ts_valid_ms: None,
        text: text.as_bytes().to_vec(),
        provenance_ref: prov.into(),
        scope: "user".into(),
    }
}

fn ingest(spine: &mut Spine, text: &str, prov: &str, ts: &str) -> String {
    match spine.ingest(raw(text, prov), ts).unwrap() {
        IngestOutcome::Stored(r) => r.id,
        IngestOutcome::Replay(r) => r.id,
    }
}

fn input(text: &str, raw_id: &str, valid_from_ms: i64) -> AssertionInput {
    AssertionInput {
        subject: "zack".into(),
        predicate: "states".into(),
        object: Term::literal(serde_json::json!(text)),
        state: AssertionState::Claimed,
        raw_id: raw_id.into(),
        span: format!("0..{}", text.len()),
        valid_from_ms: Some(valid_from_ms),
    }
}

#[test]
fn duplicate_decision_cannot_veto_a_decided_supersession() {
    let dir = tmpdir("veto");
    let mut spine = Spine::open(&dir, "mneme-conflict-fix7", &KEY).unwrap();

    // The predecessor, filed plainly.
    let r_old = ingest(&mut spine, S5_TEXT, "msg:s5", "t1");
    let old = spine
        .file_assertion(&input(S5_TEXT, &r_old, 1_000), "t2")
        .unwrap();

    // The successor arrives as traffic first: a plain filing,
    // no conflict layer.
    let r_traffic = ingest(&mut spine, S14_TEXT, "msg:s14-traffic", "t3");
    let traffic = spine
        .file_assertion(&input(S14_TEXT, &r_traffic, 2_000), "t4")
        .unwrap();

    // The decided supersession is presented through the
    // conflict layer with the same successor text.
    let r_sup = ingest(&mut spine, S14_TEXT, "msg:s14-supersede", "t5");
    let outcome = file_with_conflict(
        &mut spine,
        &engine(),
        &input(S14_TEXT, &r_sup, 3_000),
        3_500,
        3_000,
        "t6",
        &fcfg(),
    )
    .unwrap();

    // The trap was really set: BOTH a Duplicate decision
    // (against the traffic copy) and a Supersede decision
    // (against the predecessor) are present.
    assert!(
        outcome.decisions.iter().any(|d| d.decision == Decision::Duplicate),
        "fixture must produce a Duplicate decision: {:?}",
        outcome.decisions
    );
    assert!(
        outcome.decisions.iter().any(|d| d.decision == Decision::Supersede),
        "fixture must produce a Supersede decision: {:?}",
        outcome.decisions
    );

    // The supersession stands despite the Duplicate.
    assert_eq!(
        outcome.superseded,
        vec![old.id.clone()],
        "the decided supersession was vetoed by the Duplicate decision"
    );
    let filed = outcome.filed.expect("the supersession's successor must be filed");
    assert_ne!(filed.id, traffic.id);

    let heads = spine.lookup_current(4_000).unwrap();
    assert!(!heads.iter().any(|h| h.id == old.id), "predecessor still a live head");
    assert!(heads.iter().any(|h| h.id == filed.id), "successor not a live head");
    assert_eq!(spine.lineage(&old.id).unwrap().len(), 3);
    spine.verify_receipts().unwrap();
}

#[test]
fn plain_duplicate_filing_still_suppressed() {
    let dir = tmpdir("plain");
    let mut spine = Spine::open(&dir, "mneme-conflict-fix7", &KEY).unwrap();

    let r1 = ingest(&mut spine, RATE_TEXT, "msg:rate-1", "t1");
    let first = file_with_conflict(
        &mut spine,
        &engine(),
        &input(RATE_TEXT, &r1, 1_000),
        1_500,
        2_000,
        "t2",
        &fcfg(),
    )
    .unwrap();
    let first = first.filed.expect("first filing lands");

    let r2 = ingest(&mut spine, RATE_TEXT, "msg:rate-2", "t3");
    let second = file_with_conflict(
        &mut spine,
        &engine(),
        &input(RATE_TEXT, &r2, 2_000),
        2_500,
        3_000,
        "t4",
        &fcfg(),
    )
    .unwrap();
    assert!(
        second.decisions.iter().any(|d| d.decision == Decision::Duplicate),
        "fixture must produce a Duplicate decision"
    );
    assert!(second.filed.is_none(), "plain duplicate must file nothing");
    assert!(second.superseded.is_empty(), "plain duplicate must retire nothing");
    let heads = spine.lookup_current(3_500).unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].id, first.id);
    spine.verify_receipts().unwrap();
}
