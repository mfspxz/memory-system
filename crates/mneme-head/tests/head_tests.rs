//! WO-M09 unit tests: band semantics, guard composition,
//! training determinism, model round-trip, and the v1
//! continuity regression (v1 is a training surface, so the
//! combined system must beat the rules floor on it).

use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, DecisionReceipt, FactView, PairDecision, PairInputs,
    DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD,
};
use mneme_filter::{Cardinality, Kind};
use mneme_head::protocol::{load, run_set, run_set_forced};
use mneme_head::{
    train_weights, HeadConfig, HeadProvenance, HeadVerdict, Sample, TrainConfig, TrainedHead,
    N_FEATURES,
};
use mneme_spine::AssertionState;

fn view(id: &str, text: &str, slot: Option<&str>, state: AssertionState, safety: bool) -> FactView {
    FactView {
        id: id.to_string(),
        text: text.to_string(),
        subject: Some("user".to_string()),
        scope: Some("user".to_string()),
        actor: Some("user".to_string()),
        topic: None,
        slot: slot.map(|s| s.to_string()),
        kind: Kind::Fact,
        cardinality: Some(Cardinality::Single),
        safety,
        state,
        valid_from_ms: Some(0),
    }
}

fn engine() -> ConflictEngine {
    ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    })
}

/// A pair the rules escalate as slot_change_unsettled: same
/// slot, different value, no change wording.
fn escalated_pair() -> (PairDecision, FactView, FactView) {
    let old = view("s1", "Physio twice a week.", Some("routine"), AssertionState::Claimed, false);
    let new = view("s2", "Physio once a week.", Some("routine"), AssertionState::Claimed, false);
    let d = engine().decide(&new, &old);
    assert_eq!(d.decision, Decision::Escalate, "pair must escalate, got {} via {}", d.decision.code(), d.rule);
    (d, new, old)
}

fn flat_head(band_lo: f64, band_hi: f64) -> TrainedHead {
    // All-zero weights: p = 0.5 for every pair.
    TrainedHead {
        weights: vec![0.0; N_FEATURES + 1],
        config: HeadConfig {
            band_lo,
            band_hi,
            conflict_floor: DONOR_CONFLICT_FLOOR,
        },
        default_enabled: true,
        provenance: HeadProvenance {
            training_sets: vec![],
            samples: 0,
            positives: 0,
            calibration_correct: 0,
            calibration_wrong: 0,
        },
    }
}

#[test]
fn band_semantics_below_inside_above() {
    let (d, new, old) = escalated_pair();
    // p = 0.5 below the band: rules verdict stands.
    let h = flat_head(0.6, 0.9);
    assert_eq!(h.decide(&d, &new, &old).verdict, HeadVerdict::Abstain);
    // p = 0.5 at the band top's reach: decides Supersede.
    let h = flat_head(0.3, 0.45);
    assert_eq!(h.decide(&d, &new, &old).verdict, HeadVerdict::Supersede);
    // p inside the band, above its midpoint: Supersede.
    let h = flat_head(0.3, 0.7);
    assert_eq!(h.decide(&d, &new, &old).verdict, HeadVerdict::Supersede);
    // p inside the band, below its midpoint: Coexist.
    let h = flat_head(0.45, 0.9);
    assert_eq!(h.decide(&d, &new, &old).verdict, HeadVerdict::Coexist);
}

#[test]
fn head_never_touches_a_settled_pair() {
    let old = view("s1", "My rate is $30 an hour.", Some("rate"), AssertionState::Claimed, false);
    let new = view("s2", "My rate is $30 an hour.", Some("rate"), AssertionState::Claimed, false);
    let d = engine().decide(&new, &old);
    assert_ne!(d.decision, Decision::Escalate);
    let h = flat_head(0.3, 0.45);
    assert_eq!(h.decide(&d, &new, &old).verdict, HeadVerdict::Abstain);
}

/// A hand-built escalation (as a non-rules caller could
/// present one) against a Proven fact with no evidence: the
/// head's guard composition must refuse the retirement even
/// at maximum confidence.
fn manual_escalation(old: FactView, new: FactView, reversal: bool) -> PairDecision {
    let inputs = PairInputs {
        jaccard_milli: 200,
        shared_anchor_tokens: vec![],
        attribute_anchor: false,
        transition: true,
        additive: false,
        accessory: false,
        restates: false,
        reversal_names_item: reversal,
        same_slot: false,
        new_discriminating: vec!["x".to_string()],
        old_discriminating: vec!["y".to_string()],
        temporal_overlap: true,
        inputs_sha256: "manual".to_string(),
    };
    PairDecision {
        decision: Decision::Escalate,
        rule: "overlap_unsettled".to_string(),
        receipt: DecisionReceipt {
            new_id: new.id.clone(),
            old_id: old.id.clone(),
            decision: Decision::Escalate,
            rule: "overlap_unsettled".to_string(),
            inputs_sha256: "manual".to_string(),
            jaccard_milli: 200,
            shared_anchor: false,
            transition: true,
        },
        inputs,
    }
}

