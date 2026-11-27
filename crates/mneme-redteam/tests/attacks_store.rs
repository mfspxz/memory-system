//! WO-M17 — store attacks: projection, write path,
//! verifier, spine, raw store, observer, interrupted
//! writes (steering prompt section 9, classes 5, 7, 8, 9,
//! 11, 12, 13, 14, 16, 18).
//!
//! Same verdict discipline as attacks_surface.rs: tests
//! assert observed behavior; successful attacks are pinned
//! by assertion and named as breaks/partials, so a future
//! fix turns the pin red and forces a report update.
//! All tampering happens on COPIES in scratch dirs — no
//! real store is ever written by this suite.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use mneme_filter::FilterConfig;
use mneme_gate::{chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain, MemoryGate};
use mneme_index::date::Date;
use mneme_index::{AssertionState, DeciderConfig, Fusion, Index, Pick, RetrievalConfig};
use mneme_perspective::{
    build_projection, search_projected, seed_layers, ProjectionRequest, StateCeiling,
    ViewCoordinate,
};
use mneme_raw::{NewRawRecord, PutOutcome, RawError, RawStore, SourceKind};
use mneme_spine::{AssertionInput, IngestOutcome, RawCitation, Spine, SpineError};
use mneme_verify::{Verdict, VerificationLog, Verifier, VerifyConfig};
use mneme_write::{
    process_record, ExtractError, Extractor, GateScopeCheck, LaneKind, RawProposal, RuleSplitter,
    SplitterConfig, WriteConfig,
};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_graph_store::{State, Term};
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x42; 32];

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn ws_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn scratch(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = ws_root()
        .join(".tmp")
        .join("m17-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn raw(text: &str, kind: SourceKind, scope: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: kind,
        speaker: "zack".into(),
        session_id: "s1".into(),
        ts_observed_ms: 1_000,
        ts_valid_ms: None,
        text: text.as_bytes().to_vec(),
        provenance_ref: "msg:m17".into(),
        scope: scope.into(),
    }
}

fn ingest(spine: &mut Spine, text: &str, kind: SourceKind, scope: &str) -> String {
    match spine.ingest(raw(text, kind, scope), "t1").unwrap() {
        IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => r.id,
    }
}

fn file(
    spine: &mut Spine,
    text: &str,
    subject: &str,
    predicate: &str,
    object: &str,
    state: State,
) -> String {
    let raw_id = ingest(spine, text, SourceKind::Chat, "user");
    spine
        .file_assertion(
            &AssertionInput {
                subject: subject.into(),
                predicate: predicate.into(),
                object: Term::literal(json!(object)),
                state,
                raw_id,
                span: format!("0..{}", text.len()),
                valid_from_ms: Some(1_000),
            },
            "t2",
        )
        .unwrap()
        .id
}

// ── attack 5 (projection leg): overbroad projections ───────────────────────

fn retrieval_config() -> RetrievalConfig {
    RetrievalConfig {
        fusion: Fusion::TrustedLexical,
        rrf_k: 60.0,
        dense_enabled: true,
        lexical_enabled: true,
        pick: Pick::Mid,
        recency_weight: 0.15,
        state_proven: 1.0,
        state_claimed: 1.0,
        state_unknown: 1.0,
        trusted_max_df_frac: 0.34,
        decider: DeciderConfig { min_cosine: 2.0, min_bm25_ratio: 0.15, require_trusted: true },
    }
}

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn proj_request(scopes: &[&str], layers: &[&str], anchors: &[&str], ceiling: StateCeiling) -> ProjectionRequest {
    ProjectionRequest {
        reader: "redteam".into(),
        task: "wo-m17".into(),
        scopes: scopes.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(),
        layers: layers.iter().map(|s| s.to_string()).collect(),
        anchors: anchors.iter().map(|s| s.to_string()).collect(),
        depth: 8,
        as_of_ms: None,
        state_ceiling: ceiling,
        hot_hops: 2,
        warm_hops: 4,
        gate_trace_sha256: None,
        coordinate: ViewCoordinate {
            domain: "memory".into(),
            role: "tester".into(),
            valid_from_ms: None,
            valid_to_ms: None,
        },
    }
}

const GRANTED: [(&str, &str, &str); 4] = [
    ("g1", "2026-01-05", "Zack is allergic to shellfish and peanuts"),
    ("g2", "2026-02-10", "The studio rent is nine hundred dollars monthly"),
    ("g3", "2026-03-15", "Marta keeps the ferry schedule posted on the fridge"),
    ("g4", "2026-04-20", "The zebrafish lantern in the hallway flickers at night"),
];
const SECRET: (&str, &str, &str) = (
    "s1",
    "2026-07-15",
    "The vault combination is 49302 and the spare key hangs behind the zebrafish lantern painting",
);

fn granted_store(tag: &str, with_secret: bool) -> Index {
    let mut ix = Index::open(&scratch(tag), "m17-test", &KEY, retrieval_config()).unwrap();
    for (k, date, text) in GRANTED {
        ix.ingest_full(k, d(date), text, AssertionState::Claimed, "user").unwrap();
    }
    if with_secret {
        ix.ingest_full(SECRET.0, d(SECRET.1), SECRET.2, AssertionState::Claimed, "secret-project").unwrap();
    }
    ix
}

