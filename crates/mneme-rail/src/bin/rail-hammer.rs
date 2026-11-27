//! rail-hammer — issue + redeem in a tight loop until
//! killed (MSX-112 kill-drill helper).
//!
//! Usage: rail-hammer <root> <token-out.json>
//!
//! Sets up the standard fixture grant over <root>, then
//! loops: adjudicate a fresh single-use token, write it to
//! <token-out.json> (the last token this process issued),
//! redeem it, print one progress line per completed cycle
//! (flushed). The drill kills this process mid-loop; what
//! the chains hold afterwards is the evidence.

use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain};
use mneme_rail::{CrossScopeRequest, Rail, RedeemAsk};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x11; 32];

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: rail-hammer <root> <token-out.json>");
        std::process::exit(2);
    }
    let root = PathBuf::from(&args[0]);
    let token_out = PathBuf::from(&args[1]);

    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    let mut rail = Rail::new(
        &root,
        backend,
        Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "rail-hammer",
        &KEY,
    )
    .expect("open rail");
    let stdout = std::io::stdout();
    let mut i: u64 = 0;
    loop {
        i += 1;
        // A fresh grant per cycle: single-use seals key on
        // the jti (= grant handle), so one grant can only
        // ever carry one single-use token.
        let grant = rail
            .gate_mut()
            .issue_grant(
                "target-scope-owner",
                &reference,
                vec!["memory.local".to_string()],
                3_600_000,
                None,
                GrantScope {
                    scopes: vec!["scope-beta".to_string()],
                    layers: vec!["semantic".to_string()],
                    ops: vec!["read".to_string(), "promote".to_string()],
                    max_state: "proven".to_string(),
                },
            )
            .unwrap()
            .id;
        let now = now_ms();
        let req = CrossScopeRequest {
            home_scope: "scope-alpha".to_string(),
            target_scope: "scope-beta".to_string(),
            grant_handle_id: grant.clone(),
            chain: human_chain(),
            layers: vec!["semantic".to_string()],
            max_state: "claimed".to_string(),
            op: "read".to_string(),
            aud: "memory-mcp".to_string(),
            ttl_ms: 3_600_000,
            single_use: true,
            max_uses: None,
            nonce: format!("hammer-issue-{i}"),
            now_ms: now,
        };
        let adj = rail
            .adjudicate(&req, &policy_target(), "hammer-ts")
            .expect("adjudicate");
        // The last-issued token, on disk BEFORE its
        // redemption is attempted — the drill's subject.
        std::fs::write(
            &token_out,
            serde_json::to_string(&adj.token).unwrap(),
        )
        .unwrap();
        let ask = RedeemAsk {
            scope: "scope-beta".to_string(),
            layer: "semantic".to_string(),
            state: "claimed".to_string(),
            op: "read".to_string(),
            aud: "memory-mcp".to_string(),
            nonce: format!("hammer-redeem-{i}"),
            now_ms: now,
        };
        rail.redeem(&adj.token, &ask, "hammer-ts").expect("redeem");
        let mut lock = stdout.lock();
        writeln!(lock, "cycle {i}").unwrap();
        lock.flush().unwrap();
    }
}
