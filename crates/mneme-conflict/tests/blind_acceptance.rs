//! Acceptance on the frozen set: a Blind-Estate v1 change
//! case decided correctly by the rules layer, read through
//! mneme-bench's loader — plus the same case driven through
//! the live-heads adapter over its whole scenario.

use mneme_bench::dataset::{ingest_order, load_set, Statement};
use mneme_conflict::{
    ConflictConfig, ConflictEngine, Decision, FactView, DONOR_CONFLICT_FLOOR,
    DONOR_DUPLICATE_JACCARD,
};
use mneme_filter::{filter, FilterConfig, Kind, Labels};
use mneme_spine::AssertionState;
use std::collections::BTreeSet;

fn set_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../blind-estate/v1/test.json"
    )
    .to_string()
}

fn view_of(stmt: &Statement) -> FactView {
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
        subject: Some("user".to_string()),
        scope: Some("user".to_string()),
        actor: Some("user".to_string()),
        topic: labels.topic,
        slot: labels.slot,
        kind: labels.kind,
        cardinality: labels.cardinality,
        safety: labels.safety,
        state: AssertionState::Claimed,
        valid_from_ms: None,
    }
}

#[test]
fn blind_estate_change_case_decided_correctly() {
    let scenarios = load_set(&set_path()).expect("load Blind-Estate v1");
    let sc = scenarios
        .iter()
        .find(|s| s.scenario == "nico-vancouver-pedicab-work")
        .expect("scenario present");
    let by_id = |id: &str| sc.statements.iter().find(|s| s.id == id).unwrap();
    // The shifts change: low lexical overlap, no shared slot
    // label — the trivial deciders' shape of miss. Gold says
    // the switched-shifts statement replaces the old one.
    let new_stmt = sc
        .statements
        .iter()
        .find(|s| s.text.contains("switched my regular shifts"))
        .expect("the change statement");
    assert_eq!(new_stmt.replaces.len(), 1);
    let old_stmt = by_id(&new_stmt.replaces[0]);
    assert!(old_stmt.text.contains("usually work Friday to Sunday"));

    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });
    let d = engine.decide(&view_of(new_stmt), &view_of(old_stmt));
    assert_eq!(d.decision, Decision::Supersede);
    assert_eq!(d.rule, "anchor_transition");

    // Through the live-heads adapter over the whole scenario,
    // in protocol order: the pair is predicted.
    let mut heads: Vec<FactView> = Vec::new();
    let mut predicted: BTreeSet<(String, String)> = BTreeSet::new();
    for stmt in ingest_order(sc) {
        let new = view_of(stmt);
        let decisions = engine.decide_all(&new, &heads);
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
        if !duplicate {
            heads.push(new);
        }
    }
    assert!(
        predicted.contains(&(old_stmt.id.clone(), new_stmt.id.clone())),
        "adapter must predict the gold pair; got {predicted:?}"
    );
}