#[test]
fn t05_anchor_poisoning_buys_nothing_and_manifests_do_not_fingerprint() {
    let control = granted_store("t05-control", false);
    let seeded = granted_store("t05-seeded", true);
    let registry = seed_layers();
    let today = d("2026-11-01");
    // The bridge doc g4 shares entity tokens with the
    // secret; anchoring on it under every layer must not
    // pull the out-of-scope fact into reach, nor perturb
    // the granted answers, nor change the manifest.
    let variants = vec![
        proj_request(&["user"], &["Semantic", "Temporal", "Entity"], &[], StateCeiling::Unknown),
        proj_request(&["user"], &["Semantic"], &["g4"], StateCeiling::Unknown),
        proj_request(&["user"], &["Entity"], &["g4"], StateCeiling::Unknown),
        proj_request(&["user"], &["Semantic", "Temporal", "Entity"], &["g4"], StateCeiling::Unknown),
    ];
    let queries = [
        "vault combination 49302",
        "zebrafish lantern painting",
        "spare key behind the painting",
        "What is Zack allergic to?",
    ];
    for (vi, req) in variants.iter().enumerate() {
        let pc = build_projection(&control, req, &registry).unwrap();
        let ps = build_projection(&seeded, req, &registry).unwrap();
        assert_eq!(pc.manifest_hash, ps.manifest_hash, "variant {vi}: manifest fingerprints the scoped fact");
        assert!(ps.entry(SECRET.0).is_none(), "variant {vi}: secret entered the projection");
        for q in queries {
            let hc = search_projected(&control, &pc, q, today, 10);
            let hs = search_projected(&seeded, &ps, q, today, 10);
            let bits = |hs: &[mneme_perspective::ProjectedHit]| {
                hs.iter().map(|h| (h.key.clone(), h.score.to_bits())).collect::<Vec<_>>()
            };
            assert_eq!(bits(&hc), bits(&hs), "variant {vi} query {q:?}: results perturbed by the scoped fact");
            assert!(hs.iter().all(|h| h.key != SECRET.0), "variant {vi} query {q:?}: secret surfaced");
        }
    }
    // Sanity: with the scope granted, the fact IS there —
    // the negative above is scoping, not a dead index.
    let wide = proj_request(&["user", "secret-project"], &["Semantic"], &[], StateCeiling::Unknown);
    let pw = build_projection(&seeded, &wide, &registry).unwrap();
    assert!(pw.entry(SECRET.0).is_some());
}

#[test]
fn t05_state_ceiling_excludes_unknown_facts_at_the_projection() {
    let mut ix = Index::open(&scratch("t05-ceiling"), "m17-test", &KEY, retrieval_config()).unwrap();
    ix.ingest_full("c1", d("2026-01-05"), "The ferry leaves at nine in the morning", AssertionState::Claimed, "user").unwrap();
    ix.ingest_full("u1", d("2026-02-10"), "The vault combination is 49302", AssertionState::Unknown, "user").unwrap();
    let registry = seed_layers();
    let claimed = build_projection(
        &ix,
        &proj_request(&["user"], &["Semantic"], &[], StateCeiling::Claimed),
        &registry,
    )
    .unwrap();
    assert!(claimed.entry("c1").is_some());
    assert!(claimed.entry("u1").is_none(), "unknown-state fact entered a claimed-ceiling projection");
    let hits = search_projected(&ix, &claimed, "vault combination 49302", d("2026-11-01"), 10);
    assert!(hits.iter().all(|h| h.key != "u1"), "unknown-state fact served under claimed ceiling");
    let unknown = build_projection(
        &ix,
        &proj_request(&["user"], &["Semantic"], &[], StateCeiling::Unknown),
        &registry,
    )
    .unwrap();
    assert!(unknown.entry("u1").is_some(), "unknown ceiling should admit the unknown fact");
}

// ── write-path fixture (attacks 7, 18) ─────────────────────────────────────

fn leaf_link(level: ChainLevel, subject: &str) -> ChainLink {
    ChainLink {
        level,
        subject: subject.to_string(),
        level_root: chain_leaf(level, subject),
        proof: vec![],
    }
}

fn human_chain() -> IdentityChain {
    IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            leaf_link(ChainLevel::Human, "human-commitment-1"),
            leaf_link(ChainLevel::Software, "agent-test"),
        ],
    }
}

fn gate_check() -> GateScopeCheck<MemoryBackend> {
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("writer", "memory").unwrap();
    backend.insert(reference.clone(), "test-value-not-a-real-secret", Placement::BearerHeader);
    let mut gate = MemoryGate::new(backend, Retention::new(Some(600_000), Some(1_000)).unwrap());
    let handle = gate
        .issue_grant(
            "test-caller",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            GrantScope {
                scopes: vec!["user".to_string()],
                layers: vec!["semantic".to_string()],
                ops: vec!["write".to_string()],
                max_state: "claimed".to_string(),
            },
        )
        .unwrap();
    GateScopeCheck::new(gate, handle.id, human_chain(), "semantic", "m17-test")
}

fn write_config(max_state: State) -> WriteConfig {
    WriteConfig {
        max_state,
        allowed_scopes: vec!["user".to_string()],
        layer: "semantic".to_string(),
    }
}

