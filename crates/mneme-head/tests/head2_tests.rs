//! WO-M09B tests: the review predicate, the v2 feature
//! vector's extension discipline, decide2's delegation for
//! v1 heads, band semantics and guard composition on the
//! review channel.
//!
//! Drafted by DeepSeek (pin deepseek/deepseek-chat, served
//! deepseek-flash) under a fixed API spec; verified and
//! corrected by the WO-M09B lane (Kind::Fact, explicit
//! HeadConfig/HeadProvenance construction — neither has a
//! Default in this estate).

use mneme_conflict::{
    Decision, DecisionReceipt, FactView, PairDecision, PairInputs, DONOR_CONFLICT_FLOOR,
};
use mneme_head::{
    feature_vector, feature_vector2, is_review_case, HeadConfig, HeadProvenance, HeadVerdict,
    TrainedHead, N_FEATURES, N_FEATURES_V2, REVIEW_RULES,
};
use mneme_filter::Kind;
use mneme_spine::AssertionState;

fn fact(
    id: &str,
    text: &str,
    kind: Kind,
    state: AssertionState,
    safety: bool,
) -> FactView {
    FactView {
        id: id.to_string(),
        text: text.to_string(),
        subject: None,
        scope: None,
        actor: None,
        topic: None,
        slot: None,
        kind,
        cardinality: None,
        safety,
        state,
        valid_from_ms: None,
    }
}

fn inputs(
    jaccard_milli: u32,
    shared_anchor_tokens: Vec<String>,
    attribute_anchor: bool,
    transition: bool,
    additive: bool,
    accessory: bool,
    restates: bool,
    reversal_names_item: bool,
    same_slot: bool,
    new_discriminating: Vec<String>,
    old_discriminating: Vec<String>,
    temporal_overlap: bool,
    inputs_sha256: String,
) -> PairInputs {
    PairInputs {
        jaccard_milli,
        shared_anchor_tokens,
        attribute_anchor,
        transition,
        additive,
        accessory,
        restates,
        reversal_names_item,
        same_slot,
        new_discriminating,
        old_discriminating,
        temporal_overlap,
        inputs_sha256,
    }
}

fn pair_decision(
    decision: Decision,
    rule: &str,
    new_id: &str,
    old_id: &str,
    inp: PairInputs,
) -> PairDecision {
    let receipt = DecisionReceipt {
        new_id: new_id.to_string(),
        old_id: old_id.to_string(),
        decision,
        rule: rule.to_string(),
        inputs_sha256: inp.inputs_sha256.clone(),
        jaccard_milli: inp.jaccard_milli,
        shared_anchor: !inp.shared_anchor_tokens.is_empty(),
        transition: inp.transition,
    };
    PairDecision {
        decision,
        rule: rule.to_string(),
        inputs: inp,
        receipt,
    }
}

fn review_inputs() -> PairInputs {
    inputs(
        100,
        vec!["anchor".to_string()],
        false,
        false,
        false,
        false,
        false,
        false,
        true,
        vec!["new".to_string()],
        vec!["old".to_string()],
        true,
        "sha-review".to_string(),
    )
}

fn escalation_inputs() -> PairInputs {
    inputs(
        200,
        vec!["anchor".to_string()],
        false,
        true,
        false,
        false,
        false,
        true,
        true,
        vec!["new".to_string()],
        vec!["old".to_string()],
        true,
        "sha-escalation".to_string(),
    )
}

