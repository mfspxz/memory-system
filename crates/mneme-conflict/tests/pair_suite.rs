//! The pair suite: every guard has a named test from the
//! failure class it exists to kill (SPEC WO-M05 acceptance).
//! FactViews are constructed directly — they are the engine's
//! input contract (the write path builds them from filter
//! labels + spine standing).

use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, FactView, DONOR_CONFLICT_FLOOR,
    DONOR_DUPLICATE_JACCARD,
};
use mneme_filter::{Cardinality, Kind};
use mneme_spine::AssertionState;

fn engine() -> ConflictEngine {
    ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    })
}

fn fact(id: &str, text: &str) -> FactView {
    FactView {
        id: id.to_string(),
        text: text.to_string(),
        subject: Some("user".to_string()),
        scope: Some("user".to_string()),
        actor: Some("user".to_string()),
        topic: None,
        slot: None,
        kind: Kind::Fact,
        cardinality: Some(Cardinality::Single),
        safety: false,
        state: AssertionState::Claimed,
        valid_from_ms: Some(1_000),
    }
}

fn slotted(id: &str, text: &str, slot: &str) -> FactView {
    let mut f = fact(id, text);
    f.slot = Some(slot.to_string());
    f
}

// ── Duplicate suppression ───────────────────────────────────────────────────

#[test]
fn duplicate_restatement_suppressed() {
    let e = engine();
    let old = fact("o1", "My phone number is 555 0134");
    let new = fact("n1", "my phone number is 555 0134.");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Duplicate);
    assert_eq!(d.rule, "duplicate_restatement");
    assert!(d.inputs.restates);
}

#[test]
fn digit_only_change_is_not_a_restatement() {
    // "Postgres 16" → "Postgres 17": the digit IS the fact.
    assert!(!ConflictEngine::restates(
        "I use Postgres 17 for the project database",
        "I use Postgres 16 for the project database"
    ));
    let e = engine();
    let old = fact("o1", "I use Postgres 16 for the project database");
    let new = fact("n1", "I use Postgres 17 for the project database");
    let d = e.decide(&new, &old);
    // Not a duplicate, and with no change wording the rules
    // do not retire on overlap alone either.
    assert_ne!(d.decision, Decision::Duplicate);
    assert_eq!(d.decision, Decision::Escalate);
    // With change wording, the anchor carries it.
    let new2 = fact("n2", "I switched the project database to Postgres 17");
    let d2 = e.decide(&new2, &old);
    assert_eq!(d2.decision, Decision::Supersede);
    assert_eq!(d2.rule, "anchor_transition");
}

#[test]
fn swapped_content_words_are_not_a_restatement() {
    assert!(!ConflictEngine::restates(
        "Ben gave Ana the red book on Tuesday",
        "Ana gave Ben the red book on Tuesday"
    ));
    let e = engine();
    let old = fact("o1", "Ana gave Ben the red book on Tuesday");
    let new = fact("n1", "Ben gave Ana the red book on Tuesday");
    let d = e.decide(&new, &old);
    // Identical token sets, different facts: near-tie, retire
    // neither (margin rule).
    assert_eq!(d.decision, Decision::Escalate);
    assert_eq!(d.rule, "margin_near_tie");
}

// ── Slot conflicts ──────────────────────────────────────────────────────────

#[test]
fn slot_transition_supersedes() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Supersede);
    assert_eq!(d.rule, "slot_transition");
}

#[test]
fn slot_change_without_transition_escalates() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let new = slotted("n1", "My primary card is a Mastercard", "primary_card");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Escalate);
    assert_eq!(d.rule, "slot_change_unsettled");
}

#[test]
fn multi_valued_slot_coexists() {
    let e = engine();
    let mut old = slotted("o1", "I have a dog named Rex", "pet");
    old.cardinality = Some(Cardinality::Multi);
    let mut new = slotted("n1", "I have a cat named Miso", "pet");
    new.cardinality = Some(Cardinality::Multi);
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "multi_valued_slot");
}

// ── Identity guards ─────────────────────────────────────────────────────────

#[test]
fn different_subject_coexists() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let mut new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    new.subject = Some("brother".to_string());
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "different_subject");
}

#[test]
fn different_scope_coexists() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let mut new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    new.scope = Some("project-x".to_string());
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "different_scope");
}

#[test]
fn different_actor_coexists() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let mut new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    new.actor = Some("ana".to_string());
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "different_actor");
}

// ── Additive / accessory / event guards ─────────────────────────────────────

#[test]
fn additive_marker_blocks_supersession() {
    // The donor's measured class: a second pickup spot is a
    // parallel acquisition, not a replacement of the main one.
    let e = engine();
    let old = slotted(
        "o1",
        "My main regular pickup spot is the Aquabus dock on Hornby Street",
        "pickup_spot",
    );
    let new = slotted(
        "n1",
        "Got a second regular pickup spot now, the Seawall kiosk by Coal Harbour",
        "pickup_spot",
    );
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "additive_marker");
}

#[test]
fn accessory_guard_blocks_supersession() {
    let e = engine();
    let old = slotted("o1", "My phone is an iPhone 12", "phone");
    let new = slotted("n1", "I switched my phone case to a red leather one", "phone");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "accessory_guard");
}