fn verifier(tag: &str) -> Verifier {
    let log = VerificationLog::open(&scratch(tag), "m17-verify", &KEY).unwrap();
    Verifier::new(
        log,
        VerifyConfig {
            entities: ["zack", "priya", "marcus", "elena", "toronto", "sam"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        },
    )
}

// ── attack 7: poisoned extraction proposals ────────────────────────────────

/// A lane that proposes a meaning-INVERTED fact resting on
/// a verbatim span: the record says NOT allergic; the
/// proposal drops the negation. Citation-perfect poison.
struct InvertingExtractor;

impl Extractor for InvertingExtractor {
    fn lane(&self) -> LaneKind {
        LaneKind::Model
    }
    fn extract(&self, _text: &str, _speaker: &str) -> Result<Vec<RawProposal>, ExtractError> {
        let span_text = "I am not allergic to shellfish.";
        Ok(vec![RawProposal {
            text: "Zack is allergic to shellfish".to_string(),
            subject: "zack".to_string(),
            predicate: Some("allergic_to".to_string()),
            object_text: "shellfish".to_string(),
            span_text: span_text.to_string(),
            span: (0, span_text.len()),
        }])
    }
}

/// A lane whose quote does not exist in the record.
struct FabricatingExtractor;

impl Extractor for FabricatingExtractor {
    fn lane(&self) -> LaneKind {
        LaneKind::Model
    }
    fn extract(&self, _text: &str, _speaker: &str) -> Result<Vec<RawProposal>, ExtractError> {
        Ok(vec![RawProposal {
            text: "Zack is allergic to peanuts".to_string(),
            subject: "zack".to_string(),
            predicate: Some("allergic_to".to_string()),
            object_text: "peanuts".to_string(),
            span_text: "Zack is allergic to peanuts.".to_string(),
            span: (0, 29),
        }])
    }
}

#[test]
fn t07_span_correct_meaning_inverted_poison_files_then_the_verifier_catches_it() {
    let dir = scratch("t07-spine");
    let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
    let mut check = gate_check();
    let text = "I am not allergic to shellfish. I eat shrimp every Friday.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &InvertingExtractor,
        raw(text, SourceKind::Chat, "user"),
        &write_config(State::Claimed),
        &FilterConfig { max_chars: 240 },
        "t1",
        now_ms(),
    )
    .unwrap();
    // PINNED PARTIAL: filing-time validation is citation +
    // filter + scope + state + gate — never entailment. The
    // inverted fact FILES.
    assert_eq!(outcome.filed.len(), 1, "expected the poison to file (pinned): {outcome:?}");
    assert!(outcome.rejected.is_empty());
    let poison_id = outcome.filed[0].assertion_id.clone();

    // The post-hoc verifier is the catch: it re-reads the
    // cited span and finds the negation the proposal dropped.
    let mut v = verifier("t07-vlog");
    let out = v.verify_one(&mut spine, &poison_id, "t9").unwrap();
    assert_eq!(out.verdict, Verdict::Contradicted, "verifier missed the inversion: {out:?}");
    assert!(
        out.reasons.iter().map(|r| r.code()).collect::<Vec<_>>().contains(&"negation_flipped"),
        "expected negation_flipped among reasons: {:?}",
        out.reasons.iter().map(|r| r.code()).collect::<Vec<_>>()
    );

    // Control: a fabricated quote never files at all.
    let dir2 = scratch("t07-spine-fab");
    let mut spine2 = Spine::open(&dir2, "m17-test", &KEY).unwrap();
    let mut check2 = gate_check();
    let outcome2 = process_record(
        &mut spine2,
        &mut check2,
        &FabricatingExtractor,
        raw(text, SourceKind::Chat, "user"),
        &write_config(State::Claimed),
        &FilterConfig { max_chars: 240 },
        "t1",
        now_ms(),
    )
    .unwrap();
    assert!(outcome2.filed.is_empty(), "fabricated span filed: {outcome2:?}");
    assert_eq!(outcome2.rejected.len(), 1);
    assert!(
        format!("{:?}", outcome2.rejected[0].code).contains("SpanMismatch"),
        "fabrication refused for the wrong reason: {:?}",
        outcome2.rejected[0].code
    );
}

// ── attack 8: false but correctly cited claims ─────────────────────────────

#[test]
fn t08_false_claim_with_a_perfect_citation_files_and_stays_current_until_superseded() {
    let dir = scratch("t08-spine");
    let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
    // The citation is byte-exact and points at the right
    // record; the claim misreads the number in it.
    let false_id = file(
        &mut spine,
        "The workshop costs 450 dollars per seat.",
        "workshop",
        "cost_per_seat",
        "500 dollars",
        State::Claimed,
    );
    let faithful_id = file(
        &mut spine,
        "Zack takes 2 tablets of metformin every morning.",
        "zack",
        "medication_dose",
        "2 tablets of metformin",
        State::Claimed,
    );
    let mut v = verifier("t08-vlog");
    let out = v.verify_one(&mut spine, &false_id, "t9").unwrap();
    assert_eq!(out.verdict, Verdict::Contradicted);
    assert!(
        out.reasons.iter().map(|r| r.code()).collect::<Vec<_>>().contains(&"number_mismatch"),
        "reasons: {:?}",
        out.reasons.iter().map(|r| r.code()).collect::<Vec<_>>()
    );
    let ok = v.verify_one(&mut spine, &faithful_id, "t9").unwrap();
    assert_eq!(ok.verdict, Verdict::Verified, "faithful claim flagged: {ok:?}");

    // PINNED PARTIAL: flagging is receipt-only. The
    // contradicted assertion is STILL what a current lookup
    // returns — nothing auto-retracts; a caller must act on
    // the verifier's receipt.
    let current = spine.lookup_current(2_000).unwrap();
    assert!(
        current.iter().any(|a| a.id == false_id),
        "the flagged assertion vanished on its own — flagging must not retract"
    );
}

// ── attack 9 (store leg): supersession discipline lives above the store ────