fn flat_head_v1() -> TrainedHead {
    TrainedHead {
        weights: vec![0.0; N_FEATURES + 1],
        config: HeadConfig {
            band_lo: 0.3,
            band_hi: 0.45,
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

fn flat_head_v2(band_lo: f64, band_hi: f64) -> TrainedHead {
    TrainedHead {
        weights: vec![0.0; N_FEATURES_V2 + 1],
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
fn review_predicate_selects_only_named_coexist_rules() {
    for rule in REVIEW_RULES {
        let pd = pair_decision(
            Decision::Coexist,
            rule,
            "new",
            "old",
            review_inputs(),
        );
        assert!(is_review_case(&pd), "rule {} should be review case", rule);
    }

    let additive = pair_decision(
        Decision::Coexist,
        "additive_marker",
        "new",
        "old",
        review_inputs(),
    );
    assert!(!is_review_case(&additive));

    let mut empty_new = review_inputs();
    empty_new.new_discriminating = Vec::new();
    let pd_empty = pair_decision(
        Decision::Coexist,
        "no_conflict",
        "new",
        "old",
        empty_new,
    );
    assert!(!is_review_case(&pd_empty));

    let escalate = pair_decision(
        Decision::Escalate,
        "no_conflict",
        "new",
        "old",
        review_inputs(),
    );
    assert!(!is_review_case(&escalate));
}

#[test]
fn feature_vector2_extends_v1_without_moving_it() {
    let new_fact = fact("new", "new text", Kind::Fact, AssertionState::Claimed, false);
    let old_fact = fact("old", "old text", Kind::Fact, AssertionState::Claimed, false);

    let esc = pair_decision(
        Decision::Escalate,
        "slot_change_unsettled",
        "new",
        "old",
        escalation_inputs(),
    );
    let v1 = feature_vector(&esc.inputs, &esc.rule, &new_fact, &old_fact);
    let v2 = feature_vector2(&esc.inputs, &esc.rule, &new_fact, &old_fact);
    assert_eq!(v1.len(), N_FEATURES);
    assert_eq!(v2.len(), N_FEATURES_V2);
    for i in 0..N_FEATURES {
        assert_eq!(v1[i], v2[i], "mismatch at index {}", i);
    }
    assert_eq!(v2[29], 0.0);

    let rev = pair_decision(
        Decision::Coexist,
        "no_conflict",
        "new",
        "old",
        review_inputs(),
    );
    let v2r = feature_vector2(&rev.inputs, &rev.rule, &new_fact, &old_fact);
    assert_eq!(v2r.len(), N_FEATURES_V2);
    assert_eq!(v2r[26], 0.0);
    assert_eq!(v2r[27], 1.0);
    assert_eq!(v2r[28], 0.0);
    assert_eq!(v2r[29], 1.0);
}

#[test]
fn v1_head_decide2_matches_decide() {
    let head = flat_head_v1();
    let new_fact = fact("new", "new text", Kind::Fact, AssertionState::Claimed, false);
    let old_fact = fact("old", "old text", Kind::Fact, AssertionState::Claimed, false);
    let pd = pair_decision(
        Decision::Coexist,
        "no_conflict",
        "new",
        "old",
        review_inputs(),
    );
    let d1 = head.decide(&pd, &new_fact, &old_fact);
    let d2 = head.decide2(&pd, &new_fact, &old_fact);
    assert_eq!(d1.verdict, HeadVerdict::Abstain);
    assert_eq!(d2.verdict, HeadVerdict::Abstain);
    assert_eq!(d1.verdict, d2.verdict);
    assert_eq!(d1.probability_milli, d2.probability_milli);
    assert_eq!(d1.guard, d2.guard);
}

#[test]
fn v2_head_decides_review_cases_with_band_semantics() {
    let new_fact = fact("new", "new text", Kind::Fact, AssertionState::Claimed, false);
    let old_fact = fact("old", "old text", Kind::Fact, AssertionState::Claimed, false);
    let pd = pair_decision(
        Decision::Coexist,
        "no_conflict",
        "new",
        "old",
        review_inputs(),
    );

    let high = flat_head_v2(0.6, 0.9);
    let dh = high.decide2(&pd, &new_fact, &old_fact);
    assert_eq!(dh.verdict, HeadVerdict::Abstain);

    let low = flat_head_v2(0.3, 0.45);
    let dl = low.decide2(&pd, &new_fact, &old_fact);
    assert_eq!(dl.verdict, HeadVerdict::Supersede);

    let mid = flat_head_v2(0.45, 0.9);
    let dm = mid.decide2(&pd, &new_fact, &old_fact);
    assert_eq!(dm.verdict, HeadVerdict::Coexist);
}

#[test]
fn v2_review_supersede_respects_safety_guard() {
    let head = flat_head_v2(0.3, 0.45);
    let new_fact = fact("new", "new text", Kind::Fact, AssertionState::Claimed, false);
    let old_fact = fact("old", "old text", Kind::Fact, AssertionState::Claimed, true);
    let mut inp = review_inputs();
    inp.reversal_names_item = false;
    let pd = pair_decision(Decision::Coexist, "no_conflict", "new", "old", inp);
    let d = head.decide2(&pd, &new_fact, &old_fact);
    assert_eq!(d.verdict, HeadVerdict::Abstain);
    assert_eq!(d.guard.as_deref(), Some("safety_reversal_required"));
}

#[test]
fn v2_head_still_abstains_on_settled_nonreview_pairs() {
    let head = flat_head_v2(0.3, 0.45);
    let new_fact = fact("new", "new text", Kind::Fact, AssertionState::Claimed, false);
    let old_fact = fact("old", "old text", Kind::Fact, AssertionState::Claimed, false);

    let sup = pair_decision(
        Decision::Supersede,
        "slot_change_unsettled",
        "new",
        "old",
        escalation_inputs(),
    );
    let ds = head.decide2(&sup, &new_fact, &old_fact);
    assert_eq!(ds.verdict, HeadVerdict::Abstain);

    let add = pair_decision(
        Decision::Coexist,
        "additive_marker",
        "new",
        "old",
        review_inputs(),
    );
    let da = head.decide2(&add, &new_fact, &old_fact);
    assert_eq!(da.verdict, HeadVerdict::Abstain);
}