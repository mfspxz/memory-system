//! Score the rules-only conflict engine's change detection on
//! a blind set (default: Blind-Estate v1), through the same
//! bleed-free protocol mneme-bench enforces: statements one
//! at a time, date order, only chain heads are candidates.
//!
//! Usage: cargo run -p mneme-conflict --example score_blind -- [path-to-set.json]
//!
//! Also reports, for the acceptance pair (the pedicab shifts
//! change), whether the trivial sim/bm25 deciders catch it —
//! the case class this engine exists for.

use mneme_bench::dataset::{ingest_order, load_set, replaced_ever, truth_pairs, Statement};
use mneme_bench::stats::fmt_rate;
use mneme_bench::systems::{Bm25System, MemorySystem, SimSystem};
use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, FactView, DONOR_CONFLICT_FLOOR,
    DONOR_DUPLICATE_JACCARD,
};
use mneme_filter::{filter, FilterConfig, Kind, Labels};
use mneme_spine::AssertionState;
use std::collections::BTreeSet;

fn date_ms(s: &str) -> i64 {
    let p: Vec<i64> = s.split('-').map(|x| x.parse().unwrap()).collect();
    let (y, m, d) = (p[0], p[1], p[2]);
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) * 86_400_000
}

/// Deterministic subject: a possessive family/partner mention
/// names that person; everything else is the diarist's own
/// fact. (The blind sets are single-diarist logs.)
fn subject_of(text: &str) -> String {
    let lower = text.to_lowercase();
    for person in [
        "brother", "sister", "mother", "father", "mom", "dad", "son", "daughter", "partner",
        "wife", "husband", "girlfriend", "boyfriend",
    ] {
        if lower.contains(&format!("my {person}")) {
            return person.to_string();
        }
    }
    "user".to_string()
}

fn view_of(stmt: &Statement) -> FactView {
    let labels: Labels = match filter(&stmt.text, &FilterConfig { max_chars: 240 }) {
        mneme_filter::Verdict::Accepted(a) => a.labels,
        mneme_filter::Verdict::Rejected(_) => Labels {
            topic: None,
            slot: None,
            kind: Kind::Fact,
            cardinality: None,
            safety: false,
        },
    };
    FactView {
        id: stmt.id.clone(),
        text: stmt.text.clone(),
        subject: Some(subject_of(&stmt.text)),
        scope: Some("user".to_string()),
        actor: Some("user".to_string()),
        topic: labels.topic,
        slot: labels.slot,
        kind: labels.kind,
        cardinality: labels.cardinality,
        safety: labels.safety,
        state: AssertionState::Claimed,
        valid_from_ms: Some(date_ms(&stmt.date)),
    }
}

