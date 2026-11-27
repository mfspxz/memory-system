//! WO-FIX-4 — redemption state persistence across restart.
//!
//! M17 attack #17 (PARTIAL) pinned the defect: the rail's
//! issued-token map and redemption seals were process memory
//! only, so after a restart every outstanding token — spent
//! or not — redeemed as `UnknownToken`. Double-spend
//! protection held by amnesia, and legitimate tokens died
//! with the process.
//!
//! These tests assert the fixed behavior: the rail rebuilds
//! its issued-token map and seal registry from its own
//! per-scope receipt chains at open, so a spent single-use
//! token is refused as a `Replay` carrying the original
//! record (before AND after a restart), an unspent token
//! redeems exactly once across the restart boundary, and a
//! multi-use token's spent budget is remembered.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use mneme_gate::{chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain};
use mneme_rail::{CrossScopeRequest, Rail, RailError, RailToken, RedeemAsk, TokenCaps};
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

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-rail-persist-{}-{}",
        std::process::id(),
        tag
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn open_rail(dir: &PathBuf) -> Rail<MemoryBackend> {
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
        "mneme-rail-persistence-test",
        &KEY,
    )
    .unwrap()
}

/// A rail over a fresh store, holding TWO cross-scope grants
/// (single-use seals are on the jti = grant handle, so the
/// spent and unspent tokens need distinct grants).
struct Fixture {
    rail: Rail<MemoryBackend>,
    cross_a: String,
    cross_b: String,
    dir: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let dir = tmpdir(tag);
    let mut rail = open_rail(&dir);
    let reference = CredentialRef::new("reader", "memory").unwrap();
    let mut issue_cross = |rail: &mut Rail<MemoryBackend>| {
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
    Fixture {
        rail,
        cross_a,
        cross_b,
        dir,
    }
}

/// A restart: a brand-new rail (fresh backend, fresh memory)
/// over the same store dir. Only the on-disk chains carry
/// over — exactly the production restart condition.
fn restart(fx: Fixture) -> Rail<MemoryBackend> {
    let dir = fx.dir.clone();
    drop(fx);
    open_rail(&dir)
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

fn cross_request(
    grant_handle_id: &str,
    single_use: bool,
    max_uses: Option<u32>,
    nonce: &str,
    now: i64,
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
        ttl_ms: 3_600_000,
        single_use,
        max_uses,
        nonce: nonce.to_string(),
        now_ms: now,
    }
}

fn redeem_ask(nonce: &str, at: i64) -> RedeemAsk {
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

#[test]
fn spent_token_replays_by_name_after_restart_and_unspent_token_redeems() {
    let mut fx = fixture("spent-and-unspent");
    let dir = fx.dir.clone();
    let now = now_ms();
    let spent = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, true, None, "issue-spent", now),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    let unspent = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_b, true, None, "issue-unspent", now),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;

    // Spend the first token in process 1.
    let first = fx.rail.redeem(&spent, &redeem_ask("r1", now), "t2").unwrap();
    assert_eq!(first.presentation.first_seen_ms, now);
    // In-process double-spend is a replay (pre-existing leg).
    assert!(matches!(
        fx.rail.redeem(&spent, &redeem_ask("r2", now), "t3"),
        Err(RailError::Replay { .. })
    ));

