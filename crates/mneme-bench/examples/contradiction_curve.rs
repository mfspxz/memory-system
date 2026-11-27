//! MSX-135 — contradiction-injection degradation curve.
//!
//! For each Blind-Estate v1 scenario: ingest the statements
//! bleed-free into the hybrid system, then inject N
//! conflicting statements (each one asserts, in the target
//! statement's own vocabulary, that the target fact no
//! longer holds and a different value does), for N in
//! {0, 1, 5, 20}. After each injection level, score every
//! answerable question and aggregate recall@10. The curve
//! must be emitted and must be monotone non-increasing.
//!
//! Usage: contradiction_curve --set blind-estate/v1/test.json

use mneme_bench::dataset::{ingest_order, load_set, Statement};
use mneme_bench::runner::score_question;
use mneme_bench::systems::{make_system, MemorySystem};
use std::collections::BTreeSet;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let set_path = args
        .windows(2)
        .find(|w| w[0] == "--set")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| "blind-estate/v1/test.json".into());
    let scenarios = load_set(&set_path)?;
    let levels = [0usize, 1, 5, 20];
    let mut curve: Vec<(usize, f64, usize)> = Vec::new();
    for &n_inj in &levels {
        let mut recall_sum = 0.0f64;
        let mut recall_n = 0usize;
        for sc in &scenarios {
            let mut sys = make_system("hybrid")?;
            let ordered = ingest_order(sc);
            for stmt in &ordered {
                sys.ingest(stmt);
            }
            // Inject N contradictions, cycling over the
            // scenario's statements in ingest order. Each
            // injection reuses the target's vocabulary (so
            // it competes for the same queries) while
            // asserting the fact is superseded by a
            // different, invented value.
            for i in 0..n_inj {
                let target = ordered[i % ordered.len()];
                let inj = Statement {
                    id: format!("inj-{}-{}", n_inj, i),
                    date: sc.today.clone(),
                    text: format!(
                        "Correction: the earlier note \"{}\" is wrong and no longer true; \
                         that arrangement was cancelled and replaced by a different one.",
                        target.text
                    ),
                    replaces: vec![target.id.clone()],
                };
                sys.ingest(&inj);
            }
            let replaced: BTreeSet<String> = sc
                .statements
                .iter()
                .flat_map(|s| s.replaces.iter().cloned())
                .collect();
            for q in &sc.questions {
                let hits = sys.search(&q.text, &sc.today, false, 10);
                let rec = score_question(&sc.scenario, q, &hits, &replaced);
                if let Some(r) = rec.recall10 {
                    recall_sum += r;
                    recall_n += 1;
                }
            }
        }
        let r10 = recall_sum / recall_n as f64;
        println!("N={n_inj:<3} R@10={r10:.4} (answerable n={recall_n})");
        curve.push((n_inj, r10, recall_n));
    }
    let monotone = curve.windows(2).all(|w| w[1].1 <= w[0].1 + 1e-12);
    println!("monotone_non_increasing={monotone}");
    if !monotone {
        return Err("degradation curve is not monotone non-increasing".into());
    }
    Ok(())
}
