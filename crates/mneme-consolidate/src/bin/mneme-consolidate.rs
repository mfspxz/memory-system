//! mneme-consolidate — the WO-M14 consolidation surface.
//!
//! Two modes, both event-shaped:
//!
//! * `pass` — run one consolidation pass now. This is the
//!   caller-invoked core: session close, an eventd hook, or an
//!   operator runs it when new receipts exist.
//! * `watch` — sit on the spine's `receipts.jsonl`: the loop
//!   polls the file's byte length (the detection mechanism)
//!   and runs a pass **only when the file has grown** — the
//!   append is the event, exactly the eventd shape. No pass
//!   ever runs because time passed; the poll interval is a
//!   caller knob in the config, and an unchanged file means
//!   an unchanged system, forever.
//!
//! Config is a JSON file (all policy is caller data):
//! `{ consolidation_dir, key, spine_dir, spine_key,
//!    verifier_dir?, verifier_key?, lessons_dir?,
//!    slot_change_threshold, poll_ms?, actor? }`
//! Keys are taken as the config string's bytes (the envelope
//! HMAC accepts any key length); production callers keep the
//! config file at 0600 like every other key-bearing file in
//! the estate.

use mneme_consolidate::{spine_receipts_len, ConsolidateConfig, Consolidator};
use mneme_spine::Spine;
use mneme_verify::VerificationLog;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn run_one(cfg: &Value) -> Result<String, String> {
    let actor = cfg["actor"].as_str().unwrap_or("mneme-consolidate");
    let spine_dir = PathBuf::from(cfg["spine_dir"].as_str().ok_or("config: spine_dir")?);
    let mut spine = Spine::open(
        &spine_dir,
        actor,
        cfg["spine_key"].as_str().ok_or("config: spine_key")?.as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let verifier = match cfg["verifier_dir"].as_str() {
        Some(d) => Some(
            VerificationLog::open(
                &PathBuf::from(d),
                actor,
                cfg["verifier_key"].as_str().ok_or("config: verifier_key")?.as_bytes(),
            )
            .map_err(|e| e.to_string())?,
        ),
        None => None,
    };
    let lessons_dir = cfg["lessons_dir"].as_str().map(PathBuf::from);
    let mut consolidator = Consolidator::open(
        &PathBuf::from(cfg["consolidation_dir"].as_str().ok_or("config: consolidation_dir")?),
        actor,
        cfg["key"].as_str().ok_or("config: key")?.as_bytes(),
        ConsolidateConfig {
            slot_change_threshold: cfg["slot_change_threshold"].as_u64().unwrap_or(3) as usize,
        },
    )
    .map_err(|e| e.to_string())?;
    let ms = now_ms();
    let report = consolidator
        .run_pass(
            &mut spine,
            verifier.as_ref(),
            lessons_dir.as_deref(),
            ms,
            &ms.to_string(),
        )
        .map_err(|e| e.to_string())?;
    serde_json::to_string(&serde_json::json!({
        "from": {"spine": report.from.spine, "verifier": report.from.verifier, "outcomes": report.from.outcomes},
        "to": {"spine": report.to.spine, "verifier": report.to.verifier, "outcomes": report.to.outcomes},
        "contestation_links": report.contestation_links,
        "duplicate_links": report.duplicate_links,
        "lesson_candidates": report.lesson_candidates,
        "recheck_requests": report.recheck_requests,
        "skipped": report.skipped,
    }))
    .map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (mode, config_path) = match (args.get(1), args.get(2)) {
        (Some(m), Some(c)) if m == "pass" || m == "watch" => (m.clone(), c.clone()),
        _ => {
            eprintln!("usage: mneme-consolidate <pass|watch> <config.json>");
            std::process::exit(2);
        }
    };
    let cfg_text = std::fs::read_to_string(&config_path)
        .unwrap_or_else(|e| panic!("read config {config_path}: {e}"));
    let cfg: Value = serde_json::from_str(&cfg_text).expect("config is valid JSON");

    if mode == "pass" {
        match run_one(&cfg) {
            Ok(line) => println!("{line}"),
            Err(e) => {
                eprintln!("pass failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    // watch: a pass runs only on receipts-file growth.
    let spine_dir = PathBuf::from(cfg["spine_dir"].as_str().unwrap_or_default());
    let poll_ms = cfg["poll_ms"].as_u64().unwrap_or(1_000);
    let mut last = spine_receipts_len(&spine_dir);
    println!("watching {} ({} bytes at start)", spine_dir.display(), last);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(poll_ms));
        let cur = spine_receipts_len(&spine_dir);
        if cur != last {
            last = cur;
            match run_one(&cfg) {
                Ok(line) => println!("receipts grew to {cur} bytes; pass: {line}"),
                Err(e) => eprintln!("pass failed after growth to {cur} bytes: {e}"),
            }
        }
    }
}
