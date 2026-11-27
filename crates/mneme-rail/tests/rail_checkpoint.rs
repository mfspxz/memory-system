//! MSX-108 — chain checkpoint receipts.
//!
//! Acceptance (verbatim): "replay-after-restart test passes
//! with a checkpoint mid-chain; rebuild time drops against
//! the benchmark baseline."
//!
//! This file proves the functional half: a checkpoint is
//! written mid-chain (after some issuances and a spend),
//! more activity follows it, and a restart rebuild seeded
//! from the checkpoint reproduces exactly the state the
//! pre-restart rail held — spent token still Replay,
//! unspent token still redeemable exactly once, multi-use
//! budget intact. The timing half is measured by the
//! rail-rebuild-bench runs recorded in MSX-108-REPORT.md.

mod rail_fixture;
use rail_fixture::*;

use mneme_rail::RailError;

#[test]
fn replay_after_restart_with_checkpoint_mid_chain() {
    let mut fx = fixture("checkpoint");
    let dir = fx.dir.clone();
    let now = now_ms();

    // Pre-checkpoint activity: two single-use tokens (one
    // spent), one multi-use token with budget 2 (one spent).
    let spent = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, true, None, "cp-issue-spent", now, 3_600_000),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    let unspent = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_b, true, None, "cp-issue-unspent", now, 3_600_000),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    fx.rail.redeem(&spent, &redeem_ask("cp-r1", now), "t2").unwrap();

    let cross_c = {
        let reference =
            ref_credential_broker::CredentialRef::new("reader", "memory").unwrap();
        fx.rail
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
            .id
    };
    let multi = fx
        .rail
        .adjudicate(
            &cross_request(&cross_c, false, Some(2), "cp-issue-multi", now, 3_600_000),
            &policy_target(),
            "t1",
        )
        .unwrap()
        .token;
    fx.rail.redeem(&multi, &redeem_ask("cp-m1", now), "t2").unwrap();

    // The checkpoint lands MID-CHAIN.
    let checkpoint_id = fx.rail.write_checkpoint("t3").unwrap();
    assert_eq!(checkpoint_id.len(), 64);

    // Post-checkpoint activity: the multi-use budget's
    // second (last) use is spent after the checkpoint.
    fx.rail.redeem(&multi, &redeem_ask("cp-m2", now), "t4").unwrap();

    // Restart: rebuild must seed from the checkpoint and
    // apply only the suffix — and land on identical state.
    drop(fx);
    let mut rail2 = open_rail(&dir);

    // Spent-before-checkpoint: still a Replay carrying the
    // original record (seal state crossed the checkpoint).
    match rail2.redeem(&spent, &redeem_ask("cp-r2", now), "t5") {
        Err(RailError::Replay { original }) => {
            assert_eq!(original.first_seen_ms, now);
        }
        other => panic!("spent token after checkpointed restart: {other:?}"),
    }
    // Budget spent across the checkpoint boundary: the
    // pre-checkpoint use and the post-checkpoint use both
    // count — a third is refused by the budget, by name.
    match rail2.redeem(&multi, &redeem_ask("cp-m3", now), "t6") {
        Err(RailError::UseBudgetExhausted { max_uses, redemptions }) => {
            assert_eq!(max_uses, 2);
            assert_eq!(redemptions, 2);
        }
        other => panic!("multi-use budget after checkpointed restart: {other:?}"),
    }
    // Unspent token: still redeemable exactly once.
    rail2.redeem(&unspent, &redeem_ask("cp-r3", now), "t7").unwrap();
    assert!(matches!(
        rail2.redeem(&unspent, &redeem_ask("cp-r4", now), "t8"),
        Err(RailError::Replay { .. })
    ));

    // A second checkpoint after all of this, then another
    // restart: the newest checkpoint wins and state holds.
    rail2.write_checkpoint("t9").unwrap();
    drop(rail2);
    let mut rail3 = open_rail(&dir);
    assert!(matches!(
        rail3.redeem(&unspent, &redeem_ask("cp-r5", now), "t10"),
        Err(RailError::Replay { .. })
    ));
}