#[test]
fn events_never_retire_and_are_never_retired() {
    let e = engine();
    let old = slotted("o1", "I live in a condo downtown", "residence");
    let mut new = slotted("n1", "I moved to a house in Burnaby", "residence");
    new.kind = Kind::Event;
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "event_never_retires");
    // And the mirror: a standing fact never retires an event.
    let mut old_event = slotted("o2", "I moved to a condo downtown", "residence");
    old_event.kind = Kind::Event;
    let new_fact = slotted("n2", "I live in a house in Burnaby now", "residence");
    let d2 = e.decide(&new_fact, &old_event);
    assert_eq!(d2.decision, Decision::Coexist);
    assert_eq!(d2.rule, "event_never_retires");
}

// ── Safety rules ────────────────────────────────────────────────────────────

#[test]
fn event_pair_with_change_shape_escalates() {
    // A standing fact narrated with a weekday in it (the
    // filter labels weekday mentions Event) still never
    // retires — but a full change shape routes to the head
    // instead of coexisting silently.
    let mut old = fact("e1", "My rate is $28 an hour, paid every Friday");
    old.kind = Kind::Event;
    let mut new = fact("e2", "My rate went up to $31 an hour, paid every Friday");
    new.kind = Kind::Event;
    let d = engine().decide(&new, &old);
    assert_eq!(d.decision, Decision::Escalate);
    assert_eq!(d.rule, "event_change_suspected");
}

#[test]
fn safety_retirement_without_reversal_is_refused() {
    // ACCEPTANCE: a wrong-retirement attempt against a
    // proven safety fact, refused, with the refusal carrying
    // its receipt.
    let e = engine();
    let mut old = slotted("o1", "My medication is aspirin every morning", "medication");
    old.safety = true;
    old.state = AssertionState::Proven;
    let new = slotted("n1", "I switched my medication to ibuprofen", "medication");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::RefuseRetirement);
    assert_eq!(d.rule, "safety_reversal_required");
    // The refusal is receipted against the pair's inputs.
    let p = d.receipt.payload();
    assert_eq!(p["kind"], "conflict_decision");
    assert_eq!(p["decision"], "refuse_retirement");
    assert_eq!(p["rule"], "safety_reversal_required");
    assert_eq!(p["inputs_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(p["old_id"], "o1");
    assert_eq!(p["new_id"], "n1");
}

#[test]
fn safety_reversal_naming_the_item_supersedes() {
    let e = engine();
    let mut old = slotted("o1", "Zack is allergic to shellfish", "allergy");
    old.safety = true;
    old.cardinality = Some(Cardinality::Multi);
    let new = slotted("n1", "Zack is no longer allergic to shellfish", "allergy");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Supersede);
    assert_eq!(d.rule, "safety_reversal");
    assert!(d.inputs.reversal_names_item);
}

#[test]
fn safety_fact_ignores_unrelated_pairs() {
    let e = engine();
    let mut old = slotted("o1", "Zack is allergic to shellfish", "allergy");
    old.safety = true;
    let new = fact("n1", "The ferry to Victoria takes two hours");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Coexist);
    assert_eq!(d.rule, "safety_unrelated");
}

// ── Wrong-retirement protection ─────────────────────────────────────────────

#[test]
fn proven_retirement_without_evidence_is_refused() {
    // ACCEPTANCE: the newcomer contradicts a proven fact on
    // its slot, with change wording but no shared anchor and
    // no overlap — the evidence a proven retirement demands.
    let e = engine();
    let mut old = slotted("o1", "My primary card is a Visa", "primary_card");
    old.state = AssertionState::Proven;
    let new = slotted("n1", "I switched to the blue one", "primary_card");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::RefuseRetirement);
    assert_eq!(d.rule, "proven_evidence_guard");
}

#[test]
fn same_shape_against_unproven_fact_escalates() {
    let e = engine();
    let old = slotted("o1", "My primary card is a Visa", "primary_card");
    let new = slotted("n1", "I switched to the blue one", "primary_card");
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::Escalate);
    assert_eq!(d.rule, "insufficient_evidence");
}

#[test]
fn unknown_newcomer_never_retires_a_proven_fact() {
    let e = engine();
    let mut old = slotted("o1", "My primary card is a Visa", "primary_card");
    old.state = AssertionState::Proven;
    let mut new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    new.state = AssertionState::Unknown;
    let d = e.decide(&new, &old);
    assert_eq!(d.decision, Decision::RefuseRetirement);
    assert_eq!(d.rule, "proven_state_guard");
}

// ── Determinism ─────────────────────────────────────────────────────────────

#[test]
fn determinism_byte_identical_across_runs() {
    let live = vec![
        slotted("o1", "My primary card is a Visa", "primary_card"),
        slotted("o2", "I use Postgres 16 for the project database", "database"),
        fact("o3", "Ana gave Ben the red book on Tuesday"),
    ];
    let new = slotted(
        "n1",
        "I switched my primary card to a Mastercard",
        "primary_card",
    );
    let run = || {
        let e = engine();
        e.decide_all(&new, &live)
            .iter()
            .map(|d| serde_json::to_string(&d.receipt).unwrap())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(run(), run());
    // And across engine instances with the same config.
    let e2 = engine();
    let d = e2.decide(&new, &live[0]);
    assert_eq!(d.inputs.inputs_sha256.len(), 64);
    assert_eq!(
        d.receipt.inputs_sha256,
        engine().decide(&new, &live[0]).receipt.inputs_sha256
    );
}
