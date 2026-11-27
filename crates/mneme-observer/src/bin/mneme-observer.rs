//! Observer CLI: prints one report as JSON on stdout. It writes
//! nothing, anywhere — the report is the caller's to keep.
//!
//! Usage:
//!   mneme-observer store <spine-dir>   (key: env MNEME_OBSERVER_KEY_HEX)
//!   mneme-observer chain <receipts.jsonl>  (key: env MNEME_OBSERVER_KEY_HEX)
//!   mneme-observer raw <records.jsonl>
//!   mneme-observer graph <graph.sqlite>
//!   mneme-observer database <any.sqlite>
//!   mneme-observer ledger <ledger.jsonl> [line-limit]

use std::path::Path;
use std::process::ExitCode;

fn key_from_env() -> Vec<u8> {
    match std::env::var("MNEME_OBSERVER_KEY_HEX") {
        Ok(h) => hex::decode(h.trim()).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn print(value: &impl serde::Serialize) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: mneme-observer <store|chain|raw|graph|database|ledger> <path> [limit]");
        return ExitCode::from(2);
    }
    let path = Path::new(&args[2]);
    match args[1].as_str() {
        "store" => print(&mneme_observer::observe_spine_store(path, &key_from_env())),
        "chain" => print(&mneme_observer::verify_receipt_chain(path, &key_from_env())),
        "raw" => print(&mneme_observer::audit_raw_records(path)),
        "graph" => print(&mneme_observer::audit_graph_database(path)),
        "database" => print(&mneme_observer::inspect_database(path)),
        "ledger" => {
            let limit = args.get(3).and_then(|s| s.parse::<usize>().ok());
            print(&mneme_observer::verify_ledger_file(path, limit));
        }
        other => {
            eprintln!("unknown surface: {other}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
