//! WO-A03 acceptance tests. All scopes, policies, chains and
//! subjects here are caller data, written the way any caller
//! would write them — the rail crate ships none of it.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, GateDecision, GateRequest, GrantScope, IdentityChain,
    ScopeAsk,
};
use mneme_rail::{
    CrossScopeRequest, PromotedSlice, Rail, RailError, RedeemAsk, SliceRef,
};
use mneme_spine::receipt::verify_chain_with;
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x11; 32];
const HOME: &str = "scope-alpha";
const TARGET: &str = "scope-beta";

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

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mneme-rail-test-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A rail whose gate holds two grants: a home-scope grant for
/// scope-alpha and a cross-scope grant (issued under the target
/// scope's owner chain) covering scope-beta.
struct Fixture {
    rail: Rail<MemoryBackend>,
    home_handle: String,
    cross_handle: String,
    dir: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let dir = tmpdir(tag);
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    let mut rail = Rail::new(
        &dir,
        backend,
        Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "mneme-rail-test",
        &KEY,
    )
    .unwrap();
    let home_handle = rail
        .gate_mut()
        .issue_grant(
            "test-caller",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            GrantScope {
                scopes: vec![HOME.to_string()],
                layers: vec!["semantic".to_string()],
                ops: vec!["read".to_string()],
                max_state: "claimed".to_string(),
            },
        )
        .unwrap()
        .id;
    let cross_handle = rail
        .gate_mut()
        .issue_grant(
            "target-scope-owner",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            GrantScope {
                scopes: vec![TARGET.to_string()],
                layers: vec!["semantic".to_string()],
                ops: vec!["read".to_string(), "promote".to_string()],
                max_state: "proven".to_string(),
            },
        )
        .unwrap()
        .id;
    Fixture {
        rail,
        home_handle,
        cross_handle,
        dir,
    }
}

/// Caller policy for the home scope.
fn policy_home() -> Value {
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
                {"input": "grant_scopes", "op": "contains", "threshold": "scope-alpha"}]}
        ]
    })
}

