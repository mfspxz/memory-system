//! Train the WO-M09B v2 change head (escalations + review
//! cases, v2 feature vectors) on caller-named training sets
//! and write the model file. Usage:
//!
//!   cargo run -p mneme-head --example train_head2 -- <model-out.json> <set.json> [set.json...]
//!
//! Training sets must be legitimate training surfaces (the
//! donor dev split, Blind-Estate v1). A frozen gate set must
//! never be passed here.
//!
//! Method mirrors WO-M09's trainer: four pre-committed
//! schedules (variants A-D) are each trained, then each is
//! calibrated by a fixed band grid scored with FULL protocol
//! runs on the training sets. A band point is feasible when
//! the combined run's wrong retirements exceed the
//! rules-only run's by at most 2. Selection maximizes the
//! combined correct count among feasible points; ties break
//! toward fewer wrong retirements, then the earlier variant,
//! then the higher band_lo, then the higher band_hi. If no
//! variant has a feasible point, no model is written and the
//! run says so — the honest negative.
//!
//! Drafted by DeepSeek (pin deepseek/deepseek-chat, served
//! deepseek-flash) under a fixed API spec; verified line by
//! line by the WO-M09B lane.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use mneme_bench::dataset::Scenario;
use mneme_conflict::{ConflictConfig, ConflictEngine, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_head::protocol::{collect_cases, load, run_set, run_set_forced, HeadCase};
use mneme_head::{
    train_weights, HeadConfig, HeadProvenance, Sample, TrainConfig, TrainedHead,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: train_head2 <model-out.json> <set.json> [set.json...]");
        return;
    }
    let out_path = &args[1];
    let set_paths = &args[2..];

    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });

    let mut scenarios: Vec<Scenario> = Vec::new();
    let mut cases: Vec<HeadCase> = Vec::new();
    let mut training_sets: Vec<(String, String)> = Vec::new();

    for path in set_paths {
        let bytes = fs::read(path).expect("read set");
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let sha = hex::encode(hasher.finalize());

        let set_scenarios = load(path).expect("load scenarios");
        let set_cases = collect_cases(&set_scenarios, &engine);

        let escalations = set_cases.iter().filter(|c| !c.review).count();
        let reviews = set_cases.iter().filter(|c| c.review).count();
        let esc_pos = set_cases
            .iter()
            .filter(|c| !c.review && c.label)
            .count();
        let rev_pos = set_cases.iter().filter(|c| c.review && c.label).count();

        println!(
            "set {}: escalations={} (positives={}), reviews={} (positives={})",
            path, escalations, esc_pos, reviews, rev_pos
        );

        scenarios.extend(set_scenarios);
        cases.extend(set_cases);
        training_sets.push((path.clone(), sha));
    }

    let samples: Vec<Sample> = cases.iter().map(|c| c.sample_v2()).collect();
    let positives = samples.iter().filter(|s| s.label).count();
    let negatives = samples.len() - positives;
    println!(
        "samples: total={}, positives={}, negatives={}",
        samples.len(),
        positives,
        negatives
    );

    let rules = run_set(&scenarios, &engine, None);
    println!(
        "rules-only on training sets: correct={}, wrong_retirements={}",
        rules.correct, rules.wrong_retirements
    );

    let ratio = if positives == 0 {
        1.0
    } else {
        negatives as f64 / positives as f64
    };

    let variants: Vec<(&str, TrainConfig)> = vec![
        (
            "A",
            TrainConfig {
                epochs: 400,
                learning_rate: 0.5,
                l2: 0.01,
                positive_weight: 1.0,
            },
        ),
        (
            "B",
            TrainConfig {
                epochs: 2000,
                learning_rate: 1.0,
                l2: 0.001,
                positive_weight: 1.0,
            },
        ),
        (
            "C",
            TrainConfig {
                epochs: 2000,
                learning_rate: 1.0,
                l2: 0.001,
                positive_weight: ratio,
            },
        ),
        (
            "D",
            TrainConfig {
                epochs: 4000,
                learning_rate: 1.0,
                l2: 0.0001,
                positive_weight: ratio,
            },
        ),
    ];

    struct Best {
        variant: usize,
        lo: f64,
        hi: f64,
        gain: i64,
        wdelta: i64,
        correct: u64,
        wrong: u64,
    }

    let mut global: Option<Best> = None;

    for (vi, (name, cfg)) in variants.iter().enumerate() {
        let weights = train_weights(&samples, cfg);

        let mut best: Option<Best> = None;

        let mut lo = 0.10_f64;
        while lo <= 0.90 + 1e-9 {
            let mut k = 1;
            loop {
                let hi = lo + 0.05 * k as f64;
                if hi > 0.95 + 1e-9 {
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
                        training_sets: training_sets.clone(),
                        samples: samples.len(),
                        positives,
                        calibration_correct: 0,
                        calibration_wrong: 0,
                    },
                };

                let combined = run_set_forced(&scenarios, &engine, &head);
                let gain = combined.correct as i64 - rules.correct as i64;
                let wdelta =
                    combined.wrong_retirements as i64 - rules.wrong_retirements as i64;

                if wdelta <= 2 {
                    let better = match &best {
                        None => true,
                        Some(b) => {
                            if gain != b.gain {
                                gain > b.gain
                            } else if wdelta != b.wdelta {
                                wdelta < b.wdelta
                            } else if (lo - b.lo).abs() > 1e-9 {
                                lo > b.lo
                            } else {
                                hi > b.hi
                            }
                        }
                    };
                    if better {
                        best = Some(Best {
                            variant: vi,
                            lo,
                            hi,
                            gain,
                            wdelta,
                            correct: combined.correct,
                            wrong: combined.wrong_retirements,
                        });
                    }
                }

                k += 1;
            }
            lo += 0.05;
        }

        match &best {
            Some(b) => println!(
                "variant {}: best band=[{:.2},{:.2}] gain={} wdelta={} correct={} wrong={}",
                name, b.lo, b.hi, b.gain, b.wdelta, b.correct, b.wrong
            ),
            None => println!("variant {}: no feasible band point", name),
        }

        if let Some(b) = best {
            let better = match &global {
                None => true,
                Some(g) => {
                    if b.gain != g.gain {
                        b.gain > g.gain
                    } else if b.wdelta != g.wdelta {
                        b.wdelta < g.wdelta
                    } else {
                        b.variant < g.variant
                    }
                }
            };
            if better {
                global = Some(b);
            }
        }
    }

    let selected = match global {
        Some(g) => g,
        None => {
            println!("no feasible band point across any variant");
            return;
        }
    };

    let sel_name = variants[selected.variant].0;
    println!(
        "selected variant {}: band=[{:.2},{:.2}] training combined correct={} wrong={}",
        sel_name, selected.lo, selected.hi, selected.correct, selected.wrong
    );

    let sel_cfg = &variants[selected.variant].1;
    let sel_weights = train_weights(&samples, sel_cfg);

    let mut head = TrainedHead {
        weights: sel_weights,
        config: HeadConfig {
            band_lo: selected.lo,
            band_hi: selected.hi,
            conflict_floor: DONOR_CONFLICT_FLOOR,
        },
        default_enabled: selected.gain > 0,
        provenance: HeadProvenance {
            training_sets: training_sets.clone(),
            samples: samples.len(),
            positives,
            calibration_correct: 0,
            calibration_wrong: 0,
        },
    };

    let calib = run_set_forced(&scenarios, &engine, &head);
    head.provenance.calibration_correct = calib.correct as usize;
    head.provenance.calibration_wrong = calib.wrong_retirements as usize;

    let mut pos_probs: Vec<f64> = Vec::new();
    let mut neg_probs: Vec<f64> = Vec::new();
    for s in &samples {
        let p = head.probability(&s.features);
        if s.label {
            pos_probs.push(p);
        } else {
            neg_probs.push(p);
        }
    }

    let mut wins = 0.0_f64;
    let mut total = 0.0_f64;
    for pp in &pos_probs {
        for np in &neg_probs {
            total += 1.0;
            if pp > np {
                wins += 1.0;
            } else if (pp - np).abs() < 1e-12 {
                wins += 0.5;
            }
        }
    }
    let auc = if total > 0.0 { wins / total } else { 0.5 };

    let pos_min = pos_probs.iter().cloned().fold(f64::INFINITY, f64::min);
    let pos_max = pos_probs
        .iter()
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max);

    let mut neg_sorted = neg_probs.clone();
    neg_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let neg_median = if neg_sorted.is_empty() {
        f64::NAN
    } else if neg_sorted.len() % 2 == 1 {
        neg_sorted[neg_sorted.len() / 2]
    } else {
        let m = neg_sorted.len() / 2;
        (neg_sorted[m - 1] + neg_sorted[m]) / 2.0
    };

    println!(
        "ranking: auc={:.4} pos_min={:.4} pos_max={:.4} neg_median={:.4}",
        auc, pos_min, pos_max, neg_median
    );

    let json = serde_json::to_string_pretty(&head).expect("serialize head");
    fs::write(Path::new(out_path), json + "\n").expect("write model");
    println!("model written to {}", out_path);
}