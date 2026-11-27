//! rail-rebuild-bench — MSX-107 / MSX-108 measurement tool.
//!
//! Modes:
//!   gen <root> <n>        write two scope chains of n
//!                         issuance envelopes each (valid
//!                         hash chains, real token payloads,
//!                         built with mneme-spine's own
//!                         envelope sealing) into <root>.
//!   open <root>           time Rail::new (chain load +
//!                         verify + replay rebuild); print
//!                         the wall time in milliseconds.
//!   checkpoint <root>     open, write a rail_checkpoint,
//!                         print the checkpoint id.
//!
//! The generated envelopes are byte-shaped like the rail's
//! own issuance receipts (kind rail_adjudication / decision
//! allow / full token / fingerprint / adjudication id), so
//! the rebuild measured is the rebuild production chains
//! would pay.

use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use mneme_rail::{Rail, RailToken, TokenCaps};
use mneme_spine::receipt::{self, GENESIS};
use ref_credential_broker::MemoryBackend;
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x11; 32];

fn gen(root: &PathBuf, n: usize) {
    let mut prevs: Vec<String> = vec![GENESIS.to_string(), GENESIS.to_string()];
    let scopes = ["scope-alpha", "scope-beta"];
    let mut writers: Vec<BufWriter<std::fs::File>> = Vec::new();
    for scope in scopes {
        let dir = root.join("scopes").join(scope);
        std::fs::create_dir_all(&dir).unwrap();
        let f = std::fs::File::create(dir.join("receipts.jsonl")).unwrap();
        writers.push(BufWriter::new(f));
    }
    for i in 0..n {
        let token = RailToken {
            v: 1,
            sub: "agent-bench".to_string(),
            caps: TokenCaps {
                scopes: vec!["scope-beta".to_string()],
                layers: vec!["semantic".to_string()],
                max_state: "claimed".to_string(),
                ops: vec!["read".to_string()],
            },
            iat: 1_700_000_000_000,
            exp: 1_700_003_600_000,
            jti: format!("bench-grant-{i}"),
            single_use: true,
            aud: "memory-mcp".to_string(),
        };
        let bytes = serde_json::to_vec(&token).unwrap();
        let fingerprint = hex::encode(Sha256::digest(&bytes));
        let adj_id = format!("bench-adjudication-{i}");
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_adjudication".into()));
        payload.insert("decision".into(), Value::String("allow".into()));
        payload.insert("op".into(), Value::String("read".into()));
        payload.insert("grant_handle".into(), Value::String(format!("bench-grant-{i}")));
        payload.insert("jti".into(), Value::String(format!("bench-grant-{i}")));
        payload.insert("gate_trace_sha256".into(), Value::String("0".repeat(64)));
        payload.insert("token_fingerprint".into(), Value::String(fingerprint));
        payload.insert("token".into(), serde_json::to_value(&token).unwrap());
        payload.insert("max_uses".into(), Value::Null);
        payload.insert("adjudication_id".into(), Value::String(adj_id.clone()));
        payload.insert("home_scope".into(), Value::String("scope-alpha".into()));
        payload.insert("target_scope".into(), Value::String("scope-beta".into()));
        for (w, prev) in writers.iter_mut().zip(prevs.iter_mut()) {
            let env = receipt::wrap_with(
                &KEY,
                "rail-rebuild-bench",
                &adj_id,
                "authorized",
                payload.clone(),
                prev,
                "bench-ts",
            )
            .unwrap();
            *prev = env
                .get("seal")
                .and_then(|v| v.as_str())
                .unwrap()
                .to_string();
            writeln!(w, "{}", Value::Object(env)).unwrap();
        }
    }
    for w in &mut writers {
        w.flush().unwrap();
    }
    println!("generated {n} envelopes per scope chain under {}", root.display());
}

fn open_rail(root: &PathBuf) -> Rail<MemoryBackend> {
    Rail::new(
        root,
        MemoryBackend::new(),
        Retention::new(Some(600_000), Some(10_000)).unwrap(),
        "rail-rebuild-bench",
        &KEY,
    )
    .expect("rail open")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("gen") if args.len() == 3 => {
            gen(&PathBuf::from(&args[1]), args[2].parse().expect("n"));
        }
        Some("open") if args.len() == 2 => {
            let root = PathBuf::from(&args[1]);
            let t = Instant::now();
            let _rail = open_rail(&root);
            println!("rebuild_ms {}", t.elapsed().as_millis());
        }
        Some("checkpoint") if args.len() == 2 => {
            let root = PathBuf::from(&args[1]);
            let mut rail = open_rail(&root);
            let id = rail.write_checkpoint("bench-ts").expect("checkpoint");
            println!("checkpoint_id {id}");
        }
        _ => {
            eprintln!("usage: rail-rebuild-bench gen <root> <n> | open <root> | checkpoint <root>");
            std::process::exit(2);
        }
    }
}
