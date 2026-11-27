//! mneme-head — MNEME C8, the change head (WO-M09).
//!
//! The rules layer (mneme-conflict, WO-M05) decides what it
//! provably can and escalates the rest. This crate is the
//! trained head that disciplines those escalations: a logistic
//! classifier over a fixed, deterministic feature vector built
//! from the pair's classified inputs (the same payload the
//! DecisionReceipt binds: Jaccard, anchors, markers, state
//! pair, overlap) plus the escalation rule that routed the
//! pair here.
//!
//! Band discipline (SPEC §1.3 step 9, WO-M09 brief):
//! - probability below the band → the head abstains; the rules
//!   verdict stands (the pair stays escalated, nothing is
//!   retired);
//! - probability at or above the band top → the head decides
//!   Supersede;
//! - probability inside the band → the head decides: Supersede
//!   at or above the band midpoint, Coexist below it.
//!
//! Guard composition (the head never overrides the guards):
//! a head Supersede is refused — downgraded to abstention —
//! whenever WO-M05's proven/safety guards would refuse the
//! same retirement: a safety fact without a naming reversal,
//! an Unknown-state newcomer against a Proven fact, or a
//! Proven fact without the guard's evidence (a shared anchor
//! or floor-clearing overlap). The head also only ever sees
//! pairs the rules escalated; every other rules verdict is
//! final.
//!
//! WO-M09B adds a second, wider jurisdiction for v2 heads
//! (`decide2`): the review channel. The WO-M09 diagnosis
//! showed the remaining recall does not live in the
//! escalation channel — on Blind-Estate v1 only 6 of 127
//! missed gold changes ever escalated, while 98 were settled
//! Coexist by three rules (no_conflict, event_never_retires,
//! multi_valued_slot) over genuinely changed values. A v2
//! head may therefore also decide those review cases
//! (`is_review_case`), on a wider feature vector that feeds
//! the rules' own signals to the head (the deciding rule,
//! the channel, the per-side event bits, interactions). The
//! band semantics and guard composition are shared with the
//! escalation channel (`decide_scored`); the rules engine is
//! untouched, and a v1 head's behavior is byte-identical to
//! WO-M09.
//!
//! Training surfaces are caller-named data files (the donor
//! dev split and Blind-Estate v1). Nothing in this crate reads
//! a frozen gate set for training or calibration. Training is
//! full-batch gradient descent from a zero init with a fixed
//! schedule — the same samples always produce byte-identical
//! weights.

pub mod protocol;

use mneme_conflict::{Decision, FactView, PairDecision, PairInputs};
use mneme_filter::{Cardinality, Kind};
use mneme_spine::AssertionState;
use serde::{Deserialize, Serialize};

/// The escalation rules mneme-conflict can route to the head,
/// in fixed one-hot order.
pub const ESCALATION_RULES: [&str; 6] = [
    "event_change_suspected",
    "slot_change_unsettled",
    "overlap_unsettled",
    "margin_near_tie",
    "insufficient_evidence",
    "anchor_shadowed",
];

/// The Coexist rules whose pairs the WO-M09B review channel
/// may route to a v2 head, in fixed one-hot order. These are
/// the rules the WO-M09B diagnosis measured swallowing gold
/// changes (v1: no_conflict 61, event_never_retires 28,
/// multi_valued_slot 9 of 127 missed). Guard verdicts
/// (additive, accessory, subject/scope/actor, safety) are
/// protections, not uncertainty, and are never routed.
pub const REVIEW_RULES: [&str; 3] = [
    "event_never_retires",
    "no_conflict",
    "multi_valued_slot",
];

/// Feature count: 20 pair features + 6 rule one-hots.
pub const N_FEATURES: usize = 26;

/// Feature count of the v2 vector (WO-M09B): the 26 v1
/// features in their frozen order, then 14 appended — the
/// review-rule one-hots, the review-channel bit, the
/// per-side event bits, and interaction features over the
/// same deterministic inputs (transition × anchor, anchor
/// density, discriminating asymmetry, attribute × transition,
/// same-slot × different-value, the mid-Jaccard band,
/// event × different-value, multi × transition).
pub const N_FEATURES_V2: usize = 40;

