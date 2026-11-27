//! WO-M04C cache warmer: populate the NIM encoder's
//! on-disk vector cache for a bench set, in batches.
//!
//! The bench protocol ingests one statement at a time and
//! asks one question at a time; driving the encoder
//! per-call from the scored run would mean hundreds of
//! single-text requests. The estate's embedding path has
//! always been a batch drain (see `nv_embed.py`), so the
//! fetch happens here instead: every distinct statement
//! text in the set is embedded as `passage`, every
//! distinct question text as `query`, in batches of 32 at
//! the encoder's paced rate, and every fetched vector is
//! cached under the memory-system store keyed by
//! sha256(input_type ‖ text) + encoder tag. The scored
//! runs (`--system hybrid-nim`) then read those vectors
//! through the index — live mode fetches only on a miss,
//! cache-only mode never touches the network.
//!
//! Usage:
//!   cargo run -j 1 --offline -p mneme-bench --example warm_nim_cache -- <set.json>
//!
//! This tool scores nothing and reads no gold labels; it
//! touches only statement/question TEXTS, the same texts
//! the scored run itself would embed.

use mneme_bench::dataset::load_set;
use mneme_index::encoder::{Encoder, NimConfig, NimEncoder, NimMode, NIM_ENDPOINT, NIM_MODEL};
use std::collections::HashSet;
use std::process::ExitCode;

fn main() -> ExitCode {
    let set = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: warm_nim_cache <set.json>");
            return ExitCode::FAILURE;
        }
    };
    let scenarios = match load_set(&set) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("load set: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut passages: Vec<String> = Vec::new();
    let mut queries: Vec<String> = Vec::new();
    let mut seen_p: HashSet<String> = HashSet::new();
    let mut seen_q: HashSet<String> = HashSet::new();
    for sc in &scenarios {
        for st in &sc.statements {
            if seen_p.insert(st.text.clone()) {
                passages.push(st.text.clone());
            }
        }
        for q in &sc.questions {
            if seen_q.insert(q.text.clone()) {
                queries.push(q.text.clone());
            }
        }
    }
    println!(
        "set {set}: {} distinct statement texts, {} distinct question texts",
        passages.len(),
        queries.len()
    );
    let cache_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("store")
        .join("embedding-cache");
    let encoder = NimEncoder::new(NimConfig {
        endpoint: NIM_ENDPOINT.to_string(),
        model: NIM_MODEL.to_string(),
        cache_dir,
        batch_size: 32,
        min_request_interval_ms: 7_000,
        mode: NimMode::Live,
    });
    for (kind, texts) in [
        (mneme_index::encoder::EmbedKind::Passage, &passages),
        (mneme_index::encoder::EmbedKind::Query, &queries),
    ] {
        let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
        match encoder.embed_batch(&refs, kind) {
            Ok(v) => println!("{}: {} vectors ready", kind.as_str(), v.len()),
            Err(e) => {
                eprintln!("{}: FAILED: {e}", kind.as_str());
                return ExitCode::FAILURE;
            }
        }
    }
    let stats = encoder.stats();
    println!(
        "encoder stats: requests={} fetched={} cache_hits={} rejected_422={} retries={}",
        stats.requests, stats.fetched, stats.cache_hits, stats.rejected_422, stats.retries
    );
    ExitCode::SUCCESS
}