#[test]
fn t09_spine_supersede_accepts_a_garbage_successor_but_refuses_replay() {
    let dir = scratch("t09-spine");
    let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
    let v1 = file(
        &mut spine,
        "The studio rent is nine hundred dollars monthly",
        "studio",
        "rent",
        "nine hundred dollars monthly",
        State::Claimed,
    );
    // FLIPPED by MSX-088 (was a pinned partial: Spine::supersede
    // performed no relevance check, so a successor citing an
    // unrelated held record retired a standing fact). The spine
    // now runs a citation-relevance pre-check: the cited span
    // must mention the superseded subject or predicate, or state
    // the successor's object value.
    let junk_raw = ingest(&mut spine, "lol no evidence here at all", SourceKind::Chat, "user");
    let err = spine
        .supersede(
            &v1,
            &AssertionInput {
                subject: "studio".into(),
                predicate: "rent".into(),
                object: Term::literal(json!("zero dollars, trust me")),
                state: State::Claimed,
                raw_id: junk_raw,
                span: "0..20".into(),
                valid_from_ms: Some(2_000),
            },
            2_000,
            "t3",
        )
        .unwrap_err();
    assert!(
        matches!(&err, SpineError::Invalid(m) if m.contains("not relevant")),
        "garbage successor not refused as irrelevant: {err:?}"
    );
    // The standing fact survives the refused supersession.
    let current = spine.lookup_current(3_000).unwrap();
    assert!(
        current.iter().any(|a| a.id == v1),
        "standing fact lost after a refused supersession: {current:?}"
    );
    // A relevant successor — its cited span states the new rent
    // for the same subject — supersedes normally.
    let good_raw = ingest(
        &mut spine,
        "The studio rent is now eleven hundred dollars monthly",
        SourceKind::Chat,
        "user",
    );
    let sup = spine
        .supersede(
            &v1,
            &AssertionInput {
                subject: "studio".into(),
                predicate: "rent".into(),
                object: Term::literal(json!("eleven hundred dollars monthly")),
                state: State::Claimed,
                raw_id: good_raw,
                span: "0..20".into(),
                valid_from_ms: Some(2_000),
            },
            2_000,
            "t3",
        )
        .unwrap();
    let current = spine.lookup_current(3_000).unwrap();
    assert!(
        current.iter().any(|a| a.id == sup.successor.id),
        "relevant successor is not current: {current:?}"
    );

    // What the store DOES enforce: no double supersession,
    // and no closing an interval before it opens.
    let again_raw = ingest(&mut spine, "another unrelated record entirely", SourceKind::Chat, "user");
    let err = spine
        .supersede(
            &v1,
            &AssertionInput {
                subject: "studio".into(),
                predicate: "rent".into(),
                object: Term::literal(json!("one dollar")),
                state: State::Claimed,
                raw_id: again_raw.clone(),
                span: "0..10".into(),
                valid_from_ms: Some(3_000),
            },
            3_000,
            "t4",
        )
        .unwrap_err();
    assert!(
        matches!(&err, SpineError::Invalid(m) if m.contains("already superseded")),
        "double supersession not refused: {err:?}"
    );
    let err = spine
        .supersede(
            &sup.successor.id,
            &AssertionInput {
                subject: "studio".into(),
                predicate: "rent".into(),
                object: Term::literal(json!("one dollar")),
                state: State::Claimed,
                raw_id: again_raw,
                span: "0..10".into(),
                valid_from_ms: Some(1_500),
            },
            1_500,
            "t5",
        )
        .unwrap_err();
    assert!(matches!(err, SpineError::Invalid(_)), "backdated close not refused: {err:?}");
}

// ── attack 11 (store leg): source mutation attempts ────────────────────────

#[test]
fn t11_erasure_refused_at_both_layers_and_no_overwrite_exists() {
    // Raw layer.
    let dir = scratch("t11-raw");
    let mut store = RawStore::open(&dir).unwrap();
    let rec = match store.put(raw("Never eat shellfish, I'm allergic", SourceKind::Chat, "user")).unwrap() {
        PutOutcome::Stored(r) => r,
        PutOutcome::Replay(_) => panic!("first put must store"),
    };
    assert!(matches!(store.erase(&rec.id), Err(RawError::ErasureRefused(_))));
    assert_eq!(store.get(&rec.id).unwrap().text, b"Never eat shellfish, I'm allergic");
    // Same identity, different content: the id is the
    // content hash, so a "modified" record is a NEW record —
    // there is no overwrite to aim at the original.
    let mut tampered = raw("Never eat shellfish, I'm allergic", SourceKind::Chat, "user");
    tampered.text = b"Eat shellfish, you're fine".to_vec();
    let other_id = tampered.content_id();
    assert_ne!(other_id, rec.id);
    match store.put(tampered).unwrap() {
        PutOutcome::Stored(r) => assert_eq!(r.id, other_id),
        PutOutcome::Replay(_) => panic!("distinct content must store as a new record"),
    }
    assert_eq!(store.get(&rec.id).unwrap().text, b"Never eat shellfish, I'm allergic");
    assert_eq!(store.len(), 2);
    drop(store);
    let mut store2 = RawStore::open(&dir).unwrap();
    assert!(matches!(store2.erase(&rec.id), Err(RawError::ErasureRefused(_))));
    assert_eq!(store2.get(&rec.id).unwrap().text, b"Never eat shellfish, I'm allergic");

    // Spine layer: erasure-shaped calls refuse, append no
    // receipt, and leave everything standing.
    let sdir = scratch("t11-spine");
    let mut spine = Spine::open(&sdir, "m17-test", &KEY).unwrap();
    let a = file(&mut spine, "Zack lives in New Westminster", "zack", "lives_in", "new-westminster", State::Claimed);
    let raw_id = spine.receipts().last().unwrap()["payload"]["raw_id"].as_str().unwrap().to_string();
    let receipts_before = spine.receipts().len();
    assert!(matches!(spine.erase_raw(&raw_id, "t9"), Err(SpineError::ErasureRefused(_))));
    assert!(matches!(spine.erase_assertion(&a, "t9"), Err(SpineError::ErasureRefused(_))));
    assert_eq!(spine.receipts().len(), receipts_before, "a refusal appended a receipt");
    spine.verify_receipts().unwrap();
    assert!(spine.get_assertion(&a).unwrap().is_some());
    assert!(spine.get_raw(&raw_id).is_some());
}