/// The v2 feature order. The first 26 names are
/// `FEATURE_NAMES` verbatim — a v1 model's weights keep
/// their meaning, and the appended features are exactly the
/// rule signals the v1 vector could not express.
pub const FEATURE_NAMES_V2: [&str; N_FEATURES_V2] = [
    "jaccard",
    "shared_anchor_count",
    "attribute_anchor",
    "transition",
    "additive",
    "accessory",
    "restates",
    "reversal_names_item",
    "same_slot",
    "temporal_overlap",
    "different_value",
    "new_discriminating_count",
    "old_discriminating_count",
    "old_state_proven",
    "old_state_unknown",
    "new_state_unknown",
    "new_state_proven",
    "old_safety",
    "either_event",
    "either_multi",
    "rule_event_change_suspected",
    "rule_slot_change_unsettled",
    "rule_overlap_unsettled",
    "rule_margin_near_tie",
    "rule_insufficient_evidence",
    "rule_anchor_shadowed",
    "rule_event_never_retires",
    "rule_no_conflict",
    "rule_multi_valued_slot",
    "review_channel",
    "old_is_event",
    "new_is_event",
    "transition_x_shared_anchor",
    "anchor_density",
    "discriminating_asymmetry",
    "attribute_anchor_x_transition",
    "same_slot_x_different_value",
    "jaccard_band_mid",
    "event_x_different_value",
    "multi_x_transition",
];

/// Is this pair a review-channel case? A pair the rules
/// settled as Coexist under one of the measured
/// change-swallowing rules, carrying a genuinely changed
/// value (both sides hold discriminating tokens). Everything
/// else the rules settled stays settled.
pub fn is_review_case(d: &PairDecision) -> bool {
    d.decision == Decision::Coexist
        && REVIEW_RULES.contains(&d.rule.as_str())
        && !d.inputs.new_discriminating.is_empty()
        && !d.inputs.old_discriminating.is_empty()
}

/// Build the fixed feature vector for one classified pair.
/// Every component lies in [0, 1]; the order is frozen — a
/// trained model's weights are meaningless under any other
/// order, and `FEATURE_NAMES` is the record of it.
pub const FEATURE_NAMES: [&str; N_FEATURES] = [
    "jaccard",
    "shared_anchor_count",
    "attribute_anchor",
    "transition",
    "additive",
    "accessory",
    "restates",
    "reversal_names_item",
    "same_slot",
    "temporal_overlap",
    "different_value",
    "new_discriminating_count",
    "old_discriminating_count",
    "old_state_proven",
    "old_state_unknown",
    "new_state_unknown",
    "new_state_proven",
    "old_safety",
    "either_event",
    "either_multi",
    "rule_event_change_suspected",
    "rule_slot_change_unsettled",
    "rule_overlap_unsettled",
    "rule_margin_near_tie",
    "rule_insufficient_evidence",
    "rule_anchor_shadowed",
];

