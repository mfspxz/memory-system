//! Score rules-only and rules+head change detection on a
//! blind set, side by side, through the bleed-free protocol.
//! Usage:
//!
//!   cargo run -p mneme-head --example score_combined -- <set.json> <model.json>
//!
//! Aggregates only — no per-item output, per the blind-set
//! rules.

use mneme_bench::stats::fmt_rate;
use mneme_conflict::{ConflictConfig, ConflictEngine, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_head::protocol::{load, run_set, run_set_forced};
use mneme_head::TrainedHead;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: score_combined <set.json> <model.json>");
        std::process::exit(2);
    }
    let scenarios = load(&args[1]).expect("load set");
    let head: TrainedHead =
        serde_json::from_str(&std::fs::read_to_string(&args[2]).expect("read model"))
            .expect("parse model");
    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });
    let rules = run_set(&scenarios, &engine, None);
    println!("change detection on {}", args[1]);
    println!(
        "  rules-only : recall {}  precision {}  wrong retirements {}",
        fmt_rate(rules.correct, rules.truth_pairs),
        fmt_rate(rules.correct, rules.predicted),
        rules.wrong_retirements
    );
    // The shipped behavior: a default-disabled head changes
    // nothing. The opt-in row is printed alongside whenever
    // the head is disabled, so its measured record is visible
    // rather than buried.
    let combined = run_set(&scenarios, &engine, Some(&head));
    print_row("combined (as shipped)", &combined);
    if !head.default_enabled {
        let optin = run_set_forced(&scenarios, &engine, &head);
        print_row("combined (head opted in)", &optin);
    }
}

fn print_row(label: &str, s: &mneme_head::protocol::SetScore) {
    println!(
        "  {label} : recall {}  precision {}  wrong retirements {}",
        fmt_rate(s.correct, s.truth_pairs),
        fmt_rate(s.correct, s.predicted),
        s.wrong_retirements
    );
    println!(
        "  head: {} escalations decided — {} supersede ({} correct, {} wrong), {} coexist, {} abstain ({} guard refusals)",
        s.head_decisions,
        s.head_supersede,
        s.head_supersede_correct,
        s.head_supersede_wrong,
        s.head_coexist,
        s.head_abstain,
        s.head_guard_refusals
    );
    if s.reviews > 0 {
        println!(
            "  review: {} cases routed — {} supersede ({} correct, {} wrong), {} coexist, {} abstain",
            s.reviews,
            s.review_supersede,
            s.review_supersede_correct,
            s.review_supersede_wrong,
            s.review_coexist,
            s.review_abstain
        );
    }
    if s.head_decisions > 0 {
        println!(
            "  head speed: {:.1} µs per decided pair",
            s.head_time_ns as f64 / s.head_decisions as f64 / 1000.0
        );
    }
}
