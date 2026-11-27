//! MSX-111 — rail token redemption at TTL boundaries.
//!
//! Acceptance (verbatim): "boundary verdicts match the
//! token contract at all three points."
//!
//! The contract (TOKEN-CONTRACT-v1 as implemented by
//! mneme-rail's redeem): a token is live on the closed
//! interval [iat, exp] — redemption refuses when
//! `now_ms > exp` (RailError::BoundViolation, bound "ttl",
//! from the expiry check in `redeem`). So for a token with
//! ttl T issued at `iat` (exp = iat + T):
//!   now = exp - 1  → redeems
//!   now = exp      → redeems (the boundary instant is live)
//!   now = exp + 1  → refused, bound "ttl"
//! Each point gets a fresh token (distinct grants — a
//! single-use seal is on the jti) so verdicts never
//! interfere.

mod rail_fixture;
use rail_fixture::*;

use mneme_rail::RailError;

const TTL: i64 = 60_000;

fn fresh_token(fx: &mut Fixture, tag: &str, iat: i64) -> mneme_rail::RailToken {
    // A new grant per token: single-use seals key on jti.
    let reference = ref_credential_broker::CredentialRef::new("reader", "memory").unwrap();
    let grant = fx
        .rail
        .gate_mut()
        .issue_grant(
            "target-scope-owner",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            mneme_gate::GrantScope {
                scopes: vec![TARGET.to_string()],
                layers: vec!["semantic".to_string()],
                ops: vec!["read".to_string(), "promote".to_string()],
                max_state: "proven".to_string(),
            },
        )
        .unwrap()
        .id;
    fx.rail
        .adjudicate(
            &cross_request(&grant, true, None, tag, iat, TTL),
            &policy_target(),
            "ttl-ts",
        )
        .unwrap()
        .token
}

#[test]
fn ttl_boundary_verdicts_match_the_contract() {
    let mut fx = fixture("ttl");
    let iat = 1_700_000_000_000i64;
    let exp = iat + TTL;

    // exp - 1: live.
    let t1 = fresh_token(&mut fx, "ttl-minus", iat);
    assert_eq!(t1.exp, exp);
    fx.rail
        .redeem(&t1, &redeem_ask("ttl-r1", exp - 1), "ttl-ts")
        .expect("exp-1 must redeem");

    // exp: live — the boundary instant itself.
    let t2 = fresh_token(&mut fx, "ttl-exact", iat);
    fx.rail
        .redeem(&t2, &redeem_ask("ttl-r2", exp), "ttl-ts")
        .expect("exp must redeem (closed interval)");

    // exp + 1: refused, and the refusal names the ttl bound.
    let t3 = fresh_token(&mut fx, "ttl-plus", iat);
    match fx.rail.redeem(&t3, &redeem_ask("ttl-r3", exp + 1), "ttl-ts") {
        Err(RailError::BoundViolation { bound, .. }) => assert_eq!(bound, "ttl"),
        other => panic!("exp+1 must be a ttl BoundViolation, got {other:?}"),
    }

    // The refused token is not consumed by its refusal: it
    // still redeems at a live instant afterwards.
    fx.rail
        .redeem(&t3, &redeem_ask("ttl-r4", exp - 1), "ttl-ts")
        .expect("a ttl refusal must not spend the token");
}