fn bit(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

pub fn feature_vector(inputs: &PairInputs, rule: &str, new: &FactView, old: &FactView) -> Vec<f64> {
    let mut v = vec![
        inputs.jaccard_milli as f64 / 1000.0,
        (inputs.shared_anchor_tokens.len().min(5)) as f64 / 5.0,
        bit(inputs.attribute_anchor),
        bit(inputs.transition),
        bit(inputs.additive),
        bit(inputs.accessory),
        bit(inputs.restates),
        bit(inputs.reversal_names_item),
        bit(inputs.same_slot),
        bit(inputs.temporal_overlap),
        bit(!inputs.new_discriminating.is_empty() && !inputs.old_discriminating.is_empty()),
        (inputs.new_discriminating.len().min(8)) as f64 / 8.0,
        (inputs.old_discriminating.len().min(8)) as f64 / 8.0,
        bit(old.state == AssertionState::Proven),
        bit(old.state == AssertionState::Unknown),
        bit(new.state == AssertionState::Unknown),
        bit(new.state == AssertionState::Proven),
        bit(old.safety),
        bit(new.kind == Kind::Event || old.kind == Kind::Event),
        bit(new.cardinality == Some(Cardinality::Multi)
            || old.cardinality == Some(Cardinality::Multi)),
    ];
    for r in ESCALATION_RULES {
        v.push(bit(rule == r));
    }
    debug_assert_eq!(v.len(), N_FEATURES);
    v
}

/// Build the v2 feature vector: the v1 vector verbatim
/// (same 26 components, same order), then the appended
/// rule-signal and interaction features of
/// `FEATURE_NAMES_V2`. Every component lies in [0, 1] and is
/// a deterministic function of the same classified inputs —
/// no new NLP, no new data.
pub fn feature_vector2(inputs: &PairInputs, rule: &str, new: &FactView, old: &FactView) -> Vec<f64> {
    let mut v = feature_vector(inputs, rule, new, old);
    let shared = inputs.shared_anchor_tokens.len() as f64;
    let n_disc = inputs.new_discriminating.len() as f64;
    let o_disc = inputs.old_discriminating.len() as f64;
    let different_value = !inputs.new_discriminating.is_empty()
        && !inputs.old_discriminating.is_empty();
    let either_event = new.kind == Kind::Event || old.kind == Kind::Event;
    let either_multi = new.cardinality == Some(Cardinality::Multi)
        || old.cardinality == Some(Cardinality::Multi);
    // Review-rule one-hots + the channel bit. The channel bit
    // is the review-case shape (a review rule over a changed
    // value); the head's jurisdiction check itself lives in
    // `is_review_case`, which also requires the Coexist
    // verdict this function cannot see.
    for r in REVIEW_RULES {
        v.push(bit(rule == r));
    }
    v.push(bit(REVIEW_RULES.contains(&rule) && different_value));
    v.push(bit(old.kind == Kind::Event));
    v.push(bit(new.kind == Kind::Event));
    // Interaction features (deterministic selection from the
    // WO-M09B DeepSeek variant proposals, each verified
    // computable from the inputs above).
    v.push(bit(inputs.transition) * (shared / 2.0).min(1.0));
    v.push(shared / (shared + n_disc + o_disc).max(1.0));
    v.push((n_disc - o_disc).abs() / (n_disc + o_disc).max(1.0));
    v.push(bit(inputs.attribute_anchor) * bit(inputs.transition));
    v.push(bit(inputs.same_slot) * bit(different_value));
    v.push(bit((300..=700).contains(&inputs.jaccard_milli)));
    v.push(bit(either_event) * bit(different_value));
    v.push(bit(either_multi) * bit(inputs.transition));
    debug_assert_eq!(v.len(), N_FEATURES_V2);
    v
}

/// One labelled escalation: the feature vector, the gold
/// verdict (true = the new fact replaces the old one), and
/// the pair's input hash for provenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    pub features: Vec<f64>,
    pub label: bool,
    pub inputs_sha256: String,
}

/// Caller-supplied head policy. No `Default`: the band and
/// the evidence floor are policy, stated by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeadConfig {
    /// Below this probability the head abstains.
    pub band_lo: f64,
    /// At or above this probability the head decides Supersede.
    pub band_hi: f64,
    /// The conflict floor the proven-evidence guard reads
    /// (the same value the rules engine was configured with).
    pub conflict_floor: f64,
}

/// Caller-supplied training schedule. No `Default`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainConfig {
    pub epochs: usize,
    pub learning_rate: f64,
    pub l2: f64,
    /// Loss weight on positive (gold change) samples; 1.0 is
    /// unweighted. Rare-positive problems state their weight
    /// here rather than hiding it in the trainer.
    pub positive_weight: f64,
}

/// What the head says about one escalated pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadVerdict {
    /// Below the band, or a guard refused the retirement:
    /// the rules verdict stands (pair stays escalated).
    Abstain,
    /// The head retires the old fact in favour of the new one.
    Supersede,
    /// The head settles the pair as coexisting.
    Coexist,
}

impl HeadVerdict {
    pub fn code(&self) -> &'static str {
        match self {
            HeadVerdict::Abstain => "abstain",
            HeadVerdict::Supersede => "supersede",
            HeadVerdict::Coexist => "coexist",
        }
    }
}

