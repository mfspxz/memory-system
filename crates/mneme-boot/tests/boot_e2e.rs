//! mneme-boot end-to-end acceptance: a sample agent boots for a
//! sample job and gets a bundle that is complete, bounded, and
//! honest. All policy documents, scopes, chains and manual content
//! in this file are caller data, written the way any caller would.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_boot::{
    boot, BootLimits, BootRequest, IdentitySlot, ManualError, ManualOutcome, ManualQuery,
    ManualResolver, ManualSection, ManualSlot, PositionSlot, RecallSlot, RECALL_CHANNELS,
};
use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, DenyReason, GateRequest, GrantScope, IdentityChain,
    MemoryGate, ScopeAsk,
};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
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
        max_section_bytes: 2_048,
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

/// A resolver with one real manual (for "sample-job"), an honest
/// NoManual for everything else.
struct SampleManuals;

impl ManualResolver for SampleManuals {
    fn resolve(&self, query: &ManualQuery) -> Result<ManualOutcome, ManualError> {
        if query.job == "sample-job" {
            Ok(ManualOutcome::Sections(vec![
                ManualSection {
                    address: "§1.1".to_string(),
                    title: "What the sample job is".to_string(),
                    body: "The sample job files one report per run. See §2.1 for the filing law."
                        .to_string(),
                },
                ManualSection {
                    address: "§2.1".to_string(),
                    title: "Filing law".to_string(),
                    body: "A filing is complete when its receipt verifies. Nothing else counts."
                        .to_string(),
                },
            ]))
        } else {
            Ok(ManualOutcome::NoManual)
        }
    }
}

#[test]
fn boot_complete_and_bounded() {
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(
        &mut gate,
        &SampleManuals,
        boot_request(&handle_id, "sample-job", "boot-1"),
    );

    // (a) Complete: every slot filled, from its real source.
    assert!(bundle.is_complete(), "bundle: {bundle:?}");
    match &bundle.identity {
        IdentitySlot::Granted {
            handle_id: h,
            trace_sha256,
            presentation,
            ..
        } => {
            assert_eq!(h, &handle_id);
            assert_eq!(trace_sha256.len(), 64);
            assert_eq!(presentation.presentations, 1);
        }
        other => panic!("expected Granted identity, got {other:?}"),
    }
    match &bundle.manual {
        ManualSlot::Ready { how_to, sections } => {
            assert_eq!(how_to.format_ref, "manualforge/law-of-root");
            assert_eq!(sections.len(), 2);
            assert_eq!(sections[0].address, "§1.1");
        }
        other => panic!("expected Ready manual, got {other:?}"),
    }
    match &bundle.position {
        PositionSlot::Staked {
            request,
            request_hash,
        } => {
            assert_eq!(request.reader_handle_id, handle_id);
            assert_eq!(request.task, "sample-job");
            assert_eq!(request.anchors, vec!["folder:sample-job".to_string()]);
            assert_eq!(request_hash.len(), 64);
        }
        other => panic!("expected Staked position, got {other:?}"),
    }
    match &bundle.recall {
        RecallSlot::Handles { handles } => {
            assert_eq!(handles.len(), RECALL_CHANNELS.len());
            for (h, channel) in handles.iter().zip(RECALL_CHANNELS.iter()) {
                assert_eq!(&h.channel, channel);
                assert_eq!(h.handle.len(), 64);
                assert_eq!(h.scope, "scope-alpha");
                assert_eq!(h.max_state, "claimed");
            }
        }
        other => panic!("expected recall handles, got {other:?}"),
    }

    // (b) Bounded: kilobytes, under the stated ceiling — and nothing
    // in the bundle is, or could smuggle, memory content. Markers
    // standing in for a raw corpus record and an unscoped assertion
    // appear nowhere; neither do the field shapes that carry them.
    let size = bundle.serialized_size();
    println!("bundle serialized size: {size} bytes");
    assert!(size <= 16_384, "bundle is {size} bytes, ceiling 16384");
    assert!(size < 8_192, "sample bundle should be a few KB, is {size}");
    let json = serde_json::to_string(&bundle).unwrap();
    for marker in [
        "RAW-CORPUS-MARKER-9f3",
        "UNSCOPED-ASSERTION-MARKER-71c",
        "\"raw_record\"",
        "\"assertions\"",
        "\"records\"",
    ] {
        assert!(!json.contains(marker), "bundle contains {marker}");
    }
}

#[test]
fn boot_no_manual_no_grant_typed_refusals() {
    let (mut gate, _handle_id) = gate_with_grant();
    // A handle this gate never issued, and a job with no manual.
    let bundle = boot(
        &mut gate,
        &SampleManuals,
        boot_request("handle-never-issued", "job-without-a-manual", "boot-2"),
    );

    assert!(!bundle.is_complete());
    match &bundle.identity {
        IdentitySlot::Refused {
            reason: DenyReason::UnknownGrant,
        } => {}
        other => panic!("expected UnknownGrant refusal, got {other:?}"),
    }
    // No manual is an honest slot, not a refusal and not filler:
    // no sections exist, and none were invented.
    match &bundle.manual {
        ManualSlot::NoManual { job, how_to } => {
            assert_eq!(job, "job-without-a-manual");
            assert_eq!(how_to.format_ref, "manualforge/law-of-root");
        }
        other => panic!("expected NoManual, got {other:?}"),
    }
    // Position and recall do not exist without a grant.
    match &bundle.position {
        PositionSlot::Refused { detail } => {
            assert!(detail.contains("unknown_grant"), "detail: {detail}")
        }
        other => panic!("expected position refusal, got {other:?}"),
    }
    match &bundle.recall {
        RecallSlot::Refused { detail } => {
            assert!(detail.contains("unknown_grant"), "detail: {detail}")
        }
        other => panic!("expected recall refusal, got {other:?}"),
    }
    // Even a refused bundle is small.
    assert!(bundle.serialized_size() <= 16_384);
}

/// A resolver that hands back a section far over the stated cap.
struct FatManuals;

impl ManualResolver for FatManuals {
    fn resolve(&self, _query: &ManualQuery) -> Result<ManualOutcome, ManualError> {
        Ok(ManualOutcome::Sections(vec![ManualSection {
            address: "§1.1".to_string(),
            title: "A section the size of a corpus".to_string(),
            body: "x".repeat(64 * 1_024),
        }]))
    }
}

#[test]
fn boot_oversized_manual_section_refused_not_truncated() {
    let (mut gate, handle_id) = gate_with_grant();
    let bundle = boot(
        &mut gate,
        &FatManuals,
        boot_request(&handle_id, "sample-job", "boot-3"),
    );

    // Identity still granted; the manual slot refuses, whole —
    // the 64 KiB section is nowhere in the bundle, cut or otherwise.
    assert!(matches!(bundle.identity, IdentitySlot::Granted { .. }));
    match &bundle.manual {
        ManualSlot::Refused { detail } => {
            assert!(detail.contains("over the stated limit"), "detail: {detail}")
        }
        other => panic!("expected manual refusal, got {other:?}"),
    }
    let json = serde_json::to_string(&bundle).unwrap();
    assert!(!json.contains(&"x".repeat(1_024)));
    assert!(bundle.serialized_size() <= 16_384);
}
