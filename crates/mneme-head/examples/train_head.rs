//! Train the change head on caller-named training sets and
//! write the model file. Usage:
//!
//!   cargo run -p mneme-head --example train_head -- <model-out.json> <set.json> [set.json...]
//!
//! Training sets must be legitimate training surfaces (the
//! donor dev split, Blind-Estate v1). A frozen gate set must
//! never be passed here.
//!
//! Method: four pre-committed training schedules (variants
//! A–D below) are each trained, then each is calibrated by a
//! fixed band grid scored with FULL protocol runs on the
//! training sets — the deployed metric, keep-one discipline
//! and head-evolution effects included. A band point is
//! feasible when the combined run's wrong retirements exceed
//! the rules-only run's by at most 2 (the gate's tolerance,
//! applied to the training sets). Selection maximizes the
//! combined correct count among feasible points; ties break
//! toward fewer wrong retirements, then the earlier variant,
//! then the higher band_lo, then the higher band_hi. If no
//! variant has a feasible point with a positive correct
//! gain, the head ships with `default_enabled: false` — the
//! honest negative, recorded in the model file itself.

use mneme_bench::dataset::Scenario;
use mneme_conflict::{ConflictConfig, ConflictEngine, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_head::protocol::{collect_escalations, load, run_set, run_set_forced};
use mneme_head::{
    train_weights, HeadConfig, HeadProvenance, TrainConfig, TrainedHead,
};
use sha2::{Digest, Sha256};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: train_head <model-out.json> <set.json> [set.json...]");
        std::process::exit(2);
    }
    let out_path = &args[1];
    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });
    let mut scenarios: Vec<Scenario> = Vec::new();
    let mut cases = Vec::new();
    let mut provenance = Vec::new();
    for path in &args[2..] {
        let bytes = std::fs::read(path).expect("read training set");
        let sha = hex::encode(Sha256::digest(&bytes));
        let sc = load(path).expect("load training set");
        let found = collect_escalations(&sc, &engine);
        println!(
            "{path}: {} escalations collected ({} gold changes)",
            found.len(),
            found.iter().filter(|c| c.label).count()
        );
        provenance.push((path.clone(), sha));
        scenarios.extend(sc);
        cases.extend(found);
    }
    let samples: Vec<_> = cases.iter().map(|c| c.sample()).collect();
    let positives = samples.iter().filter(|s| s.label).count();
    let negatives = samples.len() - positives;
    println!(
        "training samples: {} ({} positive, {} negative)",
        samples.len(),
        positives,
        negatives
    );
    let rules = run_set(&scenarios, &engine, None);
    println!(
        "rules-only on training sets: {} correct, {} wrong retirements",
        rules.correct, rules.wrong_retirements
    );

    // Pre-committed variants. D's positive weight is the
    // measured class ratio of this training collection.
    let ratio = if positives > 0 {
        negatives as f64 / positives as f64
    } else {
        1.0
    };
    let variants: Vec<(&str, TrainConfig)> = vec![
        ("A", TrainConfig { epochs: 400, learning_rate: 0.5, l2: 0.01, positive_weight: 1.0 }),
        ("B", TrainConfig { epochs: 2000, learning_rate: 1.0, l2: 0.001, positive_weight: 1.0 }),
        ("C", TrainConfig { epochs: 2000, learning_rate: 1.0, l2: 0.001, positive_weight: ratio }),
        ("D", TrainConfig { epochs: 4000, learning_rate: 1.0, l2: 0.0001, positive_weight: ratio }),
    ];

    // (correct_gain, wrong_delta, variant_idx, lo, hi, head)
    let mut best: Option<(i64, i64, usize, f64, f64, TrainedHead)> = None;
    for (vi, (name, cfg)) in variants.iter().enumerate() {
        let weights = train_weights(&samples, cfg);
        let mut variant_best: Option<(i64, i64, f64, f64, TrainedHead)> = None;
        for lo_step in 0..=16u32 {
            let lo = 0.10 + 0.05 * lo_step as f64;
            for hi_step in 1..=17u32 {
                let hi = lo + 0.05 * hi_step as f64;
                if hi > 0.95 {
                    break;
                }
                let head = TrainedHead {
                    weights: weights.clone(),
                    config: HeadConfig {
                        band_lo: lo,
                        band_hi: hi,
                        conflict_floor: DONOR_CONFLICT_FLOOR,
                    },
                    default_enabled: true,
                    provenance: HeadProvenance {
                        training_sets: provenance.clone(),
                        samples: samples.len(),
                        positives,
                        calibration_correct: 0,
                        calibration_wrong: 0,
                    },
                };
                let combined = run_set_forced(&scenarios, &engine, &head);
                let gain = combined.correct as i64 - rules.correct as i64;
                let wdelta = combined.wrong_retirements as i64 - rules.wrong_retirements as i64;
                if wdelta > 2 {
                    continue; // infeasible under the gate tolerance
                }
                let better = match &variant_best {
                    None => true,
                    Some((bg, bw, blo, bhi, _)) => {
                        gain > *bg
                            || (gain == *bg && wdelta < *bw)
                            || (gain == *bg && wdelta == *bw && lo > *blo)
                            || (gain == *bg && wdelta == *bw && lo == *blo && hi > *bhi)
                    }
                };
                if better {
                    variant_best = Some((gain, wdelta, lo, hi, head));
                }
            }
        }
        match variant_best {
            Some((gain, wdelta, lo, hi, head)) => {
                println!(
                    "variant {name}: best feasible band [{lo:.2}, {hi:.2}] — combined gain {gain:+}, wrong delta {wdelta:+}"
                );
                let better = match &best {
                    None => true,
                    Some((bg, bw, bvi, _, _, _)) => {
                        gain > *bg
                            || (gain == *bg && wdelta < *bw)
                            || (gain == *bg && wdelta == *bw && vi < *bvi)
                    }
                };
                if better {
                    best = Some((gain, wdelta, vi, lo, hi, head));
                }
            }
            None => println!("variant {name}: no feasible band point"),
        }
    }

    let (gain, _wdelta, vi, lo, hi, mut head) = best.expect("at least one feasible point exists (a zero-action band always is)");
    head.default_enabled = gain > 0;
    let combined = run_set_forced(&scenarios, &engine, &head);
    head.provenance.calibration_correct = combined.correct as usize;
    head.provenance.calibration_wrong = combined.wrong_retirements as usize;
    println!(
        "selected variant {} band [{lo:.2}, {hi:.2}]: training combined {} correct, {} wrong; default_enabled = {}",
        variants[vi].0, combined.correct, combined.wrong_retirements, head.default_enabled
    );

    // Ranking diagnostic for the selected weights (training
    // surfaces only): does the signal separate at all?
    let (mut pos_p, mut neg_p) = (Vec::new(), Vec::new());
    for s in &samples {
        let p = head.probability(&s.features);
        if s.label {
            pos_p.push(p);
        } else {
            neg_p.push(p);
        }
    }
    pos_p.sort_by(|a, b| a.partial_cmp(b).unwrap());
    neg_p.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut wins = 0f64;
    for p in &pos_p {
        for n in &neg_p {
            wins += if p > n { 1.0 } else if p == n { 0.5 } else { 0.0 };
        }
    }
    let auc = if pos_p.is_empty() || neg_p.is_empty() {
        0.0
    } else {
        wins / (pos_p.len() * neg_p.len()) as f64
    };
    println!(
        "selected weights on training samples: AUC {:.3}; positive p range [{:.3}, {:.3}], negative median {:.3}",
        auc,
        pos_p.first().copied().unwrap_or(0.0),
        pos_p.last().copied().unwrap_or(0.0),
        neg_p.get(neg_p.len() / 2).copied().unwrap_or(0.0)
    );

    let raw = serde_json::to_string_pretty(&head).expect("serialize head");
    std::fs::write(out_path, raw + "\n").expect("write model");
    println!("model written to {out_path}");
}
