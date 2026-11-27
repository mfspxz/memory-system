//! The bleed-free bench protocol, shared by training and
//! scoring: statements one at a time, date order, only chain
//! heads are candidates, views built exactly as WO-M05's
//! scorer built them (mneme-filter labels, possessive-subject
//! extraction, all statements Claimed). Keeping the view
//! construction identical is what makes the head's training
//! distribution identical to its inference distribution, and
//! the combined run comparable to the rules-only run.

use crate::{feature_vector, feature_vector2, is_review_case, HeadVerdict, Sample, TrainedHead};
use mneme_bench::dataset::{ingest_order, load_set, replaced_ever, truth_pairs, Scenario};
use mneme_conflict::{ConflictEngine, Decision, FactView, PairDecision};
use mneme_filter::{filter, FilterConfig, Kind, Labels};
use mneme_spine::AssertionState;
use std::collections::BTreeSet;
use std::time::Instant;

pub fn load(path: &str) -> Result<Vec<Scenario>, String> {
    load_set(path)
}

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

pub fn view_of(stmt: &mneme_bench::dataset::Statement) -> FactView {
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

/// One escalated pair with everything the head and the
/// calibrator need, owned.
pub struct EscalationCase {
    pub decision: PairDecision,
    pub new: FactView,
    pub old: FactView,
    /// Gold: the new statement replaces the old one.
    pub label: bool,
}

impl EscalationCase {
    pub fn sample(&self) -> Sample {
        Sample {
            features: feature_vector(&self.decision.inputs, &self.decision.rule, &self.new, &self.old),
            label: self.label,
            inputs_sha256: self.decision.inputs.inputs_sha256.clone(),
        }
    }
}

/// Run the protocol over a set and collect every pair the
/// rules escalated, labelled by gold. The rules' own
/// retirements happen along the way (heads evolve exactly as
/// in the scored runs), so the collected escalations are the
/// ones inference would actually route to the head.
pub fn collect_escalations(scenarios: &[Scenario], engine: &ConflictEngine) -> Vec<EscalationCase> {
    let mut out = Vec::new();
    for sc in scenarios {
        let truth = truth_pairs(sc);
        let mut heads: Vec<FactView> = Vec::new();
        for stmt in ingest_order(sc) {
            let new = view_of(stmt);
            let decisions = engine.decide_all(&new, &heads);
            let mut duplicate = false;
            for d in &decisions {
                match d.decision {
                    Decision::Escalate => {
                        let old = heads
                            .iter()
                            .find(|h| h.id == d.receipt.old_id)
                            .expect("decision names a head")
                            .clone();
                        out.push(EscalationCase {
                            label: truth.contains(&(d.receipt.old_id.clone(), stmt.id.clone())),
                            decision: d.clone(),
                            new: new.clone(),
                            old,
                        });
                    }
                    Decision::Supersede => {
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
    }
    out
}

/// One case the head may decide, from either channel: a
/// rules escalation (`review: false`) or a WO-M09B review
/// case (`review: true` — a change-shaped pair the rules
/// settled Coexist). Owned, like `EscalationCase`.
pub struct HeadCase {
    pub decision: PairDecision,
    pub new: FactView,
    pub old: FactView,
    /// Gold: the new statement replaces the old one.
    pub label: bool,
    pub review: bool,
}

impl HeadCase {
    pub fn sample_v2(&self) -> Sample {
        Sample {
            features: feature_vector2(&self.decision.inputs, &self.decision.rule, &self.new, &self.old),
            label: self.label,
            inputs_sha256: self.decision.inputs.inputs_sha256.clone(),
        }
    }
}

/// Run the protocol over a set and collect every case a v2
/// head may decide — escalations and review cases — labelled
/// by gold. Collection follows the same convention as
/// `collect_escalations`: heads evolve under the rules only
/// (the head's own retirements do not feed back into
/// collection), so the collected cases are the ones inference
/// would route, modulo the head-evolution effects the
/// full-protocol calibration runs exist to capture.
pub fn collect_cases(scenarios: &[Scenario], engine: &ConflictEngine) -> Vec<HeadCase> {
    let mut out = Vec::new();
    for sc in scenarios {
        let truth = truth_pairs(sc);
        let mut heads: Vec<FactView> = Vec::new();
        for stmt in ingest_order(sc) {
            let new = view_of(stmt);
            let decisions = engine.decide_all(&new, &heads);
            let mut duplicate = false;
            for d in &decisions {
                let review = if d.decision == Decision::Escalate {
                    false
                } else if is_review_case(d) {
                    true
                } else {
                    continue;
                };
                let old = heads
                    .iter()
                    .find(|h| h.id == d.receipt.old_id)
                    .expect("decision names a head")
                    .clone();
                out.push(HeadCase {
                    label: truth.contains(&(d.receipt.old_id.clone(), stmt.id.clone())),
                    decision: d.clone(),
                    new: new.clone(),
                    old,
                    review,
                });
            }
            for d in &decisions {
                match d.decision {
                    Decision::Supersede => {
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
    }
    out
}

/// Aggregate score of one full protocol run over a set.
#[derive(Debug, Default, Clone)]
pub struct SetScore {
    pub truth_pairs: u64,
    pub predicted: u64,
    pub correct: u64,
    pub wrong_retirements: u64,
    pub false_pairs: u64,
    pub escalations: u64,
    pub head_supersede: u64,
    pub head_supersede_correct: u64,
    pub head_supersede_wrong: u64,
    pub head_coexist: u64,
    pub head_abstain: u64,
    pub head_guard_refusals: u64,
    pub head_time_ns: u128,
    pub head_decisions: u64,
    /// WO-M09B review channel: cases routed, decisions made,
    /// and the channel's own verdict tallies (supersede
    /// counts are post-keep-one, like the head's).
    pub reviews: u64,
    pub review_decisions: u64,
    pub review_supersede: u64,
    pub review_supersede_correct: u64,
    pub review_supersede_wrong: u64,
    pub review_coexist: u64,
    pub review_abstain: u64,
}

/// Run the protocol over a set. With `head: None` — or with a
/// head whose `default_enabled` is false — this is the
/// rules-only run (WO-M05's scorer semantics): a gate-failed
/// head changes nothing by default. With an enabled head,
/// escalations are disciplined by it under the keep-one
/// discipline: per new statement, at most one head retirement
/// stands — the highest-probability proposal, ties to the
/// lowest old id; the rest revert to abstention. (The rules'
/// own anchor discipline, applied to the head.) A v2 head
/// additionally decides WO-M09B review cases, whose
/// proposals join the same keep-one pool; a v1 head's run is
/// byte-identical to WO-M09.
pub fn run_set(scenarios: &[Scenario], engine: &ConflictEngine, head: Option<&TrainedHead>) -> SetScore {
    let active = head.filter(|h| h.default_enabled);
    run_set_impl(scenarios, engine, active)
}

/// Like `run_set`, but the head fires even when its
/// `default_enabled` is false — the explicit opt-in path,
/// used by calibration and by callers who choose the head
/// with its measured record in front of them.
pub fn run_set_forced(scenarios: &[Scenario], engine: &ConflictEngine, head: &TrainedHead) -> SetScore {
    run_set_impl(scenarios, engine, Some(head))
}

fn run_set_impl(scenarios: &[Scenario], engine: &ConflictEngine, head: Option<&TrainedHead>) -> SetScore {
    let mut total = SetScore::default();
    for sc in scenarios {
        let truth = truth_pairs(sc);
        let replaced = replaced_ever(sc);
        let mut heads: Vec<FactView> = Vec::new();
        let mut predicted: BTreeSet<(String, String)> = BTreeSet::new();
        for stmt in ingest_order(sc) {
            let new = view_of(stmt);
            let decisions = engine.decide_all(&new, &heads);
            // Head proposals for this statement, from both
            // channels: (old_id, probability_milli, is_review).
            let mut proposals: Vec<(String, u32, bool)> = Vec::new();
            if let Some(h) = head {
                for d in &decisions {
                    if d.decision == Decision::Escalate {
                        total.escalations += 1;
                        let old = heads
                            .iter()
                            .find(|x| x.id == d.receipt.old_id)
                            .expect("decision names a head");
                        let t0 = Instant::now();
                        let hd = h.decide2(d, &new, old);
                        total.head_time_ns += t0.elapsed().as_nanos();
                        total.head_decisions += 1;
                        if hd.guard.is_some() {
                            total.head_guard_refusals += 1;
                        }
                        match hd.verdict {
                            HeadVerdict::Supersede => {
                                proposals.push((d.receipt.old_id.clone(), hd.probability_milli, false));
                            }
                            HeadVerdict::Coexist => total.head_coexist += 1,
                            HeadVerdict::Abstain => total.head_abstain += 1,
                        }
                    }
                }
                // WO-M09B review channel: v2 heads only. A v1
                // head's run is byte-identical to WO-M09 —
                // decide2 would abstain on every review case
                // anyway, and the routing itself stays off.
                if h.is_v2() {
                    for d in &decisions {
                        if is_review_case(d) {
                            total.reviews += 1;
                            let old = heads
                                .iter()
                                .find(|x| x.id == d.receipt.old_id)
                                .expect("decision names a head");
                            let t0 = Instant::now();
                            let hd = h.decide2(d, &new, old);
                            total.head_time_ns += t0.elapsed().as_nanos();
                            total.review_decisions += 1;
                            if hd.guard.is_some() {
                                total.head_guard_refusals += 1;
                            }
                            match hd.verdict {
                                HeadVerdict::Supersede => {
                                    proposals.push((d.receipt.old_id.clone(), hd.probability_milli, true));
                                }
                                HeadVerdict::Coexist => total.review_coexist += 1,
                                HeadVerdict::Abstain => total.review_abstain += 1,
                            }
                        }
                    }
                }
                // Keep-one discipline, spanning both channels:
                // at most one head retirement per new statement
                // (highest probability, ties to the lowest old
                // id); demoted proposals revert to abstention.
                if proposals.len() > 1 {
                    proposals.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                    for p in &proposals[1..] {
                        if p.2 {
                            total.review_abstain += 1;
                        } else {
                            total.head_abstain += 1;
                        }
                    }
                    proposals.drain(1..);
                }
            } else {
                total.escalations += decisions
                    .iter()
                    .filter(|d| d.decision == Decision::Escalate)
                    .count() as u64;
            }
            let mut duplicate = false;
            for d in &decisions {
                match d.decision {
                    Decision::Supersede => {
                        predicted.insert((d.receipt.old_id.clone(), stmt.id.clone()));
                        heads.retain(|h| h.id != d.receipt.old_id);
                    }
                    Decision::Duplicate => duplicate = true,
                    _ => {}
                }
            }
            for (old_id, _, is_review) in &proposals {
                let pair = (old_id.clone(), stmt.id.clone());
                let is_correct = truth.contains(&pair);
                if is_correct {
                    total.head_supersede_correct += 1;
                } else {
                    total.head_supersede_wrong += 1;
                }
                total.head_supersede += 1;
                if *is_review {
                    total.review_supersede += 1;
                    if is_correct {
                        total.review_supersede_correct += 1;
                    } else {
                        total.review_supersede_wrong += 1;
                    }
                }
                predicted.insert(pair);
                heads.retain(|h| &h.id != old_id);
            }
            if !duplicate {
                heads.push(new);
            }
        }
        total.truth_pairs += truth.len() as u64;
        total.predicted += predicted.len() as u64;
        total.correct += predicted.intersection(&truth).count() as u64;
        total.wrong_retirements += predicted
            .iter()
            .filter(|(old, _)| !replaced.contains(old))
            .count() as u64;
        total.false_pairs += predicted.difference(&truth).count() as u64;
    }
    total
}
