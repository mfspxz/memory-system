//! MSX-126 — cross-scope promotion grants (Amendment
//! A4.2): promotion without a target-owner grant is
//! refused, and the refusal is receipted in BOTH scopes'
//! chains.
//!
//! The target-owner grant in this design is the rail's
//! adjudication itself: a promotion token exists only
//! because the target scope's own policy data allowed
//! the `promote` op at issuance. Two ways to lack it are
//! exercised, plus the granted control:
//! 1. the target owner's policy refuses the promote op
//!    at issuance — no token, GateDenied, deny receipted
//!    in both chains under one adjudication id;
//! 2. the target owner granted a token for `read` only
//!    and promotion is attempted with it — BoundViolation
//!    on the ops bound, deny receipted in both chains;
//! 3. control: with the target owner's promote grant,
//!    the same promotion succeeds.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain};
use mneme_rail::{CrossScopeRequest, Rail, RailError, SliceRef};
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

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mneme-rail-msx126-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    d
}

struct Fixture {
    rail: Rail<MemoryBackend>,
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
        "mneme-rail-msx126",
        &KEY,
    )
    .unwrap();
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
    Fixture { rail, cross_handle, dir }
}

/// The target owner's policy, parameterized on the ops it
/// grants: this data IS the target-owner grant decision.
fn policy_target_ops(ops: &[&str]) -> Value {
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
                {"input": "op_requested", "op": "in", "threshold": ops}]}
        ]
    })
}

fn cross_request(fx: &Fixture, op: &str) -> CrossScopeRequest {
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
        single_use: false,
        max_uses: Some(4),
        nonce: format!("msx126-nonce-{op}"),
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
fn promotion_without_target_owner_grant_refused_at_issuance_and_receipted_in_both_chains() {
    let mut fx = fixture("no-grant");
    // The target owner's policy grants `read` only: a
    // promotion token is never minted.
    let err = fx
        .rail
        .adjudicate(&cross_request(&fx, "promote"), &policy_target_ops(&["read"]), "t1")
        .unwrap_err();
    let (adjudication_id, home_seal, target_seal) = match err {
        RailError::GateDenied { ref adjudication_id, ref home_receipt_seal, ref target_receipt_seal, .. } => {
            (adjudication_id.clone(), home_receipt_seal.clone(), target_receipt_seal.clone())
        }
        other => panic!("expected GateDenied, got {other:?}"),
    };
    // The refusal is receipted in BOTH scopes' chains,
    // under the same adjudication id the error carries,
    // and the returned seals are those envelopes' seals.
    for (scope, seal) in [(HOME, &home_seal), (TARGET, &target_seal)] {
        let hits: Vec<Value> = find_receipts(&mut fx.rail, scope, "rail_adjudication")
            .into_iter()
            .filter(|e| e["payload"]["decision"] == "deny")
            .collect();
        assert_eq!(hits.len(), 1, "scope {scope}: exactly one deny adjudication receipt");
        assert_eq!(hits[0]["payload"]["adjudication_id"], adjudication_id.as_str());
        assert_eq!(hits[0]["payload"]["op"], "promote");
        assert_eq!(hits[0]["payload"]["home_scope"], HOME);
        assert_eq!(hits[0]["payload"]["target_scope"], TARGET);
        assert_eq!(hits[0]["seal"], seal.as_str(), "scope {scope}: error seal is the chain envelope's seal");
    }
    // No promotion happened: neither chain holds a
    // rail_promotion envelope.
    for scope in [HOME, TARGET] {
        assert!(find_receipts(&mut fx.rail, scope, "rail_promotion").is_empty(), "scope {scope}");
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn promotion_with_read_only_token_refused_on_ops_bound_and_receipted_in_both_chains() {
    let mut fx = fixture("read-token");
    // The target owner grants a read token. It is a real
    // grant — for a different act.
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "read"), &policy_target_ops(&["read", "promote"]), "t1")
        .unwrap();
    // Promotion attempted under it: refused on the ops
    // bound (the token's caps carry no `promote`).
    let err = fx
        .rail
        .promote(&adj.token, &test_slice(), TARGET, "agent-test", now_ms(), "t2")
        .unwrap_err();
    match err {
        RailError::BoundViolation { ref bound, .. } => assert_eq!(bound, "ops"),
        other => panic!("expected BoundViolation on ops, got {other:?}"),
    }
    // The refusal is receipted in BOTH scopes' chains:
    // a rail_redemption deny naming the bound and the jti.
    for scope in [HOME, TARGET] {
        let hits: Vec<Value> = find_receipts(&mut fx.rail, scope, "rail_redemption")
            .into_iter()
            .filter(|e| e["payload"]["decision"] == "deny")
            .collect();
        assert_eq!(hits.len(), 1, "scope {scope}: exactly one deny redemption receipt");
        assert_eq!(hits[0]["payload"]["bound"], "ops");
        assert_eq!(hits[0]["payload"]["jti"], fx.cross_handle.as_str());
        assert_eq!(hits[0]["payload"]["home_scope"], HOME);
        assert_eq!(hits[0]["payload"]["target_scope"], TARGET);
        assert!(
            find_receipts(&mut fx.rail, scope, "rail_promotion").is_empty(),
            "scope {scope}: no promotion was receipted as done"
        );
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}

#[test]
fn promotion_with_target_owner_promote_grant_succeeds_control() {
    let mut fx = fixture("granted");
    let adj = fx
        .rail
        .adjudicate(&cross_request(&fx, "promote"), &policy_target_ops(&["read", "promote"]), "t1")
        .unwrap();
    let promoted = fx
        .rail
        .promote(&adj.token, &test_slice(), TARGET, "agent-test", now_ms(), "t2")
        .unwrap();
    assert_eq!(promoted.reached_scope, TARGET);
    assert_eq!(promoted.adjudicating_grant, fx.cross_handle);
    for scope in [HOME, TARGET] {
        let hits = find_receipts(&mut fx.rail, scope, "rail_promotion");
        assert_eq!(hits.len(), 1, "scope {scope}");
        assert_eq!(hits[0]["payload"]["decision"], "allow");
    }
    let _ = std::fs::remove_dir_all(&fx.dir);
}
