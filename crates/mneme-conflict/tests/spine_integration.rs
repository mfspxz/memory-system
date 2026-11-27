//! Spine integration: decisions over real chain heads, applied
//! through the spine's own receipted transitions.

use mneme_conflict::spine::file_with_conflict;
use mneme_conflict::{ConflictConfig, ConflictEngine, Decision, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_filter::FilterConfig;
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x07; 32];

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-conflict-test-{}-{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&d);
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

fn ingest(spine: &mut Spine, text: &str, ts: &str) -> String {
    match spine.ingest(raw(text), ts).unwrap() {
        IngestOutcome::Stored(r) => r.id,
        IngestOutcome::Replay(r) => r.id,
    }
}

fn input(
    subject: &str,
    predicate: &str,
    object: &str,
    state: AssertionState,
    raw_id: &str,
) -> AssertionInput {
    AssertionInput {
        subject: subject.into(),
        predicate: predicate.into(),
        object: Term::literal(serde_json::json!(object)),
        state,
        raw_id: raw_id.into(),
        // The fixture records are single sentences; the
        // citation covers the whole record (post-MSX-088 the
        // successor's span must state its object value).
        span: "0..1000".into(),
        valid_from_ms: Some(1_000),
    }
}

#[test]
fn safety_retirement_refused_through_the_spine() {
    let dir = tmpdir("safety");
    let mut spine = Spine::open(&dir, "mneme-conflict-test", &KEY).unwrap();

    // A proven safety fact, filed from the user's own words.
    let r1 = ingest(&mut spine, "My medication is aspirin every morning", "t1");
    let aspirin = spine
        .file_assertion(
            &input("zack", "medication", "aspirin", AssertionState::Proven, &r1),
            "t2",
        )
        .unwrap();

    // The switch statement arrives. The engine must refuse
    // the retirement: no reversal naming the item.
    let r2 = ingest(&mut spine, "I switched my medication to ibuprofen", "t3");
    let receipts_before = spine.receipts().len();
    let outcome = file_with_conflict(
        &mut spine,
        &engine(),
        &input("zack", "medication", "ibuprofen", AssertionState::Claimed, &r2),
        1_500,
        2_000,
        "t4",
        &fcfg(),
    )
    .unwrap();

    assert_eq!(outcome.decisions.len(), 1);
    let d = &outcome.decisions[0];
    assert_eq!(d.decision, Decision::RefuseRetirement);
    assert_eq!(d.rule, "safety_reversal_required");
    assert_eq!(d.receipt.payload()["decision"], "refuse_retirement");
    // Nothing was superseded; the proven fact still stands.
    assert!(outcome.superseded.is_empty());
    let heads = spine.lookup_current(2_500).unwrap();
    assert!(heads.iter().any(|a| a.id == aspirin.id));
    // The only new spine receipt is the newcomer's own
    // filing — no assertion_superseded transition exists.
    assert_eq!(spine.receipts().len(), receipts_before + 1);
    assert!(spine
        .receipts()
        .iter()
        .all(|e| e["payload"]["kind"] != "assertion_superseded"));
    spine.verify_receipts().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clean_supersede_applied_through_the_spine() {
    let dir = tmpdir("supersede");
    let mut spine = Spine::open(&dir, "mneme-conflict-test", &KEY).unwrap();

    let r1 = ingest(&mut spine, "My primary card is a Visa", "t1");
    let visa = spine
        .file_assertion(
            &input("zack", "primary_card", "Visa", AssertionState::Claimed, &r1),
            "t2",
        )
        .unwrap();

    let r2 = ingest(&mut spine, "I switched my primary card to a Mastercard", "t3");
    let outcome = file_with_conflict(
        &mut spine,
        &engine(),
        &input("zack", "primary_card", "Mastercard", AssertionState::Claimed, &r2),
        1_500,
        2_000,
        "t4",
        &fcfg(),
    )
    .unwrap();

    assert_eq!(outcome.superseded, vec![visa.id.clone()]);
    assert!(outcome
        .decisions
        .iter()
        .any(|d| d.decision == Decision::Supersede && d.rule == "slot_transition"));
    let successor = outcome.filed.expect("successor filed");
    // Lineage: original + closed + successor; standing reads
    // resolve to the successor after the close.
    let lin = spine.lineage(&visa.id).unwrap();
    assert_eq!(lin.len(), 3);
    let heads = spine.lookup_current(2_500).unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].id, successor.id);
    // The original is byte-intact.
    let orig = spine.get_assertion(&visa.id).unwrap().unwrap();
    assert_eq!(orig.valid_to_ms, None);
    spine.verify_receipts().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
