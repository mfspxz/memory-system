//! MSX-119..MSX-124 — the §A2.2 Causal / Ownership / Task
//! layer generators and the projection properties that
//! must survive them landing:
//! - MSX-119 Causal: the layer registers; a fixture
//!   projection over Causal returns only causal-edge-
//!   reachable assertions.
//! - MSX-120 Ownership: the layer registers; a fixture
//!   projection over Ownership returns only provenance-
//!   edge-reachable assertions (shared RawRecord).
//! - MSX-121 Task: the layer registers; a fixture
//!   projection over Task returns only task-edge-
//!   reachable assertions.
//! - MSX-122: an unregistered layer still fails closed
//!   with a typed refusal, after the new generators land.
//! - MSX-123: identical inputs produce a byte-identical
//!   projection across two runs (and across a save /
//!   restore cycle), hashes equal (Amendment A2.3).
//! - MSX-124: Hot/Warm/Cold bands are caller-supplied
//!   knobs — default edges at 2/4 hops; a caller-supplied
//!   band changes the closure and nothing else.
//!
//! Fixture stores follow the WO-A02 acceptance pattern:
//! unique directories under the workspace .tmp area, left
//! in place (no delete capability is reached for).

use mneme_index::date::Date;
use mneme_index::{AssertionState, DeciderConfig, Fusion, Index, Pick, RetrievalConfig};
use mneme_perspective::{
    build_projection, seed_layers, Band, LayerDef, LayerKind, PerspectiveError,
    ProjectionRequest, StateCeiling, ViewCoordinate,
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
        .join("msx-layers-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()))
}

/// The frozen WO-M04 configuration with the change
/// decider disabled, exactly as the WO-A02 acceptance
/// fixtures use it: projection semantics only.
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
        task: "msx-layers".into(),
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

fn store(tag: &str, docs: &[(&str, &str, &str)]) -> Index {
    let mut ix = Index::open(&dir(tag), "msx-layers-test", &KEY, config()).unwrap();
    for (k, date, text) in docs {
        ix.ingest_full(k, d(date), text, AssertionState::Claimed, "user").unwrap();
    }
    ix
}

/// Entry keys as a sorted set: projection entries are
/// ordered by assertion id (content-derived), so reach-
/// ability claims compare sets, not sequences.
fn keys(p: &mneme_perspective::Projection) -> Vec<&str> {
    let mut ks: Vec<&str> = p.entries.iter().map(|e| e.key.as_str()).collect();
    ks.sort();
    ks
}

/// The seed registry with one entry's declared edges
/// extended — the registry is caller data, so a fixture
/// supplies its predicate set exactly the way a taxonomy
/// owner / task would.
fn registry_with_edges(layer: &str, edges: &[(&str, &str)]) -> Vec<LayerDef> {
    seed_layers()
        .into_iter()
        .map(|mut l| {
            if l.name == layer {
                l.edges = edges.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            }
            l
        })
        .collect()
}

// ── MSX-119 · Causal ────────────────────────────────────────────────────────

#[test]
fn msx119_causal_layer_registers_and_reaches_only_causal_edges() {
    // Registration: the seed registry carries a Causal
    // entry, and building over it does not error.
    let seed = seed_layers();
    let causal = seed.iter().find(|l| l.name == "Causal").expect("Causal registers in the seed registry");
    assert_eq!(causal.kind, LayerKind::CausalEdges);

    // c1 shares the specific token "harbor" and "drill"
    // with c0; c2 shares "harbor" with c1. Only the
    // declared causal pair (c0 -> c1) may join over the
    // Causal layer — token overlap is not a causal edge.
    let ix = store("causal", &[
        ("c0", "2026-01-01", "the pump failure flooded the harbor drill hall"),
        ("c1", "2026-01-02", "the harbor drill moved to the north pier"),
        ("c2", "2026-01-03", "the harbor ferry timetable changed again"),
    ]);
    let registry = registry_with_edges("Causal", &[("c0", "c1")]);
    let proj = build_projection(&ix, &request(&["user"], &["Causal"], &["c0"]), &registry)
        .expect("Causal projection builds");
    assert_eq!(keys(&proj), vec!["c0", "c1"], "only causal-edge-reachable assertions: {:?}", keys(&proj));
    assert_eq!(proj.manifest.counts_by_layer["Causal"], 2);
    assert_eq!(proj.entry("c1").unwrap().hops, 1);
    assert_eq!(proj.entry("c1").unwrap().layers, vec!["Causal".to_string()]);

    // With the seed's empty causal predicate set, the
    // anchor stands alone — registration is not reach.
    let bare = build_projection(&ix, &request(&["user"], &["Causal"], &["c0"]), &seed)
        .expect("seed Causal projection builds");
    assert_eq!(keys(&bare), vec!["c0"]);
}

// ── MSX-120 · Ownership ─────────────────────────────────────────────────────

#[test]
fn msx120_ownership_layer_registers_and_reaches_only_provenance_edges() {
    let seed = seed_layers();
    let own = seed.iter().find(|l| l.name == "Ownership").expect("Ownership registers in the seed registry");
    assert_eq!(own.kind, LayerKind::SameRawRecord);

    // o0 and o1 cite the SAME RawRecord: o1 is filed by
    // ingest_citing as a second assertion over a span of
    // o0's record — mneme-write's extraction shape (one
    // record, several assertions). o2 is a different
    // record. Premise checked, not assumed:
    let mut ix = Index::open(&dir("ownership"), "msx-layers-test", &KEY, config()).unwrap();
    ix.ingest_full(
        "o0",
        d("2026-01-01"),
        "The fleet ledger balances at month end and the workshop ordered brake cables for the winter fleet",
        AssertionState::Claimed,
        "user",
    )
    .unwrap();
    ix.ingest_citing(
        "o1",
        d("2026-01-01"),
        "The fleet ledger balances at month end",
        AssertionState::Claimed,
        "user",
        "o0",
    )
    .unwrap();
    ix.ingest_full(
        "o2",
        d("2026-01-03"),
        "the workshop ordered new brake cables",
        AssertionState::Claimed,
        "user",
    )
    .unwrap();
    let metas = ix.doc_metas();
    let raw_of = |k: &str| metas.iter().find(|m| m.key == k).unwrap().raw_id.clone();
    assert_eq!(raw_of("o0"), raw_of("o1"), "fixture premise: o0/o1 share a RawRecord");
    assert_ne!(raw_of("o0"), raw_of("o2"), "fixture premise: o2 is a different record");

    let proj = build_projection(&ix, &request(&["user"], &["Ownership"], &["o0"]), &seed)
        .expect("Ownership projection builds");
    assert_eq!(keys(&proj), vec!["o0", "o1"], "only provenance-edge-reachable assertions: {:?}", keys(&proj));
    assert_eq!(proj.entry("o1").unwrap().hops, 1);
    assert_eq!(proj.entry("o1").unwrap().layers, vec!["Ownership".to_string()]);
    assert_eq!(proj.manifest.counts_by_layer["Ownership"], 2);
}

// ── MSX-121 · Task ──────────────────────────────────────────────────────────

#[test]
fn msx121_task_layer_registers_and_reaches_only_task_edges() {
    let seed = seed_layers();
    let task = seed.iter().find(|l| l.name == "Task").expect("Task registers in the seed registry");
    assert_eq!(task.kind, LayerKind::TaskEdges);

    // The task declares its own predicate subset: t0—t1.
    // t2 shares the token "ledger" with both and is in
    // scope, but the task never declared it.
    let ix = store("task", &[
        ("t0", "2026-01-01", "the audit opens the spring ledger review"),
        ("t1", "2026-01-02", "the ledger review closes with signatures"),
        ("t2", "2026-01-03", "the ledger archive moves to cold storage"),
    ]);
    let registry = registry_with_edges("Task", &[("t0", "t1")]);
    let proj = build_projection(&ix, &request(&["user"], &["Task"], &["t0"]), &registry)
        .expect("Task projection builds");
    assert_eq!(keys(&proj), vec!["t0", "t1"], "only task-edge-reachable assertions: {:?}", keys(&proj));
    assert_eq!(proj.entry("t1").unwrap().hops, 1);
    assert_eq!(proj.entry("t1").unwrap().layers, vec!["Task".to_string()]);
    assert_eq!(proj.manifest.counts_by_layer["Task"], 2);
}

// ── MSX-122 · unregistered layer still fails closed ─────────────────────────

#[test]
fn msx122_unregistered_layer_fails_closed_with_typed_refusal() {
    let ix = store("unregistered", &[
        ("u0", "2026-01-01", "the harbor ledger opens for review"),
    ]);
    // The full post-landing seed registry: all six §A2.2
    // layers now register. Names outside it — including
    // plausible graph-layer names from other doctrines —
    // still refuse, typed.
    let registry = seed_layers();
    for name in ["NoSuchLayer", "CallGraph", "DataFlow"] {
        let err = build_projection(&ix, &request(&["user"], &[name], &["u0"]), &registry)
            .expect_err("unregistered layer must refuse");
        match err {
            PerspectiveError::UnknownLayer(n) => assert_eq!(n, name),
        }
    }
    // And a request mixing a registered layer with an
    // unregistered one refuses whole — the registered
    // layer does not silently carry the request.
    let err = build_projection(
        &ix,
        &request(&["user"], &["Semantic", "CallGraph"], &["u0"]),
        &registry,
    )
    .expect_err("mixed registered+unregistered must refuse whole");
    match err {
        PerspectiveError::UnknownLayer(n) => assert_eq!(n, "CallGraph"),
    }
}

// ── MSX-123 · determinism ───────────────────────────────────────────────────

#[test]
fn msx123_identical_inputs_byte_identical_projection_across_runs() {
    let docs: &[(&str, &str, &str)] = &[
        ("n0", "2026-01-01", "kestrel briefing opens the harbor ledger review"),
        ("n1", "2026-01-02", "kestrel signals the ferry timetable update"),
        ("n2", "2026-01-03", "ferry routes cross the northern channel waters"),
        ("n3", "2026-01-04", "channel markers guide the midnight cargo barges"),
    ];
    let registry = registry_with_edges("Causal", &[("n0", "n2")]);
    let req = request(&["user"], &["Semantic", "Causal", "Ownership"], &["n0"]);

    // Run 1 and run 2 over the same store state.
    let ix = store("determinism", docs);
    let p1 = build_projection(&ix, &req, &registry).unwrap();
    let p2 = build_projection(&ix, &req, &registry).unwrap();
    assert_eq!(p1.manifest_hash, p2.manifest_hash, "projection hashes equal across runs");
    assert_eq!(p1.manifest_bytes(), p2.manifest_bytes(), "manifest bytes identical across runs");
    assert_eq!(p1.entries, p2.entries, "entries identical across runs");
    assert_eq!(p1.manifest, p2.manifest);

    // Run 3 over a restored copy of the same store state
    // (save / drop / reopen / restore — the WO-M04B
    // persistence path): the projection is a function of
    // (request, store state), not of the process.
    let dir2 = dir("determinism-reopen");
    let mut ix2 = Index::open(&dir2, "msx-layers-test", &KEY, config()).unwrap();
    for (k, date, text) in docs {
        ix2.ingest_full(k, d(date), text, AssertionState::Claimed, "user").unwrap();
    }
    ix2.save_state(&dir2).unwrap();
    drop(ix2);
    let mut ix3 = Index::open(&dir2, "msx-layers-test", &KEY, config()).unwrap();
    match ix3.restore_state(&dir2).unwrap() {
        mneme_index::RestoreOutcome::Restored { docs: n } => assert_eq!(n, docs.len()),
        mneme_index::RestoreOutcome::NoState => panic!("restore found no state"),
    }
    let p3 = build_projection(&ix3, &req, &registry).unwrap();
    assert_eq!(p1.manifest_hash, p3.manifest_hash, "hash stable across store reopen");
    assert_eq!(p1.manifest_bytes(), p3.manifest_bytes(), "bytes stable across store reopen");
    assert_eq!(p1.entries, p3.entries);
}

// ── MSX-124 · band knobs ────────────────────────────────────────────────────

/// The WO-A02 chain: consecutive statements share exactly
/// one specific token, no other pair shares any.
fn chain_store(tag: &str) -> Index {
    store(tag, &[
        ("n0", "2026-01-01", "kestrel briefing opens the harbor ledger review"),
        ("n1", "2026-01-02", "kestrel signals the ferry timetable update"),
        ("n2", "2026-01-03", "ferry routes cross the northern channel waters"),
        ("n3", "2026-01-04", "channel markers guide the midnight cargo barges slowly toward the distant lighthouse keeper station"),
        ("n4", "2026-01-05", "lighthouse rotation schedules posted for winter keepers"),
        ("n5", "2026-01-06", "rotation logs archived in the cellar boxes"),
    ])
}

#[test]
fn msx124_band_knobs_default_2_4_and_caller_bands_change_closure_only() {
    let ix = chain_store("bands");
    let registry = seed_layers();

    // Default band edges (the estate policy data's 2/4,
    // carried on the request): Hot ≤2, Warm 3–4, Cold 5.
    let mut req = request(&["user"], &["Semantic"], &["n0"]);
    req.depth = 6;
    req.hot_hops = 2;
    req.warm_hops = 4;
    let p = build_projection(&ix, &req, &registry).unwrap();
    let band = |pr: &mneme_perspective::Projection, k: &str| pr.entry(k).unwrap().band;
    assert_eq!(band(&p, "n0"), Band::Hot);
    assert_eq!(band(&p, "n2"), Band::Hot);
    assert_eq!(band(&p, "n3"), Band::Warm);
    assert_eq!(band(&p, "n4"), Band::Warm);
    assert_eq!(band(&p, "n5"), Band::Cold);
    let default_working = p.working_keys();
    assert_eq!(default_working.len(), 5, "working set = Hot+Warm at 2/4");

    // A caller-supplied band (0/1) changes the closure —
    // and nothing else: same entries, same hop distances,
    // same assertion/raw id lists in the manifest.
    let mut req2 = request(&["user"], &["Semantic"], &["n0"]);
    req2.depth = 6;
    req2.hot_hops = 0;
    req2.warm_hops = 1;
    let p2 = build_projection(&ix, &req2, &registry).unwrap();
    assert_eq!(band(&p2, "n0"), Band::Hot);
    assert_eq!(band(&p2, "n1"), Band::Warm);
    assert_eq!(band(&p2, "n2"), Band::Cold);
    assert_eq!(band(&p2, "n5"), Band::Cold);
    assert_eq!(p2.working_keys().len(), 2, "working set shrinks to the caller's band");
    assert_ne!(p2.working_keys(), default_working, "the closure changed");

    let shape = |pr: &mneme_perspective::Projection| {
        pr.entries.iter().map(|e| (e.key.clone(), e.hops, e.assertion_id.clone(), e.raw_id.clone())).collect::<Vec<_>>()
    };
    assert_eq!(shape(&p), shape(&p2), "entries/hops/ids unchanged — only banding moved");
    assert_eq!(p.manifest.assertion_id_list_hash, p2.manifest.assertion_id_list_hash);
    assert_eq!(p.manifest.raw_id_list_hash, p2.manifest.raw_id_list_hash);
    assert_eq!(p.manifest.counts_by_state, p2.manifest.counts_by_state);
    // The request hash DOES move: the knobs are request
    // inputs, and the manifest is honest about them.
    assert_ne!(p.manifest.request_hash, p2.manifest.request_hash);
}
