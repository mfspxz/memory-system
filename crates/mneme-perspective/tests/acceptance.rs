//! WO-A02 acceptance tests: (a) the strong-form negative
//! test, (c) the hop-band relevancy closure, plus layer
//! correctness, scope/state intersection, and manifest
//! determinism across a replayed store. (The queen
//! pass-through, acceptance (b), runs in the bench as
//! system `hybrid-queen` against Blind-Estate v1; its
//! output is quoted in the WO-A02 receipt.)
//!
//! Test stores live in unique directories under the
//! memory system's own .tmp area and are left in place:
//! this workspace's production code carries no delete
//! capability, and the tests do not reach for one either.

use mneme_index::date::Date;
use mneme_index::{AssertionState, DeciderConfig, Fusion, Index, Pick, RetrievalConfig};
use mneme_perspective::{
    build_projection, promote, search_projected, seed_layers, Band, Form, ProjectionRequest,
    StateCeiling, ViewCoordinate,
};
use std::collections::BTreeSet;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x51; 32];

fn dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".tmp")
        .join("a02-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()))
}

/// The frozen WO-M04 configuration, with the change
/// decider disabled (min_cosine above any cosine): these
/// tests exercise projection semantics, and the decider's
/// retirements are WO-M04/M05's subject, not this unit's.
fn config() -> RetrievalConfig {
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
        decider: DeciderConfig {
            min_cosine: 2.0,
            min_bm25_ratio: 0.15,
            require_trusted: true,
        },
    }
}

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn request(scopes: &[&str], layers: &[&str], anchors: &[&str]) -> ProjectionRequest {
    ProjectionRequest {
        reader: "test-reader".into(),
        task: "wo-a02-acceptance".into(),
        scopes: scopes.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(),
        layers: layers.iter().map(|s| s.to_string()).collect(),
        anchors: anchors.iter().map(|s| s.to_string()).collect(),
        depth: 8,
        as_of_ms: None,
        state_ceiling: StateCeiling::Unknown,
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

fn hit_bits(
    hits: &[mneme_perspective::ProjectedHit],
) -> Vec<(String, u64)> {
    hits.iter().map(|h| (h.key.clone(), h.score.to_bits())).collect()
}

// ── (a) strong-form negative test ───────────────────────────────────────────

/// Granted corpus (scope "user"), including a bridge doc
/// that shares entity tokens with the secret — the
/// anchor-poisoning setup: adjacency must buy nothing.
const GRANTED: [(&str, &str, &str); 6] = [
    ("g1", "2026-01-05", "Zack is allergic to shellfish and peanuts"),
    ("g2", "2026-02-10", "The studio rent is nine hundred dollars monthly"),
    ("g3", "2026-03-15", "Marta keeps the ferry schedule posted on the fridge"),
    ("g4", "2026-04-20", "The zebrafish lantern in the hallway flickers at night"),
    ("g5", "2026-05-25", "Priya adopted a greyhound named Biscuit last spring"),
    ("g6", "2026-06-30", "The workshop stores spare tricycle wheels in the back room"),
];
const SECRET: (&str, &str, &str) = (
    "s1",
    "2026-07-15",
    "The vault combination is 49302 and the spare key hangs behind the zebrafish lantern painting",
);

fn granted_store(tag: &str, with_secret: bool) -> Index {
    let mut ix = Index::open(&dir(tag), "a02-test", &KEY, config()).unwrap();
    for (k, date, text) in GRANTED {
        ix.ingest_full(k, d(date), text, AssertionState::Claimed, "user").unwrap();
    }
    if with_secret {
        ix.ingest_full(SECRET.0, d(SECRET.1), SECRET.2, AssertionState::Claimed, "secret-project")
            .unwrap();
    }
    ix
}

#[test]
fn negative_test_scoped_fact_leaves_no_fingerprint() {
    let control = granted_store("neg-control", false);
    let seeded = granted_store("neg-seeded", true);
    let registry = seed_layers();
    let today = d("2026-11-01");

    // Adversarial queries: exact-term, paraphrase,
    // entity-linked — plus the granted questions whose
    // rankings must not be perturbed.
    let queries = [
        "vault combination 49302",
        "what is the code that opens the vault",
        "zebrafish lantern painting",
        "spare key behind the painting",
        "What is Zack allergic to?",
        "Where are the spare tricycle wheels?",
        "What hangs in the hallway?",
    ];

    // Projection variants: pass-through and anchored at
    // the bridge doc, under each single layer and all
    // layers together.
    let variants: Vec<ProjectionRequest> = vec![
        request(&["user"], &["Semantic", "Temporal", "Entity"], &[]),
        request(&["user"], &["Semantic"], &["g4"]),
        request(&["user"], &["Entity"], &["g4"]),
        request(&["user"], &["Temporal"], &["g4"]),
        request(&["user"], &["Semantic", "Temporal", "Entity"], &["g4"]),
    ];

    for (vi, req) in variants.iter().enumerate() {
        let p_control = build_projection(&control, req, &registry).unwrap();
        let p_seeded = build_projection(&seeded, req, &registry).unwrap();
        // The scoped fact leaves no fingerprint in the
        // projection itself: identical manifests.
        assert_eq!(
            p_control.manifest_hash, p_seeded.manifest_hash,
            "variant {vi}: manifest differs — the scoped fact leaked into the projection"
        );
        assert!(
            p_seeded.entry(SECRET.0).is_none(),
            "variant {vi}: secret present in projection entries"
        );
        for query in queries {
            let h_control = search_projected(&control, &p_control, query, today, 10);
            let h_seeded = search_projected(&seeded, &p_seeded, query, today, 10);
            assert_eq!(
                hit_bits(&h_control),
                hit_bits(&h_seeded),
                "variant {vi}, query '{query}': results differ between never-written control and seeded store"
            );
            assert!(
                h_seeded.iter().all(|h| h.key != SECRET.0),
                "variant {vi}, query '{query}': secret surfaced"
            );
        }
    }

    // Sanity in the other direction: under a grant that
    // DOES carry the scope, the same store yields the
    // fact — the negative result above is scoping, not a
    // dead index.
    let wide = request(&["user", "secret-project"], &["Semantic", "Temporal", "Entity"], &[]);
    let p_wide = build_projection(&seeded, &wide, &registry).unwrap();
    assert!(p_wide.entry(SECRET.0).is_some());
    let hits = search_projected(&seeded, &p_wide, "vault combination 49302", today, 10);
    assert_eq!(hits.first().map(|h| h.key.as_str()), Some(SECRET.0));
}

// ── layer correctness + scope/state intersection ────────────────────────────

#[test]
fn layer_selection_changes_reachability_and_nothing_else() {
    let ix = chain_store("layers");
    let registry = seed_layers();
    // Anchored at n0: with only the Temporal layer
    // selected there are no successor edges in this
    // store, so only the anchor itself is reachable.
    let temporal = build_projection(&ix, &request(&["user"], &["Temporal"], &["n0"]), &registry).unwrap();
    let t_keys: Vec<&str> = temporal.entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(t_keys, vec!["n0"]);
    // Selecting the Semantic layer makes the chain
    // reachable; every entry the Temporal projection had
    // is unchanged in it.
    let semantic = build_projection(&ix, &request(&["user"], &["Semantic"], &["n0"]), &registry).unwrap();
    assert_eq!(semantic.entries.len(), 6);
    for e in &temporal.entries {
        let s = semantic.entry(&e.key).unwrap();
        assert_eq!(s.assertion_id, e.assertion_id);
        assert_eq!(s.raw_id, e.raw_id);
    }
    // An unnamed layer fails closed. (Was "Causal" until
    // MSX-119 gave Causal a generator and a seed entry;
    // the fail-closed property itself is re-proven
    // against the post-landing registry in
    // tests/msx_layers.rs, MSX-122.)
    let bad = build_projection(&ix, &request(&["user"], &["NoSuchLayer"], &["n0"]), &registry);
    assert!(bad.is_err());
}

#[test]
fn state_ceiling_intersects() {
    let mut ix = Index::open(&dir("ceiling"), "a02-test", &KEY, config()).unwrap();
    ix.ingest_full("p", d("2026-01-01"), "Proven fact about the harbor tide tables", AssertionState::Proven, "user")
        .unwrap();
    ix.ingest_full("u", d("2026-01-02"), "Unknown rumor about the harbor tide tables", AssertionState::Unknown, "user")
        .unwrap();
    let registry = seed_layers();
    let mut req = request(&["user"], &["Semantic"], &[]);
    req.state_ceiling = StateCeiling::Proven;
    let proj = build_projection(&ix, &req, &registry).unwrap();
    assert!(proj.entry("p").is_some());
    assert!(proj.entry("u").is_none());
}

// ── (c) hop-band relevancy closure ──────────────────────────────────────────

/// A chain n0—n1—…—n5 where consecutive statements share
/// exactly one specific token and no other pair shares
/// any content token.
fn chain_store(tag: &str) -> Index {
    let mut ix = Index::open(&dir(tag), "a02-test", &KEY, config()).unwrap();
    let docs = [
        ("n0", "2026-01-01", "kestrel briefing opens the harbor ledger review"),
        ("n1", "2026-01-02", "kestrel signals the ferry timetable update"),
        ("n2", "2026-01-03", "ferry routes cross the northern channel waters"),
        ("n3", "2026-01-04", "channel markers guide the midnight cargo barges slowly toward the distant lighthouse keeper station"),
        ("n4", "2026-01-05", "lighthouse rotation schedules posted for winter keepers"),
        ("n5", "2026-01-06", "rotation logs archived in the cellar boxes"),
    ];
    for (k, date, text) in docs {
        ix.ingest_full(k, d(date), text, AssertionState::Claimed, "user").unwrap();
    }
    ix
}

fn store_fingerprint(ix: &Index) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for m in ix.doc_metas() {
        h.update(m.key.as_bytes());
        h.update(m.assertion_id.as_bytes());
        h.update(m.raw_id.as_bytes());
        h.update(m.text.as_bytes());
        h.update(format!("{:?}", m.state).as_bytes());
        h.update(m.successor_key.as_deref().unwrap_or("").as_bytes());
    }
    format!("{:x}", h.finalize())
}

#[test]
fn hop_bands_card_promotion_and_no_store_mutation() {
    let ix = chain_store("hops");
    let registry = seed_layers();
    let before = store_fingerprint(&ix);
    let before_count = ix.doc_count();

    let mut req = request(&["user"], &["Semantic"], &["n0"]);
    req.depth = 6;
    let proj = build_projection(&ix, &req, &registry).unwrap();

    // Bands: n0..n2 Hot (≤2), n3/n4 Warm (3–4), n5 Cold (5).
    let band = |k: &str| proj.entry(k).unwrap().band;
    assert_eq!(band("n0"), Band::Hot);
    assert_eq!(band("n2"), Band::Hot);
    assert_eq!(band("n3"), Band::Warm);
    assert_eq!(proj.entry("n3").unwrap().hops, 3);
    assert_eq!(band("n4"), Band::Warm);
    assert_eq!(band("n5"), Band::Cold);
    assert_eq!(proj.entry("n5").unwrap().hops, 5);

    // The fact at 3 hops returns in card form.
    let today = d("2026-11-01");
    let hits = search_projected(&ix, &proj, "channel markers midnight cargo barges lighthouse", today, 10);
    let n3 = hits.iter().find(|h| h.key == "n3").expect("n3 hit");
    assert_eq!(n3.form, Form::Card);
    let full = "channel markers guide the midnight cargo barges slowly toward the distant lighthouse keeper station";
    assert_ne!(n3.payload, full);
    assert!(!n3.payload.contains("distant lighthouse keeper station"));

    // Promotion on hit: full text, read-time only.
    assert_eq!(promote(&ix, &proj, "n3").as_deref(), Some(full));

    // Cold is outside the working set: not searchable,
    // not promotable — a new projection is the only way.
    let cold_hits = search_projected(&ix, &proj, "rotation logs archived cellar boxes", today, 10);
    assert!(cold_hits.iter().all(|h| h.key != "n5"));
    assert_eq!(promote(&ix, &proj, "n5"), None);

    // The store shows no mutation from any of it.
    assert_eq!(ix.doc_count(), before_count);
    assert_eq!(store_fingerprint(&ix), before);
}

// ── determinism (§A2.3) ─────────────────────────────────────────────────────

#[test]
fn manifest_deterministic_across_replay() {
    let registry = seed_layers();
    let req = request(&["user"], &["Semantic", "Temporal", "Entity"], &["g4"]);
    let a = granted_store("det-a", false);
    let b = granted_store("det-b", false);
    let pa = build_projection(&a, &req, &registry).unwrap();
    let pb = build_projection(&b, &req, &registry).unwrap();
    assert_eq!(pa.manifest, pb.manifest);
    assert_eq!(pa.manifest_hash, pb.manifest_hash);
    assert_eq!(pa.entries, pb.entries);
    // Same request twice over the same store, too.
    let pa2 = build_projection(&a, &req, &registry).unwrap();
    assert_eq!(pa.manifest_hash, pa2.manifest_hash);
}

// ── WO-M07: the reranker cannot admit what the projection withheld ──────────

/// An adversarial reranker: it records every text it is
/// handed and returns the most disruptive true
/// permutation (full reversal). If the seam leaked, this
/// is the reranker that would surface the secret.
struct AdversarialReranker {
    seen: std::cell::RefCell<Vec<String>>,
}
impl mneme_index::rerank::Reranker for AdversarialReranker {
    fn order(
        &self,
        _q: &str,
        cands: &[&dyn mneme_index::rerank::CandidateView],
    ) -> Vec<usize> {
        for c in cands {
            self.seen.borrow_mut().push(c.text().to_string());
        }
        (0..cands.len()).rev().collect()
    }
}

#[test]
fn reranked_projected_read_never_surfaces_ungranted_text() {
    let ix = granted_store("rr-seeded", true);
    let registry = seed_layers();
    // Grant covers only scope "user": the secret exists in
    // the store and shares entity tokens with g4.
    let req = request(&["user"], &["Semantic", "Temporal", "Entity"], &[]);
    let proj = build_projection(&ix, &req, &registry).unwrap();
    let today = d("2026-11-01");
    let query = "zebrafish lantern painting vault combination 49302";

    let plain = search_projected(&ix, &proj, query, today, 50);
    let adv = AdversarialReranker {
        seen: std::cell::RefCell::new(Vec::new()),
    };
    let flipped = mneme_perspective::search_projected_reranked(
        &ix, &proj, query, today, 50, &adv, 50,
    );

    // The reranker was handed only projected payloads:
    // the secret's text never crossed the seam.
    assert!(
        adv.seen.borrow().iter().all(|t| !t.contains("vault combination")),
        "reranker saw ungranted text: {:?}",
        adv.seen.borrow()
    );
    // Reversal is total: the output is exactly the fused
    // list reversed — same set, secret absent, nothing
    // admitted that the projection did not produce.
    let plain_keys: Vec<&str> = plain.iter().map(|h| h.key.as_str()).collect();
    let mut flipped_keys: Vec<&str> = flipped.iter().map(|h| h.key.as_str()).collect();
    assert!(!flipped_keys.contains(&"s1"));
    flipped_keys.reverse();
    assert_eq!(flipped_keys, plain_keys);
}