#[test]
fn proven_guards_compose_never_override() {
    let h = flat_head(0.3, 0.45); // p = 0.5 ≥ band top: raw Supersede
    // Proven old, Unknown newcomer.
    let old = view("s1", "Old fact.", None, AssertionState::Proven, false);
    let new = view("s2", "New fact.", None, AssertionState::Unknown, false);
    let out = h.decide(&manual_escalation(old.clone(), new, false), &view("s2", "New fact.", None, AssertionState::Unknown, false), &old);
    assert_eq!(out.verdict, HeadVerdict::Abstain);
    assert_eq!(out.guard.as_deref(), Some("proven_state_guard"));
    // Proven old, Claimed newcomer, no anchor and overlap
    // below the floor.
    let new2 = view("s2", "New fact.", None, AssertionState::Claimed, false);
    let out = h.decide(&manual_escalation(old.clone(), new2.clone(), false), &new2, &old);
    assert_eq!(out.verdict, HeadVerdict::Abstain);
    assert_eq!(out.guard.as_deref(), Some("proven_evidence_guard"));
}

#[test]
fn safety_guard_composes_never_overrides() {
    let h = flat_head(0.3, 0.45);
    let old = view("s1", "Allergic to penicillin.", None, AssertionState::Claimed, true);
    let new = view("s2", "Something else entirely.", None, AssertionState::Claimed, false);
    let out = h.decide(&manual_escalation(old.clone(), new.clone(), false), &new, &old);
    assert_eq!(out.verdict, HeadVerdict::Abstain);
    assert_eq!(out.guard.as_deref(), Some("safety_reversal_required"));
    // A reversal naming the item passes the guard.
    let out = h.decide(&manual_escalation(old.clone(), new.clone(), true), &new, &old);
    assert_eq!(out.verdict, HeadVerdict::Supersede);
}

#[test]
fn training_is_deterministic_and_order_free() {
    let samples: Vec<Sample> = (0..24)
        .map(|i| {
            let mut f = vec![0.0; N_FEATURES];
            f[0] = (i % 7) as f64 / 7.0;
            f[9] = (i % 2) as f64;
            Sample {
                features: f,
                label: i % 3 == 0,
                inputs_sha256: format!("h{i}"),
            }
        })
        .collect();
    let cfg = TrainConfig {
        epochs: 60,
        learning_rate: 0.5,
        l2: 0.01,
        positive_weight: 1.0,
    };
    let a = train_weights(&samples, &cfg);
    let b = train_weights(&samples, &cfg);
    assert_eq!(a, b);
    let mut reversed = samples.clone();
    reversed.reverse();
    let c = train_weights(&reversed, &cfg);
    assert_eq!(a, c, "full-batch training must not depend on sample order");
}

#[test]
fn model_round_trip_preserves_probabilities() {
    let h = flat_head(0.35, 0.8);
    let raw = serde_json::to_string(&h).unwrap();
    let back: TrainedHead = serde_json::from_str(&raw).unwrap();
    assert_eq!(h, back);
    let feats = vec![0.5; N_FEATURES];
    assert_eq!(h.probability(&feats), back.probability(&feats));
}

/// Continuity: the shipped model, scored on Blind-Estate v1
/// (a training surface). The rules-only run must reproduce
/// WO-M05's floor (27/154, 15 wrong). What the combined run
/// must show depends on the shipped state: an enabled head
/// beats the floor within the wrong-retirement tolerance; a
/// default-disabled head (the gate-failure state) changes
/// nothing by default, and its opt-in run still respects the
/// tolerance it was calibrated under.
#[test]
fn v1_continuity_matches_shipped_state() {
    let model_path = concat!(env!("CARGO_MANIFEST_DIR"), "/model/change-head-v1.json");
    let head: TrainedHead =
        serde_json::from_str(&std::fs::read_to_string(model_path).expect("model file")).unwrap();
    let set_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../blind-estate/v1/test.json"
    );
    let scenarios = load(set_path).unwrap();
    let rules = run_set(&scenarios, &engine(), None);
    assert_eq!(rules.correct, 27, "rules floor must reproduce WO-M05");
    assert_eq!(rules.wrong_retirements, 15);
    let combined = run_set(&scenarios, &engine(), Some(&head));
    if head.default_enabled {
        assert!(
            combined.correct > rules.correct,
            "enabled head: combined recall {} must beat rules {}",
            combined.correct,
            rules.correct
        );
        assert!(
            combined.wrong_retirements <= rules.wrong_retirements + 2,
            "combined wrong {} vs rules {}",
            combined.wrong_retirements,
            rules.wrong_retirements
        );
    } else {
        assert_eq!(combined.correct, rules.correct);
        assert_eq!(combined.wrong_retirements, rules.wrong_retirements);
        assert_eq!(combined.head_decisions, 0, "a disabled head must not fire by default");
        let optin = run_set_forced(&scenarios, &engine(), &head);
        assert!(
            optin.wrong_retirements <= rules.wrong_retirements + 2,
            "opt-in wrong {} vs rules {}",
            optin.wrong_retirements,
            rules.wrong_retirements
        );
    }
}