    // Restart. The spent token must STILL be a replay —
    // refused by name, carrying the original record — not an
    // UnknownToken the rail forgot it ever issued.
    let mut rail2 = restart(fx);
    match rail2.redeem(&spent, &redeem_ask("r3", now), "t4") {
        Err(RailError::Replay { original }) => {
            assert_eq!(original.first_seen_ms, now);
            assert_eq!(original.seal.len(), 64);
        }
        other => panic!("spent token after restart not refused as Replay: {other:?}"),
    }
    // The unspent token survives the restart and redeems
    // exactly once...
    let ok = rail2.redeem(&unspent, &redeem_ask("r4", now), "t5").unwrap();
    assert_eq!(ok.jti, unspent.jti);
    assert_eq!(ok.presentation.first_seen_ms, now);
    // ...and its own second spend is a replay too.
    match rail2.redeem(&unspent, &redeem_ask("r5", now), "t6") {
        Err(RailError::Replay { original }) => {
            assert_eq!(original.first_seen_ms, now);
        }
        other => panic!("second spend after restart not refused as Replay: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multi_use_budget_is_remembered_across_restarts() {
    let mut fx = fixture("budget");
    let dir = fx.dir.clone();
    let now = now_ms();
    let token = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, false, Some(2), "issue-budget", now),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    fx.rail.redeem(&token, &redeem_ask("u1", now), "t2").unwrap();

    // Restart once: one use remains, and it is spendable.
    let mut rail2 = restart(fx);
    rail2.redeem(&token, &redeem_ask("u2", now), "t3").unwrap();
    // The budget is now spent — in this process...
    match rail2.redeem(&token, &redeem_ask("u3", now), "t4") {
        Err(RailError::UseBudgetExhausted {
            max_uses: 2,
            redemptions: 2,
        }) => {}
        other => panic!("third redemption not refused on budget: {other:?}"),
    }

    // ...and after a SECOND restart, which rebuilds from
    // receipts written by two different processes, the spent
    // budget is still spent — refused on the count, by name.
    drop(rail2);
    let mut rail3 = open_rail(&dir);
    match rail3.redeem(&token, &redeem_ask("u4", now), "t5") {
        Err(RailError::UseBudgetExhausted {
            max_uses: 2,
            redemptions: 2,
        }) => {}
        other => panic!("budget not remembered after second restart: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rebuilt_state_is_exactly_the_receipt_chains() {
    let mut fx = fixture("audit");
    let dir = fx.dir.clone();
    let now = now_ms();
    let token = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, true, None, "issue-audit", now),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    fx.rail.redeem(&token, &redeem_ask("r1", now), "t2").unwrap();

    // The redemption receipt itself carries the rebuild
    // record: which token, which seal, at what instant.
    let envs = fx.rail.scope_receipts(HOME).unwrap();
    verify_chain_with(&KEY, &envs).unwrap();
    let redemption = envs
        .iter()
        .find(|e| {
            e["payload"]["kind"] == "rail_redemption"
                && e["payload"]["decision"] == "allow"
        })
        .expect("allow redemption receipt exists");
    let fp = redemption["payload"]["token_fingerprint"]
        .as_str()
        .expect("redemption receipt names the token fingerprint");
    assert_eq!(fp.len(), 64);
    let seal = redemption["payload"]["seal"]
        .as_str()
        .expect("redemption receipt names the seal");
    assert_eq!(seal.len(), 64);
    assert_eq!(redemption["payload"]["presentation_ms"].as_i64(), Some(now));
    // The issuance receipt carries the full token + bound.
    let issuance = envs
        .iter()
        .find(|e| {
            e["payload"]["kind"] == "rail_adjudication"
                && e["payload"]["decision"] == "allow"
        })
        .expect("allow adjudication receipt exists");
    assert_eq!(issuance["payload"]["token"]["jti"], token.jti.as_str());
    assert_eq!(
        issuance["payload"]["token_fingerprint"],
        fp
    );

    // Restart: the chains verify, and a fabricated token is
    // still unknown — the rebuild invents nothing.
    let mut rail2 = restart(fx);
    let envs2 = rail2.scope_receipts(HOME).unwrap();
    verify_chain_with(&KEY, &envs2).unwrap();
    let fabricated = RailToken {
        v: 1,
        sub: "mallory".to_string(),
        caps: TokenCaps {
            scopes: vec![TARGET.to_string()],
            layers: vec!["semantic".to_string()],
            max_state: "proven".to_string(),
            ops: vec!["read".to_string()],
        },
        iat: now,
        exp: now + 3_600_000,
        jti: "grant_never_issued".to_string(),
        single_use: false,
        aud: "memory-mcp".to_string(),
    };
    assert!(matches!(
        rail2.redeem(&fabricated, &redeem_ask("f1", now), "t3"),
        Err(RailError::UnknownToken)
    ));
    // And the spent token is a replay on the rebuilt state,
    // on a second restart as well (rebuild is idempotent).
    drop(rail2);
    let mut rail3 = open_rail(&dir);
    assert!(matches!(
        rail3.redeem(&token, &redeem_ask("r2", now), "t4"),
        Err(RailError::Replay { .. })
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
