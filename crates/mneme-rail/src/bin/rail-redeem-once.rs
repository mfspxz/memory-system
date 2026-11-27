//! rail-redeem-once — one redemption attempt against a rail
//! store, as its own process (MSX-110 race harness helper).
//!
//! Usage: rail-redeem-once <root> <token.json> <now_ms> <nonce> <out-file>
//!
//! Opens the rail over <root> (rebuilding from the chains),
//! reads the token from <token.json>, attempts one
//! redemption of the standard test ask (scope-beta /
//! semantic / claimed / read / memory-mcp), and writes
//! exactly one verdict line to <out-file>:
//!   OK <first_seen_ms> <presentations>
//!   REPLAY <first_seen_ms> <presentations>
//!   ERR <error display>
//! The process exit code is 0 whenever the verdict line was
//! written; the verdict is the file's content.

use std::path::PathBuf;

use mneme_rail::{parse_token, Rail, RailError, RedeemAsk};
use ref_credential_broker::MemoryBackend;
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x11; 32];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 5 {
        eprintln!("usage: rail-redeem-once <root> <token.json> <now_ms> <nonce> <out-file>");
        std::process::exit(2);
    }
    let root = PathBuf::from(&args[0]);
    let now_ms: i64 = args[2].parse().expect("now_ms");
    let nonce = args[3].clone();
    let out_file = PathBuf::from(&args[4]);

    let verdict = run(&root, &args[1], now_ms, &nonce);
    std::fs::write(&out_file, format!("{verdict}\n")).expect("write verdict");
}

fn run(root: &PathBuf, token_path: &str, now_ms: i64, nonce: &str) -> String {
    let bytes = match std::fs::read(token_path) {
        Ok(b) => b,
        Err(e) => return format!("ERR read token: {e}"),
    };
    let token = match parse_token(&bytes) {
        Ok(t) => t,
        Err(e) => return format!("ERR {e}"),
    };
    let backend = MemoryBackend::new();
    let mut rail = match Rail::new(
        root,
        backend,
        Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "rail-redeem-once",
        &KEY,
    ) {
        Ok(r) => r,
        Err(e) => return format!("ERR open: {e}"),
    };
    let ask = RedeemAsk {
        scope: "scope-beta".to_string(),
        layer: "semantic".to_string(),
        state: "claimed".to_string(),
        op: "read".to_string(),
        aud: "memory-mcp".to_string(),
        nonce: nonce.to_string(),
        now_ms,
    };
    match rail.redeem(&token, &ask, "race-ts") {
        Ok(r) => format!(
            "OK {} {}",
            r.presentation.first_seen_ms, r.presentation.presentations
        ),
        Err(RailError::Replay { original }) => {
            format!("REPLAY {} {}", original.first_seen_ms, original.presentations)
        }
        Err(e) => format!("ERR {e}"),
    }
}