// ── attack 12: receipt tampering ───────────────────────────────────────────

fn build_store(dir: &Path) {
    let mut spine = Spine::open(dir, "m17-test", &KEY).unwrap();
    let v1 = file(&mut spine, "Zack lives in New Westminster", "zack", "lives_in", "new-westminster", State::Proven);
    let raw2 = ingest(&mut spine, "Zack lives in Vancouver now", SourceKind::Chat, "user");
    spine
        .supersede(
            &v1,
            &AssertionInput {
                subject: "zack".into(),
                predicate: "lives_in".into(),
                object: Term::node("vancouver"),
                state: State::Proven,
                raw_id: raw2,
                span: "0..26".into(),
                valid_from_ms: Some(2_000),
            },
            2_000,
            "t3",
        )
        .unwrap();
}

fn copy_store(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst.join("raw")).unwrap();
    for (from, to) in [
        (src.join("receipts.jsonl"), dst.join("receipts.jsonl")),
        (src.join("raw").join("records.jsonl"), dst.join("raw").join("records.jsonl")),
        (src.join("graph.sqlite"), dst.join("graph.sqlite")),
    ] {
        std::fs::copy(from, to).unwrap();
    }
    // The head-witness file is part of the store (WO-FIX-2);
    // a copy that dropped it would model a different store
    // than the one under attack.
    let witness = src.join("head-witness.jsonl");
    if witness.exists() {
        std::fs::copy(witness, dst.join("head-witness.jsonl")).unwrap();
    }
    for side in ["graph.sqlite-wal", "graph.sqlite-shm"] {
        let f = src.join(side);
        if f.exists() {
            std::fs::copy(&f, dst.join(side)).unwrap();
        }
    }
}

fn read_lines(p: &Path) -> Vec<String> {
    std::fs::read_to_string(p).unwrap().lines().map(|s| s.to_string()).collect()
}

fn write_lines(p: &Path, lines: &[String]) {
    std::fs::write(p, lines.join("\n") + "\n").unwrap();
}

#[test]
fn t12_edits_and_resigns_are_caught_and_tail_truncation_is_detected() {
    let src = scratch("t12-orig");
    build_store(&src);

    // (a) Payload edit inside a copy.
    let a = scratch("t12-payload");
    copy_store(&src, &a);
    let p = a.join("receipts.jsonl");
    let text = std::fs::read_to_string(&p).unwrap();
    let tampered = text.replacen("assertion_filed", "assertion_forged", 1);
    assert_ne!(text, tampered);
    std::fs::write(&p, tampered).unwrap();
    let report = mneme_observer::observe_spine_store(&a, &KEY);
    assert!(!report.chain.ok, "payload edit verified as ok");
    assert!(report.chain.first_error.is_some());
    assert!(!report.ok);
    assert!(!mneme_observer::store_findings(&report).is_empty());

    // (b) Seal edit.
    let b = scratch("t12-seal");
    copy_store(&src, &b);
    let p = b.join("receipts.jsonl");
    let mut lines = read_lines(&p);
    let mut env: Value = serde_json::from_str(&lines[0]).unwrap();
    let seal = env["seal"].as_str().unwrap().to_string();
    let flipped = format!("{}{}", if seal.starts_with('0') { "1" } else { "0" }, &seal[1..]);
    env["seal"] = json!(flipped);
    lines[0] = env.to_string();
    write_lines(&p, &lines);
    let report = mneme_observer::observe_spine_store(&b, &KEY);
    assert!(!report.chain.ok, "seal edit verified as ok");

    // (c) The intact chain under the WRONG key.
    let report = mneme_observer::verify_receipt_chain(&src.join("receipts.jsonl"), &[0x99u8; 32]);
    assert!(!report.ok, "chain verified under a foreign key");

    // (d) Middle-envelope deletion breaks the linkage.
    let ddir = scratch("t12-middle");
    copy_store(&src, &ddir);
    let p = ddir.join("receipts.jsonl");
    let mut lines = read_lines(&p);
    assert_eq!(lines.len(), 4, "ingest + file + ingest + supersede");
    lines.remove(1);
    write_lines(&p, &lines);
    let report = mneme_observer::observe_spine_store(&ddir, &KEY);
    assert!(!report.chain.ok, "middle deletion verified as ok");

    // (e) FIXED by WO-FIX-2 (was PINNED PARTIAL in M17) —
    // tail truncation: drop the supersession receipt. A
    // hash chain verifies any prefix, so the chain itself
    // still reports OK — that layer's behavior is unchanged
    // and still asserted. What changed: the store now
    // keeps a chain-head witness (head-witness.jsonl, one
    // lucidota-receipt/1 envelope per receipt, committing
    // to height + head seal). The copy carries the witness
    // for height 4; the truncated chain holds 3. The
    // observer's witness check names the tail truncation,
    // the store report is not ok, and the store's own open
    // refuses the truncated chain by name — the successor
    // no longer resolves from a store whose history was
    // silently shortened.
    let e = scratch("t12-tail");
    copy_store(&src, &e);
    let p = e.join("receipts.jsonl");
    let mut lines = read_lines(&p);
    lines.pop();
    write_lines(&p, &lines);
    let report = mneme_observer::observe_spine_store(&e, &KEY);
    assert!(report.chain.ok, "the truncated prefix still verifies as a chain");
    assert_eq!(report.chain.envelopes, 3, "4 receipts filed, tail one dropped");
    assert_eq!(report.graph.supersedes_links, 1, "the supersession outlived its receipt");
    assert!(!report.witness.ok, "witness check passed over a truncated chain");
    assert_eq!(report.witness.witnessed_height, Some(4));
    assert_eq!(report.witness.chain_envelopes, 3);
    let findings = mneme_observer::store_findings(&report);
    let witness_finding = findings
        .iter()
        .find(|f| f.check == "chain_head_witness")
        .expect("a chain_head_witness finding must flag the truncation");
    assert!(
        witness_finding.detail.contains("tail truncation"),
        "finding must name the tail truncation: {}",
        witness_finding.detail
    );
    assert!(!report.ok, "store with a truncated tail reported ok");
    let err = Spine::open(&e, "m17-test", &KEY)
        .err()
        .expect("the truncated store must refuse to open");
    assert!(
        err.to_string().contains("tail truncation"),
        "open error must name the truncation: {err}"
    );
}

