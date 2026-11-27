//! End-to-end wiring acceptance: mneme-boot assembling a
//! bundle whose manual slot comes from the REAL mneme-manual
//! catalog through CatalogManualResolver.
//!
//! - job "mem0" → the real mem0-manual's level-1 sections, by
//!   reference (manual id + source sha256) + bounded excerpt,
//!   hash-verified by mneme-manual's resolve before delivery;
//! - a manual-less job → honest NoManual, how-to still present;
//! - a tampered catalog hash → the manual slot refuses through
//!   boot, naming the stale catalog — stale text never served;
//! - the bundle stays under the caller's size ceiling with the
//!   real manual content accounted.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_boot::{
    boot, BootLimits, BootRequest, IdentitySlot, ManualSlot, PositionSlot, RecallSlot,
};
use mneme_boot_manual::CatalogManualResolver;
use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, GateRequest, GrantScope, IdentityChain, MemoryGate,
    ScopeAsk,
};
use mneme_manual::{sha256_hex, Catalog};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

const EXCERPT_BYTES: usize = 384;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn workspace_root() -> PathBuf {
    // crates/mneme-boot-manual -> ~/workspace
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

/// The production catalog from the memory system's own store;
/// if it is absent (fresh tree), index the real Mem0 manual
/// into a scratch store instead. Either way the catalog is the
/// real one over the real file.
fn real_catalog() -> Catalog {
    let ws = workspace_root();
    let store = ws.join("memory-system/store/manual");
    if let Ok(c) = Catalog::load(&store) {
        if c.manuals.iter().any(|m| m.id == "mem0-manual") {
            return c;
        }
    }
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("mneme-boot-manual-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    Catalog::index(&scratch, &[ws.join("mem0-manual")]).unwrap()
}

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
            leaf_link(ChainLevel::Software, "agent-sample"),
        ],
    }
}

fn grant_scope() -> GrantScope {
    GrantScope {
        scopes: vec!["scope-alpha".to_string()],
        layers: vec!["semantic".to_string(), "temporal".to_string()],
        ops: vec!["read".to_string(), "write".to_string()],
        max_state: "claimed".to_string(),
    }
}

fn gate_with_grant() -> (MemoryGate<MemoryBackend>, String) {
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    let mut gate = MemoryGate::new(backend, Retention::new(Some(600_000), Some(1_000)).unwrap());
    let handle = gate
        .issue_grant(
            "test-caller",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            grant_scope(),
        )
        .unwrap();
    (gate, handle.id)
}

