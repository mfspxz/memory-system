//! WO-FIX-6 regression — demo §13 defect 3.1: the
//! duplicate veto in `file_with_folders`.
//!
//! A successor that arrives as ordinary traffic first (a
//! plain spine filing, the write pipeline's shape) and is
//! then presented to the folder-scoped layer as a decided
//! supersession produced TWO pair outcomes: Duplicate
//! against its own already-filed copy, Supersede against
//! the predecessor. The early return on any Duplicate
//! vetoed the whole filing — nothing filed, nothing
//! superseded — and the predecessor became
//! un-supersedable through the surface.
//!
//! The fix: a Duplicate outcome suppresses a plain filing,
//! but it cannot veto an effective supersession the scoped
//! layer has decided. The control test pins the other
//! half: with no supersession decided, duplicate
//! suppression is exactly as strong as before.

use mneme_conflict::{ConflictConfig, ConflictEngine, Decision, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_filter::FilterConfig;
use mneme_folders::spine::file_with_folders;
use mneme_folders::FolderDefSet;
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x13; 32];

/// The demo §13 scenario's shifts pair (Blind-Estate v1,
/// nico-vancouver-pedicab-work): the rules decide this
/// pair supersede / anchor_transition.
const S5_TEXT: &str = "I usually work Friday to Sunday, 10am to 6pm, no night shifts.";
const S14_TEXT: &str =
    "I switched my regular shifts to Thursday to Monday, 9am to 5pm, because the weekend-only thing wasnt working.";
const RATE_TEXT: &str = "My rate at Harbour Loop is $28 an hour plus tips, paid every Friday.";

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-folders-fix6-{}-{}-{}",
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

fn defs() -> FolderDefSet {
    // One folder every fact files into: the folder rule
    // lets an in-folder supersession stand, so the engine's
    // decision is the only layer under test.
    FolderDefSet::from_json(r#"{"folders":[{"name":"everything","match_any":[{}]}]}"#).unwrap()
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
fn duplicate_outcome_cannot_veto_a_decided_supersession() {
    let dir = tmpdir("veto");
    let mut spine = Spine::open(&dir, "mneme-folders-fix6", &KEY).unwrap();
    let defs = defs();

    // The predecessor, filed plainly.
    let r_old = ingest(&mut spine, S5_TEXT, "msg:s5", "t1");
    let old = spine
        .file_assertion(&input(S5_TEXT, &r_old, 1_000), "t2")
        .unwrap();

    // The successor arrives as traffic first: a plain
    // filing, no conflict layer — the write pipeline's
    // shape in demo attempt 1.
    let r_traffic = ingest(&mut spine, S14_TEXT, "msg:s14-traffic", "t3");
    let traffic = spine
        .file_assertion(&input(S14_TEXT, &r_traffic, 2_000), "t4")
        .unwrap();

    // The decided supersession is presented through the
    // folder-scoped layer with the same successor text.
    let r_sup = ingest(&mut spine, S14_TEXT, "msg:s14-supersede", "t5");
    let outcome = file_with_folders(
        &mut spine,
        &engine(),
        &defs,
        &input(S14_TEXT, &r_sup, 3_000),
        3_500,
        3_000,
        "t6",
        &fcfg(),
    )
    .unwrap();

    // The trap was really set: the batch carries BOTH a
    // Duplicate outcome (against the traffic copy) and an
    // effective Supersede (against the predecessor).
    assert!(
        outcome
            .outcomes
            .iter()
            .any(|o| o.decision.decision == Decision::Duplicate),
        "fixture must produce a Duplicate outcome: {:?}",
        outcome.outcomes.iter().map(|o| o.payload()).collect::<Vec<_>>()
    );
    assert!(
        outcome
            .outcomes
            .iter()
            .any(|o| o.effective == Decision::Supersede),
        "fixture must produce an effective Supersede outcome: {:?}",
        outcome.outcomes.iter().map(|o| o.payload()).collect::<Vec<_>>()
    );

    // The supersession stands despite the Duplicate.
    assert_eq!(
        outcome.superseded,
        vec![old.id.clone()],
        "the decided supersession was vetoed by the Duplicate outcome"
    );
    let filed = outcome
        .filed
        .expect("the supersession's successor must be filed");
    assert_ne!(filed.id, traffic.id);

    // Spine truth: the predecessor is retired, the
    // successor stands, the lineage is complete, and the
    // chain verifies.
    let heads = spine.lookup_current(4_000).unwrap();
    assert!(!heads.iter().any(|h| h.id == old.id), "predecessor still a live head");
    assert!(heads.iter().any(|h| h.id == filed.id), "successor not a live head");
    assert_eq!(spine.lineage(&old.id).unwrap().len(), 3);
    spine.verify_receipts().unwrap();
}

#[test]
fn plain_duplicate_filing_still_suppressed() {
    let dir = tmpdir("plain");
    let mut spine = Spine::open(&dir, "mneme-folders-fix6", &KEY).unwrap();
    let defs = defs();

    let r1 = ingest(&mut spine, RATE_TEXT, "msg:rate-1", "t1");
    let first = file_with_folders(
        &mut spine,
        &engine(),
        &defs,
        &input(RATE_TEXT, &r1, 1_000),
        1_500,
        2_000,
        "t2",
        &fcfg(),
    )
    .unwrap();
    let first = first.filed.expect("first filing lands");

    // The identical statement filed again, no supersession
    // anywhere in the batch: suppression is intact.
    let r2 = ingest(&mut spine, RATE_TEXT, "msg:rate-2", "t3");
    let second = file_with_folders(
        &mut spine,
        &engine(),
        &defs,
        &input(RATE_TEXT, &r2, 2_000),
        2_500,
        3_000,
        "t4",
        &fcfg(),
    )
    .unwrap();
    assert!(
        second
            .outcomes
            .iter()
            .any(|o| o.decision.decision == Decision::Duplicate),
        "fixture must produce a Duplicate outcome"
    );
    assert!(second.filed.is_none(), "plain duplicate must file nothing");
    assert!(second.superseded.is_empty(), "plain duplicate must retire nothing");
    let heads = spine.lookup_current(3_500).unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].id, first.id);
    spine.verify_receipts().unwrap();
}
