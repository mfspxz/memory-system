//! MSX-103 — boot a second job type end-to-end through
//! mneme-boot-manual (not the 'mem0' job).
//!
//! Acceptance (verbatim): "bundle produced for the new
//! job; a tampered catalog is still refused."
//!
//! The second job is "wehrle game design", which resolves
//! through the REAL production catalog to the real
//! wehrle-game-design manual. The bundle must carry that
//! manual's level-1 outline by reference (id + verified
//! source sha256), and the same boot against a catalog
//! whose wehrle hash is tampered must refuse the manual
//! slot — stale sections are never delivered.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_boot::{boot, BootLimits, BootRequest, IdentitySlot, ManualSlot};
use mneme_boot_manual::CatalogManualResolver;
use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, GateRequest, GrantScope, IdentityChain, MemoryGate,
    ScopeAsk,
};
use mneme_manual::{sha256_hex, Catalog};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

const EXCERPT_BYTES: usize = 384;
const JOB: &str = "wehrle game design";

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

fn real_catalog() -> Catalog {
    let ws = workspace_root();
    let store = ws.join("memory-system/store/manual");
    let c = Catalog::load(&store).expect("production catalog loads");
    assert!(
        c.manuals.iter().any(|m| m.id == "wehrle-game-design"),
        "wehrle-game-design in the real catalog"
    );
    c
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
            GrantScope {
                scopes: vec!["scope-alpha".to_string()],
                layers: vec!["semantic".to_string(), "temporal".to_string()],
                ops: vec!["read".to_string(), "write".to_string()],
                max_state: "claimed".to_string(),
            },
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

fn boot_request(handle_id: &str, nonce: &str) -> BootRequest {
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
        job: JOB.to_string(),
        manual_format_ref: "manualforge/law-of-root".to_string(),
        anchors: vec!["folder:wehrle".to_string()],
        layers: vec!["semantic".to_string()],
        depth: 2,
        as_of_ms: now_ms(),
        state_ceiling: "claimed".to_string(),
        hot_hops: 2,
        warm_hops: 4,
        limits: BootLimits {
            max_manual_sections: 8,
            max_section_bytes: 1_024,
            max_bundle_bytes: 16_384,
        },
    }
}

#[test]
fn boot_second_job_type_wehrle_end_to_end() {
    let catalog = real_catalog();
    let entry = catalog
        .manuals
        .iter()
        .find(|m| m.id == "wehrle-game-design")
        .unwrap()
        .clone();
    let disk_sha = sha256_hex(&std::fs::read(&entry.source_path).unwrap());
    assert_eq!(disk_sha, entry.sha256);

    let resolver = CatalogManualResolver::new(catalog, EXCERPT_BYTES, 8);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(&mut gate, &resolver, boot_request(&handle_id, "msx103-1"));

    assert!(bundle.is_complete(), "bundle: {bundle:?}");
    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    match &bundle.manual {
        ManualSlot::Ready { sections, .. } => {
            let got: Vec<(&str, &str)> = sections
                .iter()
                .map(|s| (s.address.as_str(), s.title.as_str()))
                .collect();
            assert_eq!(
                got,
                vec![
                    ("§1", "Overview"),
                    ("§2", "The Law as a document system"),
                    ("§3", "Teachability engineering"),
                    ("§4", "Living rules"),
                    ("§5", "Design-in-public communication"),
                    (
                        "§6",
                        "Extracted principles: what works for logical systems of development"
                    ),
                    ("§7", "References"),
                ]
            );
            for s in sections {
                assert!(s.body.contains("wehrle-game-design"), "body: {}", s.body);
                assert!(s.body.contains(&disk_sha), "body: {}", s.body);
                assert!(s.body.len() <= 1_024);
            }
        }
        other => panic!("expected Ready manual for the wehrle job, got {other:?}"),
    }
    assert!(bundle.serialized_size() <= 16_384);
}

#[test]
fn boot_second_job_tampered_catalog_still_refused() {
    let mut catalog = real_catalog();
    for m in catalog.manuals.iter_mut() {
        if m.id == "wehrle-game-design" {
            m.sha256 = "0".repeat(64);
        }
    }
    let resolver = CatalogManualResolver::new(catalog, EXCERPT_BYTES, 8);
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(&mut gate, &resolver, boot_request(&handle_id, "msx103-2"));

    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    match &bundle.manual {
        ManualSlot::Refused { detail } => {
            assert!(detail.contains("stale catalog"), "detail: {detail}")
        }
        other => panic!("expected manual refusal on tampered catalog, got {other:?}"),
    }
}