/// Caller policy for the target scope: the cross-scope grant
/// must cover scope-beta, semantic layer, read/promote ops,
/// under a human-terminated chain.
fn policy_target() -> Value {
    json!({
        "on_empty": "deny",
        "on_missing_input": "fail",
        "gates": [
            {"name": "CHAIN", "predicates": [
                {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
            {"name": "EXPIRY", "predicates": [
                {"input": "grant_expired", "op": "eq", "threshold": false}]},
            {"name": "SCOPE", "predicates": [
                {"input": "scope_requested", "op": "eq", "threshold": "scope-beta"},
                {"input": "grant_scopes", "op": "contains", "threshold": "scope-beta"},
                {"input": "layer_requested", "op": "in", "threshold": ["semantic"]},
                {"input": "op_requested", "op": "in", "threshold": ["read", "promote"]}]}
        ]
    })
}

fn cross_request(fx: &Fixture, op: &str, single_use: bool, max_uses: Option<u32>) -> CrossScopeRequest {
    CrossScopeRequest {
        home_scope: HOME.to_string(),
        target_scope: TARGET.to_string(),
        grant_handle_id: fx.cross_handle.clone(),
        chain: human_chain(),
        layers: vec!["semantic".to_string()],
        max_state: "claimed".to_string(),
        op: op.to_string(),
        aud: "memory-mcp".to_string(),
        ttl_ms: 3_600_000,
        single_use,
        max_uses,
        nonce: format!("nonce-{op}-{}", single_use),
        now_ms: now_ms(),
    }
}

fn find_receipts(rail: &mut Rail<MemoryBackend>, scope: &str, kind: &str) -> Vec<Value> {
    rail.scope_receipts(scope)
        .unwrap()
        .into_iter()
        .map(Value::Object)
        .filter(|e| e["payload"]["kind"] == kind)
        .collect()
}

#[test]
fn same_scope_request_passes_through_gate_normally() {
    let mut fx = fixture("same-scope");
    let req = GateRequest {
        handle_id: fx.home_handle.clone(),
        chain: human_chain(),
        ask: ScopeAsk {
            scope: HOME.to_string(),
            layer: "semantic".to_string(),
            op: "read".to_string(),
            state: "claimed".to_string(),
        },
        nonce: "n-home-1".to_string(),
        now_ms: now_ms(),
    };
    let decision = fx.rail.decide_same_scope(&req, &policy_home());
    assert!(matches!(decision, GateDecision::Allow { .. }), "got {decision:?}");
    // No rail adjudication was minted for a home-scope read:
    // neither scope's rail chain carries an adjudication.
    assert!(find_receipts(&mut fx.rail, HOME, "rail_adjudication").is_empty());
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn cross_scope_valid_chain_adjudicated_and_receipted_in_both_scopes() {
    let mut fx = fixture("cross-ok");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "read", true, None), &policy_target(), "t1")
        .unwrap();
    // The token is exactly bounded and its jti IS the grant handle.
    assert_eq!(adj.token.jti, fx.cross_handle);
    assert_eq!(adj.token.caps.scopes, vec![TARGET.to_string()]);
    assert_eq!(adj.token.caps.layers, vec!["semantic".to_string()]);
    assert_eq!(adj.token.caps.max_state, "claimed");
    assert_eq!(adj.token.caps.ops, vec!["read".to_string()]);
    assert!(adj.token.single_use);
    assert_eq!(adj.trace_sha256.len(), 64);

    // Matching receipts in BOTH scopes' chains, chains verify.
    for scope in [HOME, TARGET] {
        let envs = fx.rail.scope_receipts(scope).unwrap();
        verify_chain_with(&KEY, &envs).unwrap();
        let hits = find_receipts(&mut fx.rail, scope, "rail_adjudication");
        assert_eq!(hits.len(), 1, "scope {scope}");
        assert_eq!(hits[0]["payload"]["decision"], "allow");
        assert_eq!(
            hits[0]["payload"]["adjudication_id"],
            adj.adjudication_id.as_str()
        );
        assert_eq!(hits[0]["payload"]["grant_handle"], fx.cross_handle.as_str());
    }
    // Both chains were fresh and the payload is shared, so the
    // two envelopes are byte-identical — matching receipts.
    assert_eq!(adj.home_receipt_seal, adj.target_receipt_seal);
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn cross_scope_without_human_chain_refused_and_receipted() {
    let mut fx = fixture("cross-nochain");
    let mut req = cross_request(&fx, "read", true, None);
    req.chain = headless_chain();
    let err = fx.rail.adjudicate(&req, &policy_target(), "t1").unwrap_err();
    match err {
        RailError::GateDenied { detail, .. } => {
            assert!(detail.contains("policy_denied"), "detail: {detail}");
        }
        other => panic!("expected GateDenied, got {other:?}"),
    }
    for scope in [HOME, TARGET] {
        let hits = find_receipts(&mut fx.rail, scope, "rail_adjudication");
        assert_eq!(hits.len(), 1, "scope {scope}");
        assert_eq!(hits[0]["payload"]["decision"], "deny");
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn cross_scope_with_unknown_grant_refused() {
    let mut fx = fixture("cross-unknown");
    let mut req = cross_request(&fx, "read", true, None);
    req.grant_handle_id = "grant_never_issued".to_string();
    let err = fx.rail.adjudicate(&req, &policy_target(), "t1").unwrap_err();
    assert!(matches!(err, RailError::GateDenied { .. }), "got {err:?}");
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn every_token_bound_is_enforced_at_redemption() {
    let mut fx = fixture("bounds");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "read", false, Some(1)), &policy_target(), "t1")
        .unwrap();
    let token = adj.token.clone();
    let now = now_ms();
    let ask = |scope: &str, layer: &str, state: &str, aud: &str, nonce: &str, at: i64| RedeemAsk {
        scope: scope.to_string(),
        layer: layer.to_string(),
        state: state.to_string(),
        op: "read".to_string(),
        aud: aud.to_string(),
        nonce: nonce.to_string(),
        now_ms: at,
    };
    // Scope bound.
    assert!(matches!(
        fx.rail.redeem(&token, &ask("scope-gamma", "semantic", "claimed", "memory-mcp", "b1", now), "t2"),
        Err(RailError::BoundViolation { ref bound, .. }) if bound == "scope"
    ));
    // Layers bound.
    assert!(matches!(
        fx.rail.redeem(&token, &ask(TARGET, "causal", "claimed", "memory-mcp", "b2", now), "t2"),
        Err(RailError::BoundViolation { ref bound, .. }) if bound == "layers"
    ));
    // Max-state bound.
    assert!(matches!(
        fx.rail.redeem(&token, &ask(TARGET, "semantic", "proven", "memory-mcp", "b3", now), "t2"),
        Err(RailError::BoundViolation { ref bound, .. }) if bound == "max_state"
    ));
    // Audience bound.
    assert!(matches!(
        fx.rail.redeem(&token, &ask(TARGET, "semantic", "claimed", "other-aud", "b4", now), "t2"),
        Err(RailError::BoundViolation { ref bound, .. }) if bound == "aud"
    ));
    // TTL bound.
    assert!(matches!(
        fx.rail.redeem(&token, &ask(TARGET, "semantic", "claimed", "memory-mcp", "b5", token.exp + 1), "t2"),
        Err(RailError::BoundViolation { ref bound, .. }) if bound == "ttl"
    ));
    // A conforming redemption succeeds — the violations above
    // consumed nothing.
    let ok = fx
        .rail
        .redeem(&token, &ask(TARGET, "semantic", "claimed", "memory-mcp", "b6", now), "t3")
        .unwrap();
    assert_eq!(ok.jti, token.jti);
    // Use-count bound (max_uses = 1): a second, fresh-nonce
    // redemption is refused on the count.
    assert!(matches!(
        fx.rail.redeem(&token, &ask(TARGET, "semantic", "claimed", "memory-mcp", "b7", now), "t4"),
        Err(RailError::UseBudgetExhausted { max_uses: 1, redemptions: 1 })
    ));
    // Denials were receipted in both scopes too.
    assert!(!find_receipts(&mut fx.rail, HOME, "rail_redemption").is_empty());
    assert!(!find_receipts(&mut fx.rail, TARGET, "rail_redemption").is_empty());
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn single_use_second_presentation_is_replay_with_original_record() {
    let mut fx = fixture("replay");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "read", true, None), &policy_target(), "t1")
        .unwrap();
    let token = adj.token.clone();
    let now = now_ms();
    let ask = |nonce: &str| RedeemAsk {
        scope: TARGET.to_string(),
        layer: "semantic".to_string(),
        state: "claimed".to_string(),
        op: "read".to_string(),
        aud: "memory-mcp".to_string(),
        nonce: nonce.to_string(),
        now_ms: now,
    };
    let first = fx.rail.redeem(&token, &ask("r1"), "t2").unwrap();
    assert_eq!(first.presentation.first_seen_ms, now);
    // Second presentation — even under a fresh nonce — is a
    // replay verdict carrying the first redemption's record.
    let err = fx.rail.redeem(&token, &ask("r2-different-nonce"), "t3").unwrap_err();
    match err {
        RailError::Replay { original } => {
            assert_eq!(original.first_seen_ms, now);
            assert_eq!(original.presentations, 2);
        }
        other => panic!("expected Replay, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn fhe_leg_returns_typed_unbuilt_error() {
    let fx = fixture("fhe");
    let err = fx.rail.settle_licensed_result("any-jti", b"proof").unwrap_err();
    match err {
        RailError::Unbuilt { ref leg, .. } => assert_eq!(leg, "fhe_payment"),
        other => panic!("expected Unbuilt, got {other:?}"),
    }
    assert!(err.to_string().contains("unbuilt"));
    let _ = std::fs::remove_dir_all(&fx.dir);
}

fn test_slice() -> SliceRef {
    SliceRef {
        assertion_id: "assertion-123".to_string(),
        birth_scope: HOME.to_string(),
        provenance: "raw:deadbeef#0..31".to_string(),
        subject: "zack".to_string(),
        predicate: "allergic_to".to_string(),
        object: "shellfish".to_string(),
        state: "claimed".to_string(),
        ingested_by: Some("ingest-lane-7".to_string()),
    }
}

#[test]
fn promotion_keeps_birth_scope_and_provenance_in_value_and_both_receipts() {
    let mut fx = fixture("promote");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "promote", false, Some(4)), &policy_target(), "t1")
        .unwrap();
    let promoted: PromotedSlice = fx
        .rail
        .promote(&adj.token, &test_slice(), TARGET, "agent-test", now_ms(), "t2")
        .unwrap();
    // The value: birth scope and provenance verbatim, never laundered.
    assert_eq!(promoted.slice.birth_scope, HOME);
    assert_eq!(promoted.slice.provenance, "raw:deadbeef#0..31");
    assert_eq!(promoted.reached_scope, TARGET);
    assert_eq!(promoted.adjudicating_grant, fx.cross_handle);
    // Both scopes' receipts name the birth scope, the
    // provenance, and the adjudicating grant.
    for scope in [HOME, TARGET] {
        let hits = find_receipts(&mut fx.rail, scope, "rail_promotion");
        assert_eq!(hits.len(), 1, "scope {scope}");
        assert_eq!(hits[0]["payload"]["birth_scope"], HOME);
        assert_eq!(hits[0]["payload"]["provenance"], "raw:deadbeef#0..31");
        assert_eq!(
            hits[0]["payload"]["adjudicating_grant"],
            fx.cross_handle.as_str()
        );
        assert_eq!(
            hits[0]["payload"]["adjudication_id"],
            promoted.adjudication_id.as_str()
        );
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn ingester_cannot_promote_its_own_quarantine() {
    let mut fx = fixture("self-promote");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "promote", false, Some(4)), &policy_target(), "t1")
        .unwrap();
    // The requester IS the lane that ingested the slice.
    let err = fx
        .rail
        .promote(&adj.token, &test_slice(), TARGET, "ingest-lane-7", now_ms(), "t2")
        .unwrap_err();
    assert!(
        matches!(err, RailError::SelfPromotionRefused { .. }),
        "got {err:?}"
    );
    for scope in [HOME, TARGET] {
        let hits = find_receipts(&mut fx.rail, scope, "rail_promotion");
        assert_eq!(hits.len(), 1, "scope {scope}");
        assert_eq!(hits[0]["payload"]["decision"], "deny");
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}