/// The head's answer, with the probability that produced it
/// (milliunits, so receipts are byte-stable).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeadDecision {
    pub verdict: HeadVerdict,
    pub probability_milli: u32,
    /// The guard that refused a would-be retirement, when one
    /// did (`safety_reversal_required`, `proven_state_guard`,
    /// `proven_evidence_guard` — the WO-M05 rule names).
    pub guard: Option<String>,
}

/// A trained head: logistic weights (index 0 is the
/// intercept, 1..=N_FEATURES follow `FEATURE_NAMES`), the
/// calibrated band policy, and the training provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainedHead {
    pub weights: Vec<f64>,
    pub config: HeadConfig,
    /// Whether the head fires by default. A head that failed
    /// its pre-registered gate ships with this `false`: callers
    /// must opt in explicitly to use it, and the default
    /// combined system is then exactly the rules system.
    pub default_enabled: bool,
    pub provenance: HeadProvenance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeadProvenance {
    /// Training set files, caller-named, with sha256 of each
    /// file's bytes at training time.
    pub training_sets: Vec<(String, String)>,
    pub samples: usize,
    pub positives: usize,
    /// Calibration record: the combined system's (correct,
    /// wrong-retirement) totals on the training sets at the
    /// chosen band, from full protocol runs.
    pub calibration_correct: usize,
    pub calibration_wrong: usize,
}

fn sigmoid(z: f64) -> f64 {
    if z >= 0.0 {
        1.0 / (1.0 + (-z).exp())
    } else {
        let e = z.exp();
        e / (1.0 + e)
    }
}

impl TrainedHead {
    pub fn probability(&self, features: &[f64]) -> f64 {
        let mut z = self.weights[0];
        for (w, x) in self.weights[1..].iter().zip(features.iter()) {
            z += w * x;
        }
        sigmoid(z)
    }

    /// A v2 head carries `N_FEATURES_V2 + 1` weights. Only a
    /// v2 head may decide review cases, and only through
    /// `decide2`; a v1 head's behavior is unchanged by the
    /// review channel's existence.
    pub fn is_v2(&self) -> bool {
        self.weights.len() == N_FEATURES_V2 + 1
    }

    /// Decide one pair the rules escalated. Any other rules
    /// decision is not the head's to touch and yields Abstain.
    pub fn decide(&self, d: &PairDecision, new: &FactView, old: &FactView) -> HeadDecision {
        if d.decision != Decision::Escalate {
            return HeadDecision {
                verdict: HeadVerdict::Abstain,
                probability_milli: 0,
                guard: None,
            };
        }
        let features = feature_vector(&d.inputs, &d.rule, new, old);
        self.decide_scored(d, new, old, &features)
    }

    /// The WO-M09B entry point: escalations and review cases,
    /// scored on the v2 feature vector. A v1 head delegates
    /// to `decide` exactly (review cases abstain — the v1
    /// head never fires outside the escalation channel). A
    /// pair that is neither an escalation nor a review case
    /// is settled and yields Abstain.
    pub fn decide2(&self, d: &PairDecision, new: &FactView, old: &FactView) -> HeadDecision {
        if !self.is_v2() {
            return self.decide(d, new, old);
        }
        if d.decision != Decision::Escalate && !is_review_case(d) {
            return HeadDecision {
                verdict: HeadVerdict::Abstain,
                probability_milli: 0,
                guard: None,
            };
        }
        let features = feature_vector2(&d.inputs, &d.rule, new, old);
        self.decide_scored(d, new, old, &features)
    }

