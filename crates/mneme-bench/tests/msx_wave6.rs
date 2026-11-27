//! MSX-139 / MSX-151 acceptance tests.
//!
//! MSX-139: the negative-control random baseline's R@10 on the frozen
//! Blind-Estate v1 set must be <= 0.05. Aggregates only — this test
//! never prints per-item misses on the test split.
//! MSX-151: the stale-first alarm fires strictly above 6.0%.

use mneme_bench::dataset::load_set;
use mneme_bench::runner::{mean_recall10, random_baseline, stale_first_alarm, QRecord};

fn v1_path() -> String {
    format!(
        "{}/../../blind-estate/v1/test.json",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn random_baseline_r10_within_budget_on_v1() {
    let scenarios = load_set(&v1_path()).expect("load frozen v1");
    let out = random_baseline(&scenarios);
    let r10 = mean_recall10(&out.qs).expect("answerable questions exist");
    assert!(
        r10 <= 0.05,
        "random baseline mean recall@10 = {r10:.4}, budget 0.05"
    );
    // Deterministic: a second run reproduces the identical records.
    let out2 = random_baseline(&scenarios);
    assert_eq!(out.qs.len(), out2.qs.len());
    for (a, b) in out.qs.iter().zip(out2.qs.iter()) {
        assert_eq!(a.top1, b.top1);
        assert_eq!(a.recall10, b.recall10);
    }
}

fn stale_records(n: usize, k_true: usize) -> Vec<QRecord> {
    (0..n)
        .map(|i| QRecord {
            scenario: "synthetic".into(),
            id: format!("q{i}"),
            qtype: "current".into(),
            top1: false,
            top3: false,
            all_k2: None,
            hit10: Some(true),
            recall10: Some(0.0),
            empty: false,
            stale_top: Some(i < k_true),
        })
        .collect()
}

#[test]
fn stale_first_alarm_boundary() {
    // The frozen v1 level: 5/84 = 5.95% — no alarm.
    assert!(stale_first_alarm(&stale_records(84, 5)).is_none());
    // Exactly 6.0% (3/50) — does not exceed the budget, no alarm.
    assert!(stale_first_alarm(&stale_records(50, 3)).is_none());
    // 6/84 = 7.1% — exceeds, alarm fires with the rate.
    let rate = stale_first_alarm(&stale_records(84, 6)).expect("alarm");
    assert!((rate - 6.0 / 84.0).abs() < 1e-9);
    // No stale-bearing questions — no verdict, no alarm.
    assert!(stale_first_alarm(&[]).is_none());
}