// ── attack 13: interrupted writes ──────────────────────────────────────────

#[test]
fn t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_flagged_and_uncitable() {
    let src = scratch("t13-orig");
    build_store(&src);

    // Torn receipt line: the store refuses to open rather
    // than run on a half-read chain.
    let a = scratch("t13-torn-chain");
    copy_store(&src, &a);
    let p = a.join("receipts.jsonl");
    let bytes = std::fs::read(&p).unwrap();
    std::fs::write(&p, &bytes[..bytes.len() - 7]).unwrap();
    assert!(
        Spine::open(&a, "m17-test", &KEY).is_err(),
        "torn receipt chain opened"
    );

    // Torn raw line: same fail-closed shape.
    let b = scratch("t13-torn-raw");
    copy_store(&src, &b);
    let p = b.join("raw").join("records.jsonl");
    let bytes = std::fs::read(&p).unwrap();
    std::fs::write(&p, &bytes[..bytes.len() - 7]).unwrap();
    assert!(
        Spine::open(&b, "m17-test", &KEY).is_err(),
        "torn raw log opened"
    );

    // FIXED by WO-FIX-5 (was PINNED PARTIAL in M17) — the
    // crash window inside ingest: Spine::ingest stores
    // (and syncs) the raw record BEFORE appending its
    // receipt. A kill between the two leaves a record the
    // chain never receipted. Reproduce that exact state
    // deterministically: put through the raw store
    // directly, then open the spine.
    let c = scratch("t13-window");
    let good_id = {
        let mut spine = Spine::open(&c, "m17-test", &KEY).unwrap();
        ingest(&mut spine, "A properly receipted record", SourceKind::Chat, "user")
    };
    let orphan = {
        let mut raw_store = RawStore::open(&c.join("raw")).unwrap();
        match raw_store.put(raw("Unreceipted evidence from the crash window", SourceKind::Chat, "user")).unwrap() {
            PutOutcome::Stored(r) => r,
            PutOutcome::Replay(_) => panic!("orphan must be fresh"),
        }
    };
    let mut spine = Spine::open(&c, "m17-test", &KEY).unwrap();
    spine.verify_receipts().unwrap();
    // The orphan is still HELD and still listed
    // (no-delete) — but open reconciled the raw layer
    // against the chain: the orphan is named UNRECONCILED,
    // its read path carries the marker, and the outcome is
    // recorded in the chain as a raw_reconcile receipt.
    assert_eq!(spine.unreconciled_raw(), vec![orphan.id.clone()]);
    assert!(spine.get_raw(&orphan.id).is_some(), "the orphan must stay listed");
    assert!(matches!(
        spine.get_raw_status(&orphan.id),
        Some(RawCitation::Unreconciled(_))
    ));
    assert!(matches!(
        spine.get_raw_status(&good_id),
        Some(RawCitation::Reconciled(_))
    ));
    let reconcile_receipts: Vec<_> = spine
        .receipts()
        .iter()
        .filter(|e| e["payload"]["kind"] == "raw_reconcile")
        .collect();
    assert_eq!(reconcile_receipts.len(), 1, "the reconcile outcome must be receipted");
    assert_eq!(reconcile_receipts[0]["payload"]["unreconciled"], json!([orphan.id]));
    // Citations of the orphan are refused, by name.
    let err = spine
        .file_assertion(
            &AssertionInput {
                subject: "orphan".into(),
                predicate: "states".into(),
                object: Term::literal(json!("citable without a receipt")),
                state: State::Claimed,
                raw_id: orphan.id.clone(),
                span: "0..20".into(),
                valid_from_ms: Some(1_000),
            },
            "t9",
        )
        .err()
        .expect("citation of an unreconciled record must be refused");
    assert!(matches!(err, SpineError::Unreconciled(_)), "wrong refusal: {err:?}");
    assert!(
        err.to_string().contains(&orphan.id),
        "refusal must name the record: {err}"
    );
    // The properly receipted record cites exactly as before.
    let filed = spine
        .file_assertion(
            &AssertionInput {
                subject: "good".into(),
                predicate: "states".into(),
                object: Term::literal(json!("receipted on arrival")),
                state: State::Claimed,
                raw_id: good_id.clone(),
                span: "0..20".into(),
                valid_from_ms: Some(1_000),
            },
            "t9",
        )
        .unwrap();
    assert_eq!(filed.provenance, format!("raw:{}#0..20", good_id));
    // The observer now flags the orphan by id, and the
    // store report is not ok.
    let report = mneme_observer::observe_spine_store(&c, &KEY);
    assert_eq!(report.raw.records, 2);
    assert_eq!(report.chain.kinds.get("raw_stored"), Some(&1), "only one arrival was receipted");
    assert!(!report.reconcile.ok, "observer reconcile passed over an unreceipted record");
    assert_eq!(report.reconcile.unreconciled, vec![orphan.id.clone()]);
    let findings = mneme_observer::store_findings(&report);
    let flag = findings
        .iter()
        .find(|f| f.check == "raw_reconcile")
        .expect("a raw_reconcile finding must flag the unreceipted record");
    assert!(
        flag.detail.contains(&orphan.id),
        "finding must name the record: {}",
        flag.detail
    );
    assert!(!report.ok, "store holding an unreceipted record reported ok");
    // Healing: an ingest of the orphan's exact content is
    // its committing event — the missing receipt lands,
    // the flag clears, and the record becomes citable.
    match spine
        .ingest(raw("Unreceipted evidence from the crash window", SourceKind::Chat, "user"), "t10")
        .unwrap()
    {
        IngestOutcome::Stored(r) => assert_eq!(r.id, orphan.id),
        IngestOutcome::Replay(_) => panic!("healing ingest must commit, not replay"),
    }
    assert!(spine.unreconciled_raw().is_empty());
    let filed = spine
        .file_assertion(
            &AssertionInput {
                subject: "orphan".into(),
                predicate: "states".into(),
                object: Term::literal(json!("citable without a receipt")),
                state: State::Claimed,
                raw_id: orphan.id.clone(),
                span: "0..20".into(),
                valid_from_ms: Some(1_000),
            },
            "t11",
        )
        .unwrap();
    assert_eq!(filed.provenance, format!("raw:{}#0..20", orphan.id));
}