fn policy_a() -> Value {
    json!({
        "on_empty": "deny",
        "on_missing_input": "fail",
        "gates": [
            {"name": "CHAIN", "predicates": [
                {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
            {"name": "EXPIRY", "predicates": [
                {"input": "grant_expired", "op": "eq", "threshold": false}]},
            {"name": "SCOPE", "predicates": [
                {"input": "scope_requested", "op": "eq", "threshold": "scope-alpha"},
                {"input": "grant_scopes", "op": "contains", "threshold": "scope-alpha"},
                {"input": "layer_requested", "op": "in", "threshold": ["semantic", "temporal"]},
                {"input": "op_requested", "op": "in", "threshold": ["read", "write"]}]}
        ]
    })
}

fn limits() -> BootLimits {
    BootLimits {
        max_manual_sections: 8,
        max_section_bytes: 1_024,
        max_bundle_bytes: 16_384,
    }
}

fn boot_request(handle_id: &str, job: &str, nonce: &str) -> BootRequest {
    BootRequest {
        gate_request: GateRequest {
            handle_id: handle_id.to_string(),
            chain: human_chain(),
            ask: ScopeAsk {
                scope: "scope-alpha".to_string(),
                layer: "semantic".to_string(),
                op: "read".to_string(),
                state: "claimed".to_string(),
            },
            nonce: nonce.to_string(),
            now_ms: now_ms(),
        },
        policy_data: policy_a(),
        job: job.to_string(),
        manual_format_ref: "manualforge/law-of-root".to_string(),
        anchors: vec!["folder:sample-job".to_string()],
        layers: vec!["semantic".to_string()],
        depth: 2,
        as_of_ms: now_ms(),
        state_ceiling: "claimed".to_string(),
        hot_hops: 2,
        warm_hops: 4,
        limits: limits(),
    }
}

#[test]
fn boot_mem0_manual_from_real_catalog() {
    let catalog = real_catalog();
    let entry = catalog
        .manuals
        .iter()
        .find(|m| m.id == "mem0-manual")
        .expect("mem0-manual in the real catalog")
        .clone();
    // The hash the bundle's references must carry is the hash
    // of the file on disk, recomputed here.
    let disk_sha = sha256_hex(&std::fs::read(&entry.source_path).unwrap());
    assert_eq!(disk_sha, entry.sha256);

    let resolver = CatalogManualResolver::new(catalog, EXCERPT_BYTES, 8);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(
        &mut gate,
        &resolver,
        boot_request(&handle_id, "mem0", "wire-1"),
    );

    assert!(bundle.is_complete(), "bundle: {bundle:?}");
    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    assert!(matches!(bundle.position, PositionSlot::Staked { .. }));
    assert!(matches!(bundle.recall, RecallSlot::Handles { .. }));
    match &bundle.manual {
        ManualSlot::Ready { how_to, sections } => {
            assert_eq!(how_to.format_ref, "manualforge/law-of-root");
            // The real manual's outline: its five level-1
            // sections, real addresses and titles, in order.
            let got: Vec<(&str, &str)> = sections
                .iter()
                .map(|s| (s.address.as_str(), s.title.as_str()))
                .collect();
            assert_eq!(
                got,
                vec![
                    ("§1", "Overview"),
                    ("§2", "Why we use it"),
                    ("§3", "How we use it"),
                    ("§4", "Compatibility notes and version pin"),
                    ("§5", "References"),
                ]
            );
            for s in sections {
                // By reference: manual id + the verified source
                // hash ride every delivered section.
                assert!(s.body.contains("mem0-manual"), "body: {}", s.body);
                assert!(s.body.contains(&disk_sha), "body: {}", s.body);
                // Bounded: boot's per-section cap holds.
                assert!(s.body.len() <= 1_024, "section body {} bytes", s.body.len());
            }
            // Real content, not a stub: §1's excerpt is the real
            // opening of the real manual.
            assert!(
                sections[0].body.contains("Mem0 is a memory layer"),
                "§1 body: {}",
                sections[0].body
            );
        }
        other => panic!("expected Ready manual from the real catalog, got {other:?}"),
    }
    let size = bundle.serialized_size();
    println!("wired bundle serialized size: {size} bytes");
    assert!(size <= 16_384, "bundle is {size} bytes, ceiling 16384");
}

#[test]
fn boot_manual_less_job_still_honest_no_manual() {
    let resolver = CatalogManualResolver::new(real_catalog(), EXCERPT_BYTES, 8);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(
        &mut gate,
        &resolver,
        boot_request(&handle_id, "xyzzy quantum banana hammock repair", "wire-2"),
    );

    assert!(bundle.is_complete(), "bundle: {bundle:?}");
    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    match &bundle.manual {
        ManualSlot::NoManual { job, how_to } => {
            assert_eq!(job, "xyzzy quantum banana hammock repair");
            assert_eq!(how_to.format_ref, "manualforge/law-of-root");
        }
        other => panic!("expected honest NoManual, got {other:?}"),
    }
    assert!(bundle.serialized_size() <= 16_384);
}

#[test]
fn boot_stale_catalog_refuses_manual_slot() {
    let mut catalog = real_catalog();
    // Tamper: the catalog's recorded hash no longer matches the
    // file on disk. mneme-manual's resolve must refuse, and
    // boot must surface that as a manual-slot refusal — the
    // stale sections are never delivered.
    for m in catalog.manuals.iter_mut() {
        if m.id == "mem0-manual" {
            m.sha256 = "0".repeat(64);
        }
    }
    let resolver = CatalogManualResolver::new(catalog, EXCERPT_BYTES, 8);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(
        &mut gate,
        &resolver,
        boot_request(&handle_id, "mem0", "wire-3"),
    );

    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    match &bundle.manual {
        ManualSlot::Refused { detail } => {
            assert!(detail.contains("stale catalog"), "detail: {detail}")
        }
        other => panic!("expected manual refusal on stale catalog, got {other:?}"),
    }
    assert!(bundle.serialized_size() <= 16_384);
}
