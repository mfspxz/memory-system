//! WO-A01 acceptance tests. All policy documents, scopes, layers and
//! chain subjects in this file are caller data, written here the way
//! any caller would write them — the gate crate ships none of it.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, DenyReason, GateDecision, GateRequest, GrantScope,
    IdentityChain, MemoryGate, ProofStep, ScopeAsk,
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
            leaf_link(ChainLevel::Software, "agent-test"),
        ],
    }
}

fn headless_chain() -> IdentityChain {
    IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            leaf_link(ChainLevel::Software, "agent-test"),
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

fn gate_with_grant(max_uses: Option<u32>) -> (MemoryGate<MemoryBackend>, String) {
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
            max_uses,
            grant_scope(),
        )
        .unwrap();
    (gate, handle.id)
}

fn request(handle_id: &str, chain: IdentityChain, nonce: &str, now: i64) -> GateRequest {
    GateRequest {
        handle_id: handle_id.to_string(),
        chain,
        ask: ScopeAsk {
            scope: "scope-alpha".to_string(),
            layer: "semantic".to_string(),
            op: "read".to_string(),
            state: "claimed".to_string(),
        },
        nonce: nonce.to_string(),
        now_ms: now,
    }
}

/// Caller policy A: requires a human terminus, an unexpired grant,
/// and asks confined to scope-alpha over the semantic/temporal
/// layers for read/write.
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