fn decisions_slot_of(_old: &str, new: &str, sc: &mneme_bench::dataset::Scenario) -> String {
    match sc.statements.iter().find(|s| s.id == new) {
        Some(stmt) => view_of(stmt).slot.unwrap_or_else(|| "-".to_string()),
        None => "-".to_string(),
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../blind-estate/v1/test.json"
        )
        .to_string()
    });
    let scenarios = load_set(&path).expect("load set");
    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });

    let (mut true_pairs, mut predicted_n, mut correct, mut false_retire, mut fp) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut decisions_by_kind: Vec<(String, u64)> = Vec::new();
    let mut rule_tally: Vec<(String, u64)> = Vec::new();
    let mut acceptance: Option<(String, String, bool, bool, bool)> = None;

    for sc in &scenarios {
        let truth = truth_pairs(sc);
        let replaced = replaced_ever(sc);
        let mut heads: Vec<FactView> = Vec::new();
        let mut predicted: BTreeSet<(String, String)> = BTreeSet::new();
        let mut predicted_rules: Vec<(String, String, String)> = Vec::new();
        for stmt in ingest_order(sc) {
            let new = view_of(stmt);
            let decisions = engine.decide_all(&new, &heads);
            // Gold-pair diagnosis: for every gold pair whose
            // successor this statement is, what did the engine
            // say to the gold predecessor (if it was a head)?
            for (gold_old, gold_new) in &truth {
                if gold_new == &stmt.id {
                    let key = if !heads.iter().any(|h| &h.id == gold_old) {
                        "gold:predecessor_not_a_head".to_string()
                    } else {
                        match decisions.iter().find(|d| &d.receipt.old_id == gold_old) {
                            Some(d) => {
                                let mut k = format!(
                                    "gold:{}:{}",
                                    d.decision.code(),
                                    d.rule
                                );
                                if d.rule == "no_conflict" {
                                    k = format!(
                                        "gold:no_conflict[t={} attr={} slot={} j={}]",
                                        d.inputs.transition as u8,
                                        d.inputs.attribute_anchor as u8,
                                        d.inputs.same_slot as u8,
                                        d.inputs.jaccard_milli / 100
                                    );
                                }
                                if d.rule.starts_with("slot_") {
                                    k = format!(
                                        "gold:{}:{}[slot={}]",
                                        d.decision.code(),
                                        d.rule,
                                        decisions_slot_of(gold_old, gold_new, sc)
                                    );
                                }
                                k
                            }
                            None => "gold:not_a_candidate".to_string(),
                        }
                    };
                    match rule_tally.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, n)) => *n += 1,
                        None => rule_tally.push((key, 1)),
                    }
                }
            }
            let mut duplicate = false;
            for d in &decisions {
                let code = d.decision.code().to_string();
                match decisions_by_kind.iter_mut().find(|(k, _)| *k == code) {
                    Some((_, n)) => *n += 1,
                    None => decisions_by_kind.push((code, 1)),
                }
                match d.decision {
                    Decision::Supersede => {
                        predicted.insert((d.receipt.old_id.clone(), stmt.id.clone()));
                        predicted_rules.push((
                            d.receipt.old_id.clone(),
                            stmt.id.clone(),
                            d.rule.clone(),
                        ));
                        heads.retain(|h| h.id != d.receipt.old_id);
                    }
                    Decision::Duplicate => duplicate = true,
                    _ => {}
                }
            }
            if !duplicate {
                heads.push(new);
            }
        }
        true_pairs += truth.len() as u64;
        predicted_n += predicted.len() as u64;
        correct += predicted.intersection(&truth).count() as u64;
        false_retire += predicted
            .iter()
            .filter(|(old, _)| !replaced.contains(old))
            .count() as u64;
        fp += predicted.difference(&truth).count() as u64;
        for (old, new, rule) in &predicted_rules {
            let key = if truth.contains(&(old.clone(), new.clone())) {
                format!("{rule}:correct")
            } else if !replaced.contains(old) {
                format!("{rule}:WRONG-RETIRE")
            } else {
                format!("{rule}:wrong-successor")
            };
            let key = if rule == "slot_transition" {
                let slot = decisions_slot_of(old, new, sc);
                format!("{key}[slot={slot}]")
            } else {
                key
            };
            match rule_tally.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += 1,
                None => rule_tally.push((key, 1)),
            }
        }

        // Acceptance pair bookkeeping (pedicab shifts change).
        if sc.scenario == "nico-vancouver-pedicab-work" {
            if let Some(new_stmt) = sc
                .statements
                .iter()
                .find(|s| s.text.contains("switched my regular shifts"))
            {
                let old_id = new_stmt.replaces[0].clone();
                let pair = (old_id.clone(), new_stmt.id.clone());
                let ours = predicted.contains(&pair);
                let sim_hit = {
                    let mut sys = SimSystem::new();
                    let mut pairs = BTreeSet::new();
                    for st in ingest_order(sc) {
                        for old in sys.ingest(st) {
                            pairs.insert((old, st.id.clone()));
                        }
                    }
                    pairs.contains(&pair)
                };
                let bm25_hit = {
                    let mut sys = Bm25System::new();
                    let mut pairs = BTreeSet::new();
                    for st in ingest_order(sc) {
                        for old in sys.ingest(st) {
                            pairs.insert((old, st.id.clone()));
                        }
                    }
                    pairs.contains(&pair)
                };
                acceptance = Some((old_id, new_stmt.id.clone(), ours, sim_hit, bm25_hit));
            }
        }
    }

    println!("mneme-conflict (rules-only) change detection on {path}");
    println!("  recall     {}", fmt_rate(correct, true_pairs));
    println!("  precision  {}", fmt_rate(correct, predicted_n));
    println!(
        "  wrong retirements: {} of {} predicted (pairs retiring a never-replaced statement)",
        false_retire, predicted_n
    );
    println!("  false pairs total: {}", fp);
    decisions_by_kind.sort();
    println!(
        "  decisions: {}",
        decisions_by_kind
            .iter()
            .map(|(k, n)| format!("{k}={n}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    rule_tally.sort();
    println!(
        "  supersede outcomes by rule: {}",
        rule_tally
            .iter()
            .map(|(k, n)| format!("{k}={n}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    if let Some((old, new, ours, sim, bm25)) = acceptance {
        println!(
            "  acceptance pair {old} -> {new}: mneme-conflict={} sim={} bm25={}",
            if ours { "CAUGHT" } else { "missed" },
            if sim { "caught" } else { "missed" },
            if bm25 { "caught" } else { "missed" },
        );
    }
}
