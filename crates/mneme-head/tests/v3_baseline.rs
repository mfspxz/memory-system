//! MSX-054: rules-only mneme-conflict baseline on the frozen
//! Blind-Estate v3 set, recorded as before-evidence. No head is
//! involved (`head: None`): this is WO-M05 scorer semantics over
//! the v3 change split, run once, after the set was frozen
//! (FREEZE.json sha256 37c1eed2ca6670393f36e43b9839a63c17b699341b
//! 473015bed467c09396fcbb).
//!
//! The metrics are printed (run with --nocapture) and landed in
//! the MSX-054 section of the wave 3-4 outcome record; the test
//! itself asserts only the protocol invariants: the gold pair
//! count matches the frozen set and no head fired.

use mneme_conflict::{ConflictConfig, ConflictEngine, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_head::protocol::{load, run_set};

fn engine() -> ConflictEngine {
    ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    })
}

#[test]
fn v3_rules_only_baseline() {
    let set_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../blind-estate/v3/test.json"
    );
    let scenarios = load(set_path).unwrap();
    let score = run_set(&scenarios, &engine(), None);
    let recall = score.correct as f64 / score.truth_pairs.max(1) as f64;
    let precision = score.correct as f64 / score.predicted.max(1) as f64;
    println!(
        "V3-RULES-BASELINE truth_pairs={} predicted={} correct={} wrong_retirements={} false_pairs={} escalations={} recall={:.4} precision={:.4}",
        score.truth_pairs,
        score.predicted,
        score.correct,
        score.wrong_retirements,
        score.false_pairs,
        score.escalations,
        recall,
        precision
    );
    assert_eq!(score.truth_pairs, 84, "frozen v3 gold pair count");
    assert_eq!(score.head_decisions, 0, "no head may fire in the rules-only baseline");
}
