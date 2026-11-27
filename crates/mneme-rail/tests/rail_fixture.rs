//! Shared fixture for the MSX-107..114 rail test files.
//! (A test-only helper module; each test file declares
//! `mod rail_fixture;` — the functions are also used by the
//! checkpoint / TTL / drift tests directly.)

#![allow(dead_code)]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain};
use mneme_rail::{CrossScopeRequest, Rail, RedeemAsk};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

pub const KEY: [u8; 32] = [0x11; 32];
pub const HOME: &str = "scope-alpha";
pub const TARGET: &str = "scope-beta";

pub fn now_ms() -> i64 {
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

pub fn human_chain() -> IdentityChain {
    IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            leaf_link(ChainLevel::Human, "human-commitment-1"),
            leaf_link(ChainLevel::Software, "agent-test"),
        ],
    }
}

pub fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-rail-msx-{}-{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

pub fn open_rail(dir: &PathBuf) -> Rail<MemoryBackend> {
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    Rail::new(
        dir,
        backend,
        Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "mneme-rail-msx-test",
        &KEY,
    )
    .unwrap()
}

pub struct Fixture {
    pub rail: Rail<MemoryBackend>,
    pub cross_a: String,
    pub cross_b: String,
    pub dir: PathBuf,
}

pub fn fixture(tag: &str) -> Fixture {
    let dir = tmpdir(tag);
    let mut rail = open_rail(&dir);
    let reference = CredentialRef::new("reader", "memory").unwrap();
    let issue_cross = |rail: &mut Rail<MemoryBackend>| {
        rail.gate_mut()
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
            .id
    };
    let cross_a = issue_cross(&mut rail);
    let cross_b = issue_cross(&mut rail);
    Fixture { rail, cross_a, cross_b, dir }
}

pub fn policy_target() -> Value {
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

pub fn cross_request(
    grant_handle_id: &str,
    single_use: bool,
    max_uses: Option<u32>,
    nonce: &str,
    now: i64,
    ttl_ms: i64,
) -> CrossScopeRequest {
    CrossScopeRequest {
        home_scope: HOME.to_string(),
        target_scope: TARGET.to_string(),
        grant_handle_id: grant_handle_id.to_string(),
        chain: human_chain(),
        layers: vec!["semantic".to_string()],
        max_state: "claimed".to_string(),
        op: "read".to_string(),
        aud: "memory-mcp".to_string(),
        ttl_ms,
        single_use,
        max_uses,
        nonce: nonce.to_string(),
        now_ms: now,
    }
}

pub fn redeem_ask(nonce: &str, at: i64) -> RedeemAsk {
    RedeemAsk {
        scope: TARGET.to_string(),
        layer: "semantic".to_string(),
        state: "claimed".to_string(),
        op: "read".to_string(),
        aud: "memory-mcp".to_string(),
        nonce: nonce.to_string(),
        now_ms: at,
    }
}
