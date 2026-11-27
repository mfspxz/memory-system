//! MSX-110 — race two processes redeeming one single-use
//! rail token.
//!
//! Acceptance (verbatim): "exactly 1 success and 1 Replay
//! refusal carrying the original record."
//!
//! A single-use token is issued in this process, serialized
//! to disk, and two `rail-redeem-once` processes are spawned
//! concurrently against the same rail store. Each opens
//! the rail (rebuild), then redeems under the cross-process
//! writer lock with a state reload — so exactly one wins.
//! The loser's Replay must carry the winner's original
//! record: same first_seen_ms, and presentations counted.

mod rail_fixture;
use rail_fixture::*;

use std::process::Command;

#[test]
fn two_processes_one_single_use_token_exactly_one_success() {
    let mut fx = fixture("race");
    let dir = fx.dir.clone();
    let now = now_ms();
    let token = fx
        .rail
        .adjudicate(
            &cross_request(&fx.cross_a, true, None, "race-issue", now, 3_600_000),
            &policy_target(),
            "race-ts",
        )
        .unwrap()
        .token;
    drop(fx);

    let token_path = dir.join("race-token.json");
    std::fs::write(&token_path, serde_json::to_vec(&token).unwrap()).unwrap();

    let bin = env!("CARGO_BIN_EXE_rail-redeem-once");
    let mut children = Vec::new();
    for i in 0..2 {
        let out = dir.join(format!("race-out-{i}.txt"));
        let child = Command::new(bin)
            .arg(&dir)
            .arg(&token_path)
            .arg(now.to_string())
            .arg(format!("race-nonce-{i}"))
            .arg(&out)
            .spawn()
            .expect("spawn rail-redeem-once");
        children.push((child, out));
    }
    let mut verdicts: Vec<String> = Vec::new();
    for (mut child, out) in children {
        let status = child.wait().expect("wait for racer");
        assert!(status.success(), "racer exited {status}");
        verdicts.push(std::fs::read_to_string(&out).unwrap().trim().to_string());
    }
    println!("race verdicts: {verdicts:?}");

    let oks: Vec<&String> = verdicts.iter().filter(|v| v.starts_with("OK ")).collect();
    let replays: Vec<&String> =
        verdicts.iter().filter(|v| v.starts_with("REPLAY ")).collect();
    assert_eq!(oks.len(), 1, "exactly one success: {verdicts:?}");
    assert_eq!(replays.len(), 1, "exactly one Replay refusal: {verdicts:?}");

    // The Replay carries the original record: its
    // first_seen_ms is the winner's presentation instant.
    let ok_parts: Vec<&str> = oks[0].split_whitespace().collect();
    let replay_parts: Vec<&str> = replays[0].split_whitespace().collect();
    assert_eq!(ok_parts[1], replay_parts[1], "same first_seen_ms");
    assert_eq!(ok_parts[1], now.to_string());
    // The loser's presentation is counted on the record.
    let presentations: u64 = replay_parts[2].parse().unwrap();
    assert_eq!(presentations, 2);
}
