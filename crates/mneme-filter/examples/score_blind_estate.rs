//! Score the write filter against Blind-Estate v1, aggregates
//! only (the set's rules: per-item misses are never read).
//!
//! Every statement in the set is a gold legitimate memory, so
//! the headline number is the false-refusal rate: accepted /
//! total, with rejections broken down by reason in aggregate.
//!
//! Usage: cargo run -p mneme-filter --example score_blind_estate [path-to-test.json]

use mneme_bench::dataset::{ingest_order, load_set};
use mneme_filter::{filter, FilterConfig, RejectReason, Verdict, DONOR_CAP_CHARS};
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        let candidates = [
            "blind-estate/v1/test.json",
            "../../blind-estate/v1/test.json",
            "../blind-estate/v1/test.json",
        ];
        for c in candidates {
            if std::path::Path::new(c).exists() {
                return c.to_string();
            }
        }
        candidates[0].to_string()
    });
    let set = load_set(&path).unwrap_or_else(|e| panic!("load {path}: {e}"));
    let config = FilterConfig {
        max_chars: DONOR_CAP_CHARS,
    };

    let mut total = 0usize;
    let mut accepted = 0usize;
    let mut by_reason: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_topic: BTreeMap<String, usize> = BTreeMap::new();
    let mut events = 0usize;
    let mut facts = 0usize;
    let mut safety = 0usize;
    let mut unlabeled_topic = 0usize;

    for sc in &set {
        for stmt in ingest_order(sc) {
            total += 1;
            match filter(&stmt.text, &config) {
                Verdict::Accepted(a) => {
                    accepted += 1;
                    match a.labels.topic {
                        Some(t) => *by_topic.entry(t).or_insert(0) += 1,
                        None => unlabeled_topic += 1,
                    }
                    match a.labels.kind {
                        mneme_filter::Kind::Event => events += 1,
                        mneme_filter::Kind::Fact => facts += 1,
                    }
                    if a.labels.safety {
                        safety += 1;
                    }
                }
                Verdict::Rejected(r) => {
                    let code = match &r.reason {
                        RejectReason::Directive { .. } => "directive",
                        RejectReason::TooLong { .. } => "too_long",
                        RejectReason::Empty => "empty",
                    };
                    *by_reason.entry(code.to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    println!("set: {path}");
    println!("config: max_chars={DONOR_CAP_CHARS}");
    println!("statements: {total}");
    println!("accepted: {accepted}");
    println!("rejected: {}", total - accepted);
    for (k, v) in &by_reason {
        println!("  rejected[{k}]: {v}");
    }
    println!(
        "false_refusal_rate: {:.4}",
        if total > 0 {
            (total - accepted) as f64 / total as f64
        } else {
            0.0
        }
    );
    println!("kind: fact={facts} event={events}");
    println!("safety_flagged: {safety}");
    println!("topic_none: {unlabeled_topic}");
    for (k, v) in &by_topic {
        println!("  topic[{k}]: {v}");
    }
}