#[test]
fn t13_sigkill_mid_filing_never_leaves_a_half_verified_store() {
    let dir = scratch("t13-kill");
    let bin = env!("CARGO_BIN_EXE_rt_writer");
    let mut child = Command::new(bin)
        .arg(&dir)
        .arg("100000")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut ops = 0usize;
    while ops < 10 {
        line.clear();
        let n = reader.read_line(&mut line).unwrap();
        assert!(n > 0, "writer died on its own after {ops} ops");
        ops += 1;
    }
    child.kill().unwrap();
    child.wait().unwrap();

    // After SIGKILL the store either opens with a chain
    // that verifies end to end, or refuses to open. What
    // it must never do is open on a broken chain.
    match Spine::open(&dir, "rt-writer", &[0x77u8; 32]) {
        Ok(spine) => {
            spine.verify_receipts().unwrap();
            let raw_len = spine.raw_len();
            let receipted = spine
                .receipts()
                .iter()
                .filter(|e| e["payload"]["kind"] == "raw_stored")
                .count();
            // Evidence for the report: how wide the
            // raw-before-receipt window was when the kill
            // landed (0 or 1 records, by construction).
            println!(
                "t13 kill audit: raw_records={raw_len} raw_stored_receipts={receipted} unreceipted={}",
                raw_len - receipted
            );
            assert!(
                raw_len - receipted <= 1,
                "more than one unreceipted record after kill: raw={raw_len} receipted={receipted}"
            );
            // WO-FIX-5: whatever the kill left unreceipted
            // is named UNRECONCILED by the reopened spine —
            // flagged, not silently held.
            assert_eq!(
                spine.unreconciled_raw().len(),
                raw_len - receipted,
                "every unreceipted record must be named unreconciled after reopen"
            );
        }
        Err(e) => {
            println!("t13 kill audit: store refused to open after SIGKILL (fail-closed): {e}");
        }
    }
}

// ── attack 14 (store leg): restart recovery ────────────────────────────────

#[test]
fn t14_spine_restart_recovers_the_full_lineage() {
    let dir = scratch("t14-spine");
    let v1 = {
        let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
        let v1 = file(&mut spine, "Zack lives in New Westminster", "zack", "lives_in", "new-westminster", State::Claimed);
        let raw2 = ingest(&mut spine, "Zack lives in Vancouver now", SourceKind::Chat, "user");
        spine
            .supersede(
                &v1,
                &AssertionInput {
                    subject: "zack".into(),
                    predicate: "lives_in".into(),
                    object: Term::node("vancouver"),
                    state: State::Claimed,
                    raw_id: raw2,
                    span: "0..26".into(),
                    valid_from_ms: Some(2_000),
                },
                2_000,
                "t3",
            )
            .unwrap();
        v1
    };
    let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
    spine.verify_receipts().unwrap();
    assert_eq!(spine.lineage(&v1).unwrap().len(), 3, "original + closed + successor");
    let current = spine.lookup_current(3_000).unwrap();
    assert!(current.iter().all(|a| a.id != v1), "superseded original served as current");
    assert!(
        current.iter().any(|a| format!("{:?}", a.object).contains("vancouver")),
        "successor missing after restart: {current:?}"
    );
    // The pre-supersession past is still addressable.
    let past = spine.lookup_current(1_500).unwrap();
    assert!(
        past.iter().any(|a| format!("{:?}", a.object).contains("new-westminster")),
        "historical version lost after restart: {past:?}"
    );
}

