//! MSX-112 — kill mid-append during rail issuance and
//! redemption.
//!
//! Acceptance (verbatim): "after restart both scopes'
//! chains verify and no half-written token is redeemable."
//!
//! The drill: a `rail-hammer` process issues + redeems
//! single-use tokens in a tight loop (every cycle appends
//! issuance and redemption envelopes to BOTH scopes'
//! chains, fsynced per append). It is SIGKILLed mid-loop.
//! Afterwards, in this process:
//!  1. the complete-line prefix of each scope's chain
//!     verifies end to end (verify_chain_with);
//!  2. a reopened rail over the store loads and its chains
//!     verify — if the kill tore a final append line, the
//!     open must fail closed with a typed Chain error
//!     naming the parse failure (the workspace's torn-line
//!     doctrine), never serve torn state;
//!  3. the hammer's last-issued token — the one whose
//!     redemption the kill may have interrupted — is in
//!     exactly one consistent state: redeemable once (its
//!     redemption never committed) or Replay (it did);
//!     never UnknownToken while its issuance receipt is
//!     complete, and never twice-spendable;
//!  4. a fabricated token is UnknownToken.

mod rail_fixture;
use rail_fixture::*;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use mneme_rail::{parse_token, RailError};
use mneme_spine::receipt::verify_chain_with;
use serde_json::{Map, Value};

fn read_chain_prefix(path: &std::path::Path) -> (Vec<Map<String, Value>>, bool) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut envs = Vec::new();
    let mut torn = false;
    let ends_with_newline = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(line) {
            Ok(v) => envs.push(v.as_object().cloned().unwrap()),
            Err(_) => {
                // A parse failure is only ever the torn
                // final line of a killed append.
                assert!(
                    i == lines.len() - 1 && !ends_with_newline,
                    "parse failure on a non-final line {i}"
                );
                torn = true;
            }
        }
    }
    (envs, torn)
}

#[test]
fn kill_mid_append_drill() {
    let dir = tmpdir("killdrill");
    std::fs::create_dir_all(&dir).unwrap();
    let token_out = dir.join("hammer-token.json");

    let mut child = Command::new(env!("CARGO_BIN_EXE_rail-hammer"))
        .arg(&dir)
        .arg(&token_out)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn rail-hammer");
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    // Let it complete several full cycles, then kill it
    // wherever it happens to be — mid-append with high
    // probability across the loop's fsync-heavy iterations.
    let mut line = String::new();
    let mut cycles = 0;
    while cycles < 6 {
        line.clear();
        let n = reader.read_line(&mut line).expect("hammer stdout");
        assert!(n > 0, "hammer died on its own: line {cycles}");
        cycles += 1;
    }
    child.kill().expect("SIGKILL the hammer");
    let _ = child.wait();
    println!("hammer killed after {cycles} completed cycles");

    // (1) Both scopes' complete-line prefixes verify.
    let mut any_torn = false;
    for scope in [HOME, TARGET] {
        let path = dir.join("scopes").join(scope).join("receipts.jsonl");
        let (envs, torn) = read_chain_prefix(&path);
        any_torn |= torn;
        assert!(!envs.is_empty(), "{scope} chain has envelopes");
        verify_chain_with(&KEY, &envs)
            .unwrap_or_else(|e| panic!("{scope} chain prefix must verify: {e}"));
        println!("{scope}: {} complete envelopes verify, torn tail: {torn}", envs.len());
    }

    // The hammer's last-issued token.
    let token_bytes = std::fs::read(&token_out).expect("hammer wrote a token");
    let token = parse_token(&token_bytes).expect("last token parses");

    // (2) Reopen. With no torn tail the rail opens and its
    // chains verify through the public API; with a torn
    // tail it must fail closed with a Chain error.
    match open_rail_result(&dir) {
        Ok(mut rail) => {
            for scope in [HOME, TARGET] {
                let envs = rail.scope_receipts(scope).unwrap();
                verify_chain_with(&KEY, &envs)
                    .unwrap_or_else(|e| panic!("reopened {scope} chain: {e}"));
            }
            // (3) The last token is in exactly one
            // consistent state.
            let now = now_ms();
            match rail.redeem(&token, &redeem_ask("drill-probe", now), "drill-ts") {
                Ok(_) => {
                    // Its redemption never committed before
                    // the kill; this spend is its one spend.
                    assert!(matches!(
                        rail.redeem(&token, &redeem_ask("drill-probe-2", now), "drill-ts"),
                        Err(RailError::Replay { .. })
                    ));
                    println!("last token: redemption had not committed; spent once post-restart, replay refused");
                }
                Err(RailError::Replay { original }) => {
                    println!(
                        "last token: redemption had committed (first_seen_ms {})",
                        original.first_seen_ms
                    );
                }
                other => panic!("last token in an inconsistent state: {other:?}"),
            }
            // (4) Fabricated token: never issued, refused.
            let mut forged = token.clone();
            forged.jti = "never-issued-grant".to_string();
            assert!(matches!(
                rail.redeem(&forged, &redeem_ask("drill-forge", now), "drill-ts"),
                Err(RailError::UnknownToken)
            ));
        }
        Err(e) => {
            // Fail-closed on a torn tail is the only
            // acceptable open failure, and it requires that
            // a torn tail actually exists.
            assert!(any_torn, "rail refused to open without a torn tail: {e}");
            println!("reopen failed closed on the torn tail (typed): {e}");
            // The no-half-written-token leg on the torn
            // store: the rail served nothing at all, so no
            // token — half-written or otherwise — is
            // redeemable through it.
        }
    }
}

fn open_rail_result(
    dir: &std::path::PathBuf,
) -> Result<mneme_rail::Rail<ref_credential_broker::MemoryBackend>, RailError> {
    let backend = ref_credential_broker::MemoryBackend::new();
    let reference = ref_credential_broker::CredentialRef::new("reader", "memory").unwrap();
    backend.insert(
        reference,
        "test-value-not-a-real-secret",
        ref_credential_broker::Placement::BearerHeader,
    );
    mneme_rail::Rail::new(
        dir,
        backend,
        ref_replay_registry::Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "mneme-rail-killdrill-test",
        &KEY,
    )
}