    /// Band semantics + guard composition over a prepared
    /// feature vector — the single scored path both `decide`
    /// and `decide2` run, so the two channels can never drift
    /// apart in discipline.
    fn decide_scored(
        &self,
        d: &PairDecision,
        new: &FactView,
        old: &FactView,
        features: &[f64],
    ) -> HeadDecision {
        let milli = |p: f64| (p * 1000.0).round() as u32;
        let p = self.probability(features);
        let cfg = &self.config;
        let raw = if p < cfg.band_lo {
            HeadVerdict::Abstain
        } else if p >= cfg.band_hi {
            HeadVerdict::Supersede
        } else if p >= (cfg.band_lo + cfg.band_hi) / 2.0 {
            HeadVerdict::Supersede
        } else {
            HeadVerdict::Coexist
        };
        if raw != HeadVerdict::Supersede {
            return HeadDecision {
                verdict: raw,
                probability_milli: milli(p),
                guard: None,
            };
        }
        // Guard composition: the head's retirement must carry
        // at least the evidence WO-M05's guards demand of the
        // rules. A refused retirement downgrades to abstention
        // (the pair stays escalated for the verifier), never
        // to a quieter verdict.
        let inp = &d.inputs;
        let guard = if old.safety && !inp.reversal_names_item {
            Some("safety_reversal_required")
        } else if old.state == AssertionState::Proven && new.state == AssertionState::Unknown {
            Some("proven_state_guard")
        } else if old.state == AssertionState::Proven
            && inp.shared_anchor_tokens.is_empty()
            && (inp.jaccard_milli as f64 / 1000.0) < cfg.conflict_floor
        {
            Some("proven_evidence_guard")
        } else {
            None
        };
        match guard {
            Some(g) => HeadDecision {
                verdict: HeadVerdict::Abstain,
                probability_milli: milli(p),
                guard: Some(g.to_string()),
            },
            None => HeadDecision {
                verdict: HeadVerdict::Supersede,
                probability_milli: milli(p),
                guard: None,
            },
        }
    }
}

/// Train the logistic weights by full-batch gradient descent
/// on weighted log-loss with L2 shrinkage (intercept
/// unpenalized). Zero init, fixed schedule. Samples are first
/// sorted into a canonical order (input hash, label,
/// features), so the same sample SET produces byte-identical
/// weights whatever order the caller collected them in —
/// float addition is not associative, and an unsorted batch
/// sum would drift in the last ulp with collection order.
pub fn train_weights(samples_in: &[Sample], cfg: &TrainConfig) -> Vec<f64> {
    // The weight vector's width follows the samples' feature
    // width (26 for v1 samples, 40 for v2), so one trainer
    // serves both feature generations; for uniform v1
    // samples the result is identical to the fixed-width
    // original. Mixed widths are a caller bug and are
    // refused loudly rather than silently zip-truncated.
    let n = samples_in
        .first()
        .map(|s| s.features.len())
        .unwrap_or(N_FEATURES);
    assert!(
        samples_in.iter().all(|s| s.features.len() == n),
        "all training samples must share one feature width"
    );
    let mut w = vec![0.0f64; n + 1];
    if samples_in.is_empty() {
        return w;
    }
    let mut samples: Vec<Sample> = samples_in.to_vec();
    samples.sort_by(|a, b| {
        a.inputs_sha256
            .cmp(&b.inputs_sha256)
            .then(a.label.cmp(&b.label))
            .then(a.features.iter().zip(b.features.iter()).fold(
                std::cmp::Ordering::Equal,
                |ord, (x, y)| ord.then(x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)),
            ))
    });
    let samples = &samples[..];
    let total_weight: f64 = samples
        .iter()
        .map(|s| if s.label { cfg.positive_weight } else { 1.0 })
        .sum();
    for _ in 0..cfg.epochs {
        let mut grad = vec![0.0f64; w.len()];
        for s in samples {
            let sw = if s.label { cfg.positive_weight } else { 1.0 };
            let mut z = w[0];
            for (wi, x) in w[1..].iter().zip(s.features.iter()) {
                z += wi * x;
            }
            let err = sw * (sigmoid(z) - if s.label { 1.0 } else { 0.0 });
            grad[0] += err;
            for (g, x) in grad[1..].iter_mut().zip(s.features.iter()) {
                *g += err * x;
            }
        }
        w[0] -= cfg.learning_rate * grad[0] / total_weight;
        for i in 1..w.len() {
            let shrink = cfg.l2 * w[i];
            w[i] -= cfg.learning_rate * (grad[i] / total_weight + shrink);
        }
    }
    w
}
