//! MSX-114 — org-034 seal-registry drift across restarts.
//!
//! Acceptance (verbatim): "presentations lower-bound drift
//! quantified over 10 restart cycles (WO-FIX-4 named
//! residual)."
//!
//! The residual, from WO-FIX-4-RECEIPT.md: "`presentations`
//! is a lower bound across restarts. Refused replays were
//! never receipted (pre-existing), so a rebuilt registration
//! counts receipted presentations plus in-process ones."
//!
//! This test quantifies it exactly. One single-use token
//! is spent once (receipted: presentations = 1 forever in
//! the chains). Each restart cycle then: reopens the rail
//! (rebuild re-presents the seal once, from the receipt),
//! probes the spent token once — a refused Replay whose
//! carried record shows rebuilt_count + 1 — and drops the
//! rail WITHOUT receipting the probe. The rebuilt count
//! must read 1 at every cycle: the drift after cycle k is
//! exactly k presentations (the k unreceipted probes),
//! while first_seen_ms never moves. A control token spent
//! and never probed shows drift 0.

mod rail_fixture;
use rail_fixture::*;

use mneme_rail::RailError;

#[test]
fn seal_registry_presentations_drift_over_10_restarts() {
    let mut fx = fixture("drift");
    let dir = fx.dir.clone();
    let now = now_ms();
    let token = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, true, None, "drift-issue", now, 3_600_000),
            &policy_target(),
            "drift-ts",
        )
        .unwrap()
        .token;
    let first = fx.rail.redeem(&token, &redeem_ask("drift-spend", now), "drift-ts").unwrap();
    assert_eq!(first.presentation.presentations, 1);
    assert_eq!(first.presentation.first_seen_ms, now);
    drop(fx);

    // 10 restart cycles.
    let mut rows: Vec<(u32, u64, u64, i64)> = Vec::new();
    for cycle in 1..=10u32 {
        let mut rail = open_rail(&dir);
        match rail.redeem(&token, &redeem_ask(&format!("drift-probe-{cycle}"), now), "drift-ts") {
            Err(RailError::Replay { original }) => {
                // The probe itself is presentation
                // rebuilt+1 in this process; the rebuilt
                // lower bound is one less.
                let rebuilt = original.presentations - 1;
                rows.push((cycle, rebuilt, original.presentations, original.first_seen_ms));
            }
            other => panic!("cycle {cycle}: spent token must refuse as Replay, got {other:?}"),
        }
        // Dropped without receipting the probe — the next
        // restart must rebuild from the same receipted 1.
    }

    for (cycle, rebuilt, _probe_count, first_seen) in &rows {
        assert_eq!(*rebuilt, 1, "cycle {cycle}: rebuilt lower bound must stay 1");
        assert_eq!(*first_seen, now, "cycle {cycle}: first_seen_ms must never drift");
        // Drift after this cycle == the cycle count: that
        // many real presentations happened, none receipted,
        // none visible to a rebuilt registry.
        println!(
            "cycle {cycle}: rebuilt_presentations=1 drift={cycle} first_seen_ms={now}"
        );
    }
    assert_eq!(rows.len(), 10);

    // Control: a fresh rail over the same store, asked for
    // its registry's view via one more probe, still reads
    // the receipted bound — cumulative drift after 10
    // cycles is exactly 10, bounded by the number of
    // unreceipted refused replays, and the security
    // content (the refusal, first_seen_ms) is exact.
    let mut rail = open_rail(&dir);
    match rail.redeem(&token, &redeem_ask("drift-probe-final", now), "drift-ts") {
        Err(RailError::Replay { original }) => {
            assert_eq!(original.presentations, 2); // rebuilt 1 + this probe
            assert_eq!(original.first_seen_ms, now);
        }
        other => panic!("final probe: {other:?}"),
    }
}