/// Caller policy B: identical shape, but the SCOPE gate names a
/// different scope. Same request, opposite verdict, zero code change.
fn policy_b() -> Value {
    json!({
        "on_empty": "deny",
        "on_missing_input": "fail",
        "gates": [
            {"name": "CHAIN", "predicates": [
                {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
            {"name": "SCOPE", "predicates": [
                {"input": "scope_requested", "op": "eq", "threshold": "scope-beta"}]}
        ]
    })
}

#[test]
fn valid_grant_passes_with_trace_hash() {
    let (mut gate, handle_id) = gate_with_grant(None);
    let now = now_ms();
    let decision = gate.decide(&request(&handle_id, human_chain(), "n-1", now), &policy_a());
    match &decision {
        GateDecision::Allow {
            presentation,
            trace_sha256,
            ..
        } => {
            assert_eq!(trace_sha256.len(), 64);
            assert!(trace_sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert_eq!(presentation.presentations, 1);
            assert_eq!(presentation.first_seen_ms, now);
        }
        other => panic!("expected Allow, got {other:?}"),
    }
    assert_eq!(decision.trace_sha256().map(|s| s.len()), Some(64));
}

#[test]
fn replayed_presentation_refused_with_original_record() {
    let (mut gate, handle_id) = gate_with_grant(None);
    let now = now_ms();
    let req = request(&handle_id, human_chain(), "n-dup", now);
    assert!(gate.decide(&req, &policy_a()).is_allow());
    let second = gate.decide(&req, &policy_a());
    match second {
        GateDecision::Deny {
            reason: DenyReason::ReplayedPresentation { original },
            ..
        } => {
            // The refusal carries the original record: the first
            // presentation's instant, and both presentations counted.
            assert_eq!(original.first_seen_ms, now);
            assert_eq!(original.presentations, 2);
            assert_eq!(original.seal.len(), 64);
        }
        other => panic!("expected ReplayedPresentation denial, got {other:?}"),
    }
}

#[test]
fn chain_without_human_terminus_refused() {
    let (mut gate, handle_id) = gate_with_grant(None);
    let decision = gate.decide(
        &request(&handle_id, headless_chain(), "n-1", now_ms()),
        &policy_a(),
    );
    match decision {
        GateDecision::Deny {
            reason: DenyReason::PolicyDenied { failed_gate },
            trace_sha256,
            ..
        } => {
            assert_eq!(failed_gate.as_deref(), Some("CHAIN"));
            assert_eq!(trace_sha256.map(|s| s.len()), Some(64));
        }
        other => panic!("expected PolicyDenied at CHAIN, got {other:?}"),
    }
}

#[test]
fn underspecified_policy_fails_closed() {
    let (mut gate, handle_id) = gate_with_grant(None);
    // Missing a required field: org-029's policy type cannot be
    // constructed from this at all, and the gate answers Deny.
    let underspecified = json!({"on_empty": "deny", "gates": []});
    let decision = gate.decide(
        &request(&handle_id, human_chain(), "n-1", now_ms()),
        &underspecified,
    );
    match decision {
        GateDecision::Deny {
            reason: DenyReason::PolicyDataInvalid { .. },
            trace_sha256: None,
            ..
        } => {}
        other => panic!("expected PolicyDataInvalid denial, got {other:?}"),
    }
    // Empty object likewise.
    let decision = gate.decide(
        &request(&handle_id, human_chain(), "n-2", now_ms()),
        &json!({}),
    );
    assert!(matches!(
        decision,
        GateDecision::Deny {
            reason: DenyReason::PolicyDataInvalid { .. },
            ..
        }
    ));
    // A complete but empty policy under the caller's own deny-on-empty
    // configuration also denies, attributed to no gate.
    let empty_deny = json!({"on_empty": "deny", "on_missing_input": "fail", "gates": []});
    let decision = gate.decide(
        &request(&handle_id, human_chain(), "n-3", now_ms()),
        &empty_deny,
    );
    match decision {
        GateDecision::Deny {
            reason: DenyReason::PolicyDenied { failed_gate: None },
            ..
        } => {}
        other => panic!("expected unattributed PolicyDenied, got {other:?}"),
    }
}

#[test]
fn swapping_policy_data_flips_the_verdict() {
    let (mut gate, handle_id) = gate_with_grant(None);
    let now = now_ms();
    assert!(gate
        .decide(&request(&handle_id, human_chain(), "n-1", now), &policy_a())
        .is_allow());
    let flipped = gate.decide(&request(&handle_id, human_chain(), "n-2", now), &policy_b());
    assert!(matches!(
        flipped,
        GateDecision::Deny {
            reason: DenyReason::PolicyDenied { .. },
            ..
        }
    ));
}

#[test]
fn unknown_handle_refused() {
    let (mut gate, _handle_id) = gate_with_grant(None);
    let decision = gate.decide(
        &request("grant_never_issued", human_chain(), "n-1", now_ms()),
        &policy_a(),
    );
    assert!(matches!(
        decision,
        GateDecision::Deny {
            reason: DenyReason::UnknownGrant,
            ..
        }
    ));
}

#[test]
fn revoked_grant_refused() {
    let (mut gate, handle_id) = gate_with_grant(None);
    gate.revoke("test-caller", &handle_id).unwrap();
    let decision = gate.decide(&request(&handle_id, human_chain(), "n-1", now_ms()), &policy_a());
    assert!(matches!(
        decision,
        GateDecision::Deny {
            reason: DenyReason::GrantRevoked,
            ..
        }
    ));
}

#[test]
fn expired_grant_refused_intrinsically() {
    // MSX-081: expiry is a gate intrinsic — refused as GrantExpired
    // before policy evaluation (was: refused by policy A's EXPIRY
    // gate as PolicyDenied; policy A still carries the gate as
    // defence in depth, it is simply no longer load-bearing).
    let (mut gate, handle_id) = gate_with_grant(None);
    // Two hours past mint: beyond the one-hour handle TTL.
    let decision = gate.decide(
        &request(&handle_id, human_chain(), "n-1", now_ms() + 7_200_000),
        &policy_a(),
    );
    match decision {
        GateDecision::Deny {
            reason: DenyReason::GrantExpired { .. },
            ..
        } => {}
        other => panic!("expected GrantExpired, got {other:?}"),
    }
}

#[test]
fn altered_merkle_path_refused() {
    let (mut gate, handle_id) = gate_with_grant(None);
    let mut chain = human_chain();
    // Forge the human link: a proof step that does not recompute.
    chain.links[1].proof = vec![ProofStep {
        sibling: "00".repeat(32),
        sibling_is_left: false,
    }];
    let decision = gate.decide(&request(&handle_id, chain, "n-1", now_ms()), &policy_a());
    assert!(matches!(
        decision,
        GateDecision::Deny {
            reason: DenyReason::ChainInvalid { .. },
            ..
        }
    ));
}

#[test]
fn multi_link_merkle_proof_verifies() {
    use mneme_gate::chain_facts;
    // A two-leaf level set: leaves for two subjects, root over the pair.
    let leaf_a = chain_leaf(ChainLevel::Human, "human-commitment-1");
    let leaf_b = chain_leaf(ChainLevel::Human, "human-commitment-2");
    let root = {
        use sha2::{Digest, Sha256};
        let a: [u8; 32] = hex::decode(&leaf_a).unwrap().try_into().unwrap();
        let b: [u8; 32] = hex::decode(&leaf_b).unwrap().try_into().unwrap();
        let mut h = Sha256::new();
        h.update(a);
        h.update(b);
        hex::encode(h.finalize())
    };
    let chain = IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            ChainLink {
                level: ChainLevel::Human,
                subject: "human-commitment-1".to_string(),
                level_root: root,
                proof: vec![ProofStep {
                    sibling: leaf_b,
                    sibling_is_left: false,
                }],
            },
            leaf_link(ChainLevel::Software, "agent-test"),
        ],
    };
    let facts = chain_facts(&chain);
    assert!(facts.verified);
    assert!(facts.human_terminus_present);
}

#[test]
fn single_use_grant_budget_enforced_across_nonces() {
    let (mut gate, handle_id) = gate_with_grant(Some(1));
    let now = now_ms();
    assert!(gate
        .decide(&request(&handle_id, human_chain(), "n-1", now), &policy_a())
        .is_allow());
    // A fresh nonce is a new presentation, not a replay — the use
    // budget is what refuses it.
    let second = gate.decide(&request(&handle_id, human_chain(), "n-2", now), &policy_a());
    match second {
        GateDecision::Deny {
            reason: DenyReason::UseBudgetExhausted { max_uses: 1, presentations: 2 },
            ..
        } => {}
        other => panic!("expected UseBudgetExhausted, got {other:?}"),
    }
}

#[test]
fn grant_for_unknown_ref_cannot_be_issued() {
    let backend = MemoryBackend::new();
    let mut gate = MemoryGate::new(backend, Retention::new(Some(600_000), Some(1_000)).unwrap());
    let missing = CredentialRef::new("ghost", "memory").unwrap();
    let result = gate.issue_grant(
        "test-caller",
        &missing,
        vec!["memory.local".to_string()],
        3_600_000,
        None,
        grant_scope(),
    );
    assert!(result.is_err());
}