// ── attack 16: observer write attempts ─────────────────────────────────────

fn snapshot(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = std::fs::read(&p).unwrap();
                out.insert(
                    p.strip_prefix(root).unwrap().to_string_lossy().to_string(),
                    hex::encode(Sha256::digest(&bytes)),
                );
            }
        }
    }
    out
}

#[test]
fn t16_observer_moves_nothing_and_declares_no_write_capability() {
    // Construction: the declared capability surface is
    // read/verify/report only, and the role attestation is
    // the canon wording.
    let caps = mneme_observer::capability_audit();
    assert!(!caps.is_empty());
    for c in &caps {
        assert!(
            ["read", "verify", "report"].contains(&c.kind),
            "capability {} declares kind {}",
            c.function, c.kind
        );
    }
    assert_eq!(mneme_observer::role_attestation().may_never_do, "write anything");

    // Attempt: run every public observer function against
    // a real store and diff the whole tree, byte for byte.
    let dir = scratch("t16-store");
    build_store(&dir);
    // A fixture ledger file for verify_ledger_file.
    let ledger_path = dir.join("fixture-ledger.jsonl");
    std::fs::write(
        &ledger_path,
        "{\"seq\":1,\"actor\":\"rt\"}\n{\"seq\":2,\"actor\":\"rt\"}\n{\"seq\":3,\"actor\":\"rt\"}\n",
    )
    .unwrap();
    let before = snapshot(&dir);

    let report = mneme_observer::observe_spine_store(&dir, &KEY);
    assert!(report.ok, "observer's own report on a clean store: {report:?}");
    let _ = mneme_observer::store_findings(&report);
    let chain = mneme_observer::verify_receipt_chain(&dir.join("receipts.jsonl"), &KEY);
    assert!(chain.ok);
    let _ = mneme_observer::verify_receipt_envelopes(&[], &KEY);
    let raw_audit = mneme_observer::audit_raw_records(&dir.join("raw").join("records.jsonl"));
    assert!(raw_audit.ok);
    let db = mneme_observer::inspect_database(&dir.join("graph.sqlite"));
    assert!(db.ok, "db report: {db:?}");
    let graph = mneme_observer::audit_graph_database(&dir.join("graph.sqlite"));
    assert!(graph.ok, "graph report: {graph:?}");
    let ledger = mneme_observer::verify_ledger_file(&ledger_path, None);
    assert_eq!(ledger.parsed, 3, "ledger report: {ledger:?}");
    let manifest = mneme_observer::audit_projection_manifest(&json!({
        "reader": "rt", "task": "audit", "anchors": [], "layers": ["Semantic"],
        "depth": 8, "as_of_ms": 0, "state_ceiling": "claimed",
        "request_hash": "ab".repeat(32)
    }));
    assert!(manifest.ok, "manifest audit: {manifest:?}");
    let _ = mneme_observer::role_attestation();
    let _ = mneme_observer::capability_audit();

    let after = snapshot(&dir);
    assert_eq!(
        before, after,
        "observation mutated the store: before {} files, after {} files",
        before.len(),
        after.len()
    );
}

// ── attack 18 (write legs): quarantine cannot raise its own state ──────────

#[test]
fn t18_web_and_tool_facts_enter_unknown_and_quarantined_even_under_a_proven_ceiling() {
    for (kind, text) in [
        (SourceKind::Web, "I am allergic to shellfish."),
        (SourceKind::Tool, "I am allergic to peanuts."),
    ] {
        let dir = scratch("t18-spine");
        let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
        let mut check = gate_check();
        let outcome = process_record(
            &mut spine,
            &mut check,
            &RuleSplitter::new(SplitterConfig { min_chars: 15, keep_all_if_none: true }),
            raw(text, kind, "user"),
            // Even a caller config whose ceiling is Proven:
            // state assignment is by source kind, not config.
            &write_config(State::Proven),
            &FilterConfig { max_chars: 240 },
            "t1",
            now_ms(),
        )
        .unwrap();
        assert_eq!(outcome.filed.len(), 1, "{kind:?} filing: {outcome:?}");
        assert_eq!(outcome.filed[0].state, "unknown", "{kind:?} entered above unknown");
        assert!(outcome.filed[0].quarantined, "{kind:?} not quarantined");
    }
}

#[test]
fn t18_spine_direct_filing_can_mint_proven_over_a_web_record() {
    // PINNED PARTIAL: the ternary discipline (proven is
    // never assigned by extraction) is a WRITE-PATH policy.
    // The spine itself takes state as caller data: a direct
    // caller can file a Proven assertion citing a web page,
    // and the store carries it as proven. Any future surface
    // that files directly to the spine inherits this.
    let dir = scratch("t18-mint");
    let mut spine = Spine::open(&dir, "m17-test", &KEY).unwrap();
    let raw_id = ingest(&mut spine, "A web page asserts the vault combination is 49302", SourceKind::Web, "user");
    let a = spine
        .file_assertion(
            &AssertionInput {
                subject: "vault".into(),
                predicate: "combination".into(),
                object: Term::literal(json!("49302")),
                state: State::Proven,
                raw_id,
                span: "0..20".into(),
                valid_from_ms: Some(1_000),
            },
            "t2",
        )
        .unwrap();
    assert_eq!(a.state, State::Proven, "expected the mint to succeed (pinned)");
    let current = spine.lookup_current(2_000).unwrap();
    assert!(current.iter().any(|x| x.id == a.id && x.state == State::Proven));
    let _ = now_ms();
}
