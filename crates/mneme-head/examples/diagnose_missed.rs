//! WO-M09B diagnostic: where do missed gold change pairs die
//! in the rules protocol on a blind set? Runs the bleed-free
//! protocol rules-only and classifies every gold pair's fate
//! at ingest time (caught by rules / escalated / coexist by
//! rule / refused / not a candidate / old not a head), plus
//! the change-shape predicate tallies over Coexist decisions
//! — the population a head review channel would see.
//! Aggregates only, per the blind-set rules.
//!
//! Usage: cargo run -p mneme-head --example diagnose_missed -- <set.json>
//!
//! Drafted by DeepSeek (pin deepseek/deepseek-chat, served
//! deepseek-flash) under a fixed API spec; verified line by
//! line and compiled/run by the WO-M09B lane.

use std::collections::BTreeMap;
use std::env;
use std::process::exit;

use mneme_bench::dataset::{ingest_order, truth_pairs, Scenario};
use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, FactView, PairDecision, DONOR_CONFLICT_FLOOR,
    DONOR_DUPLICATE_JACCARD,
};
use mneme_head::protocol::{load, view_of};

#[derive(Default)]
struct Predicates {
    different_value: u64,
    attribute_anchor: u64,
    same_slot: u64,
    shared_anchor_nonempty: u64,
    transition: u64,
}

impl Predicates {
    fn tally(&mut self, d: &PairDecision) {
        let i = &d.inputs;
        if !i.new_discriminating.is_empty() && !i.old_discriminating.is_empty() {
            self.different_value += 1;
        }
        if i.attribute_anchor {
            self.attribute_anchor += 1;
        }
        if i.same_slot {
            self.same_slot += 1;
        }
        if !i.shared_anchor_tokens.is_empty() {
            self.shared_anchor_nonempty += 1;
        }
        if i.transition {
            self.transition += 1;
        }
    }
}

fn print_histogram(title: &str, hist: &BTreeMap<String, u64>) {
    println!("{}", title);
    let mut entries: Vec<(&String, &u64)> = hist.iter().collect();
    entries.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (name, count) in entries {
        println!("  {}: {}", name, count);
    }
}

fn print_predicates(title: &str, p: &Predicates) {
    println!("{}", title);
    println!("  different_value: {}", p.different_value);
    println!("  attribute_anchor: {}", p.attribute_anchor);
    println!("  same_slot: {}", p.same_slot);
    println!("  shared_anchor_nonempty: {}", p.shared_anchor_nonempty);
    println!("  transition: {}", p.transition);
}

fn diagnose(sc: &Scenario, engine: &ConflictEngine) {
    let gold = truth_pairs(sc);
    let mut heads: Vec<FactView> = Vec::new();

    let mut total_gold: u64 = 0;
    let mut caught: u64 = 0;
    let mut missed: u64 = 0;
    let mut all_hist: BTreeMap<String, u64> = BTreeMap::new();
    let mut missed_hist: BTreeMap<String, u64> = BTreeMap::new();
    let mut missed_coexist = Predicates::default();
    let mut all_coexist = Predicates::default();
    let mut coexist_total: u64 = 0;

    for stmt in ingest_order(sc) {
        let new = view_of(stmt);
        let decisions = engine.decide_all(&new, &heads);

        for (old_id, new_id) in gold.iter() {
            if new_id != &stmt.id {
                continue;
            }
            total_gold += 1;

            let old_is_head = heads.iter().any(|h| &h.id == old_id);
            if !old_is_head {
                *all_hist.entry("old_not_a_head".to_string()).or_insert(0) += 1;
                *missed_hist.entry("old_not_a_head".to_string()).or_insert(0) += 1;
                missed += 1;
                continue;
            }

            let matched = decisions
                .iter()
                .find(|d| &d.receipt.old_id == old_id);

            let d = match matched {
                Some(d) => d,
                None => {
                    *all_hist.entry("not_a_candidate".to_string()).or_insert(0) += 1;
                    *missed_hist.entry("not_a_candidate".to_string()).or_insert(0) += 1;
                    missed += 1;
                    continue;
                }
            };

            let bucket = format!("{}/{}", d.decision.code(), d.rule);
            *all_hist.entry(bucket.clone()).or_insert(0) += 1;

            if d.decision == Decision::Supersede {
                caught += 1;
            } else {
                missed += 1;
                *missed_hist.entry(bucket).or_insert(0) += 1;
                if d.decision == Decision::Coexist {
                    missed_coexist.tally(d);
                }
            }
        }

        for d in decisions.iter() {
            if d.decision == Decision::Coexist {
                coexist_total += 1;
                all_coexist.tally(d);
            }
        }

        let mut duplicate = false;
        for d in decisions.iter() {
            match d.decision {
                Decision::Supersede => {
                    heads.retain(|h| h.id != d.receipt.old_id);
                }
                Decision::Duplicate => {
                    duplicate = true;
                }
                _ => {}
            }
        }
        if !duplicate {
            heads.push(new);
        }
    }

    println!("scenario: {}", sc.scenario);
    println!("total_gold: {}", total_gold);
    println!("caught: {}", caught);
    println!("missed: {}", missed);
    print_histogram("all_gold_by_bucket:", &all_hist);
    print_histogram("missed_gold_by_bucket:", &missed_hist);
    print_predicates("missed_coexist_predicates:", &missed_coexist);
    print_predicates("all_coexist_predicates:", &all_coexist);
    println!("all_coexist_total: {}", coexist_total);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        eprintln!("usage: diagnose_missed <set.json>");
        exit(1);
    }
    let path = &args[1];

    let scenarios = match load(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error loading {}: {}", path, e);
            exit(1);
        }
    };

    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });

    for sc in scenarios.iter() {
        diagnose(sc, &engine);
    }
}