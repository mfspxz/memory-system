//! WO-M04B acceptance: the spine enumerate-assertions API
//! (census D3 gap (a)). Enumeration streams every
//! assertion in receipt-chain order of first mention,
//! each with its provenance and state; a scope filter
//! selects by the cited raw record's scope; the
//! enumeration count equals the graph's assertion count
//! on a store written through the public API.

use std::path::PathBuf;
use std::process;

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;

const KEY: [u8; 32] = [0x07; 32];

fn temp_dir(tag: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("mneme-spine-m04b-{}-{}", tag, process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn raw(text: &str, scope: &str, session: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: SourceKind::Chat,
        speaker: "zack".to_string(),
        session_id: session.to_string(),
        ts_observed_ms: 1_000,
        ts_valid_ms: Some(1_000),
        text: text.as_bytes().to_vec(),
        provenance_ref: format!("prov:{session}"),
        scope: scope.to_string(),
    }
}

struct Fixture {
    dir: PathBuf,
    spine: Spine,
    a1: String,
    a2: String,
    a3: String,
    closed: String,
    successor: String,
    link: String,
}

fn build_fixture(tag: &str) -> Fixture {
    let dir = temp_dir(tag);
    let mut spine = Spine::open(&dir, "tester", &KEY).unwrap();

    let raw_a_id = match spine
        .ingest(raw("Zack is allergic to shellfish", "user", "sess-a"), "t1")
        .unwrap()
    {
        IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => r.id,
    };
    let raw_b_id = match spine
        .ingest(raw("The deploy freeze starts Friday", "work", "sess-b"), "t2")
        .unwrap()
    {
        IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => r.id,
    };

    let a1 = spine
        .file_assertion(
            &AssertionInput {
                subject: "zack".to_string(),
                predicate: "allergic_to".to_string(),
                object: Term::literal(serde_json::json!("shellfish")),
                state: AssertionState::Claimed,
                raw_id: raw_a_id.clone(),
                span: "0..10".to_string(),
                valid_from_ms: Some(1_000),
            },
            "t3",
        )
        .unwrap()
        .id;

    let a2 = spine
        .file_assertion(
            &AssertionInput {
                subject: "ops".to_string(),
                predicate: "freeze_starts".to_string(),
                object: Term::literal(serde_json::json!("friday")),
                state: AssertionState::Proven,
                raw_id: raw_b_id.clone(),
                span: "0..10".to_string(),
                valid_from_ms: Some(1_000),
            },
            "t4",
        )
        .unwrap()
        .id;

    let a3 = spine
        .file_assertion(
            &AssertionInput {
                subject: "zack".to_string(),
                predicate: "phone".to_string(),
                object: Term::literal(serde_json::json!("iphone 12")),
                state: AssertionState::Claimed,
                raw_id: raw_a_id.clone(),
                span: "0..10".to_string(),
                valid_from_ms: Some(1_000),
            },
            "t5",
        )
        .unwrap()
        .id;

    let sup = spine
        .supersede(
            &a3,
            &AssertionInput {
                subject: "zack".to_string(),
                predicate: "phone".to_string(),
                object: Term::literal(serde_json::json!("pixel 9")),
                state: AssertionState::Claimed,
                raw_id: raw_a_id.clone(),
                span: "0..10".to_string(),
                valid_from_ms: Some(2_000),
            },
            2_000,
            "t6",
        )
        .unwrap();

    Fixture {
        dir,
        spine,
        a1,
        a2,
        a3,
        closed: sup.closed.id,
        successor: sup.successor.id,
        link: sup.link.id,
    }
}

// Proves that assertion_count() agrees with the number of
// items the enumeration yields, that the enumeration
// preserves chain order (including the supersession trio
// in closed/successor/link order), and that each
// enumerated assertion carries the provenance and state
// it was filed with.
#[test]
fn enumeration_matches_graph_count_and_chain_order() {
    let mut f = build_fixture("count-order");

    let count = f.spine.assertion_count().unwrap();
    assert_eq!(count, 6, "expected six assertions in the graph");

    let ids: Vec<String> = f
        .spine
        .enumerate_assertions(None)
        .map(|r| r.unwrap().id)
        .collect();

    assert_eq!(
        ids,
        vec![
            f.a1.clone(),
            f.a2.clone(),
            f.a3.clone(),
            f.closed.clone(),
            f.successor.clone(),
            f.link.clone(),
        ],
        "enumeration must preserve chain order"
    );

    // Every assertion's provenance must reference a raw
    // record, and states must match what was filed.
    let mut by_id = std::collections::HashMap::new();
    for r in f.spine.enumerate_assertions(None) {
        let a = r.unwrap();
        assert!(
            a.provenance.starts_with("raw:"),
            "provenance {:?} should start with raw:",
            a.provenance
        );
        by_id.insert(a.id.clone(), a);
    }
    assert_eq!(by_id[&f.a1].state, AssertionState::Claimed);
    assert_eq!(by_id[&f.a2].state, AssertionState::Proven);
    assert_eq!(by_id[&f.a3].state, AssertionState::Claimed);

    let _ = std::fs::remove_dir_all(&f.dir);
}

// Proves that the scope filter selects exactly the
// assertions whose cited raw record lives in that scope,
// and that an unknown scope yields nothing.
#[test]
fn enumeration_scope_filter() {
    let mut f = build_fixture("scope-filter");

    let work: Vec<String> = f
        .spine
        .enumerate_assertions(Some("work"))
        .map(|r| r.unwrap().id)
        .collect();
    assert_eq!(work, vec![f.a2.clone()], "work scope holds only a2");

    let user: Vec<String> = f
        .spine
        .enumerate_assertions(Some("user"))
        .map(|r| r.unwrap().id)
        .collect();
    assert_eq!(
        user,
        vec![
            f.a1.clone(),
            f.a3.clone(),
            f.closed.clone(),
            f.successor.clone(),
            f.link.clone(),
        ],
        "user scope holds a1, a3, and the supersession trio"
    );

    let none: Vec<String> = f
        .spine
        .enumerate_assertions(Some("nope"))
        .map(|r| r.unwrap().id)
        .collect();
    assert!(none.is_empty(), "unknown scope must yield nothing");

    let _ = std::fs::remove_dir_all(&f.dir);
}

// Proves the enumeration is a streaming iterator that
// does not hold a store lock: partially consuming and
// dropping one enumeration must not prevent a subsequent
// full enumeration from seeing every assertion.
#[test]
fn enumeration_is_streaming_and_repeatable() {
    let mut f = build_fixture("streaming");

    let first_two: Vec<String> = f
        .spine
        .enumerate_assertions(None)
        .take(2)
        .map(|r| r.unwrap().id)
        .collect();
    assert_eq!(first_two, vec![f.a1.clone(), f.a2.clone()]);

    // The partial iterator has been dropped; a fresh
    // enumeration must still see all six assertions.
    let all: Vec<String> = f
        .spine
        .enumerate_assertions(None)
        .map(|r| r.unwrap().id)
        .collect();
    assert_eq!(all.len(), 6, "second enumeration must see all assertions");

    let _ = std::fs::remove_dir_all(&f.dir);
}

// Proves that a freshly opened spine reports zero
// assertions and yields an empty enumeration.
#[test]
fn enumeration_empty_spine() {
    let dir = temp_dir("empty");
    let mut spine = Spine::open(&dir, "tester", &KEY).unwrap();

    assert_eq!(spine.assertion_count().unwrap(), 0);
    assert_eq!(spine.enumerate_assertions(None).count(), 0);
    assert_eq!(spine.enumerate_assertions(Some("user")).count(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}
