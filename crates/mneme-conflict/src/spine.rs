//! Spine adapter: prepare conflict candidates from a
//! [`Spine`]'s chain heads and apply decisions through the
//! spine's own transitions.
//!
//! Candidate preparation reads only: standing assertions at
//! the caller's instant (`lookup_current` — lineage-resolved
//! chain heads; a retired fact is never a candidate, SPEC
//! §1.3 step 8), each rebuilt as a [`FactView`] from its raw
//! record (the verbatim text the assertion cites) and the
//! filter's labels for that text.
//!
//! Applying is the caller's act, receipted by the spine
//! itself: a `Supersede` decision becomes `Spine::supersede`
//! (which files the successor and closes the old interval in
//! one receipted transition); anything else files the new
//! assertion alongside the old. `Duplicate` files nothing —
//! the old assertion already says it. Decision receipts are
//! returned for the caller to append to its own chain; this
//! adapter appends nothing of its own.

use crate::{ConflictEngine, Decision, FactView, PairDecision};
use mneme_filter::{filter, FilterConfig, Labels};
use mneme_spine::{AssertionInput, Spine, SpineError};
use ref_graph_store::Assertion;

fn labels_for(text: &str, filter_config: &FilterConfig) -> Labels {
    match filter(text, filter_config) {
        mneme_filter::Verdict::Accepted(a) => a.labels,
        // A stored statement the filter would refuse today
        // (directive-shaped history) still gets a view: no
        // topic/slot, standing fact, no safety flag.
        mneme_filter::Verdict::Rejected(_) => Labels {
            topic: None,
            slot: None,
            kind: mneme_filter::Kind::Fact,
            cardinality: None,
            safety: false,
        },
    }
}

fn raw_id_of(provenance: &str) -> Option<&str> {
    provenance.strip_prefix("raw:")?.split('#').next()
}

fn term_text(t: &ref_graph_store::Term) -> String {
    match t {
        ref_graph_store::Term::Node { id } => id.clone(),
        ref_graph_store::Term::Literal { value } => match value {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        },
    }
}

/// Rebuild a fact view for one stored assertion: verbatim
/// text from its cited raw record, labels from the filter,
/// subject/state/validity from the assertion itself,
/// actor/scope from the raw record.
pub fn view_of(
    spine: &Spine,
    assertion: &Assertion,
    filter_config: &FilterConfig,
) -> FactView {
    let (text, actor, scope) = match raw_id_of(&assertion.provenance)
        .and_then(|id| spine.get_raw(id))
    {
        Some(rec) => (
            String::from_utf8_lossy(&rec.text).into_owned(),
            Some(rec.speaker.clone()),
            Some(rec.scope.clone()),
        ),
        None => (
            format!(
                "{} {} {}",
                term_text(&assertion.subject),
                assertion.predicate,
                term_text(&assertion.object)
            ),
            None,
            None,
        ),
    };
    let labels = labels_for(&text, filter_config);
    FactView {
        id: assertion.id.clone(),
        text,
        subject: assertion.subject.as_node().map(|s| s.to_string()),
        scope,
        actor,
        topic: labels.topic,
        slot: labels.slot,
        kind: labels.kind,
        cardinality: labels.cardinality,
        safety: labels.safety,
        state: assertion.state,
        valid_from_ms: assertion.valid_from_ms,
    }
}

/// The fact view a not-yet-filed assertion input would have.
pub fn view_of_input(
    spine: &Spine,
    input: &AssertionInput,
    filter_config: &FilterConfig,
) -> FactView {
    let (text, actor, scope) = match spine.get_raw(&input.raw_id) {
        Some(rec) => (
            String::from_utf8_lossy(&rec.text).into_owned(),
            Some(rec.speaker.clone()),
            Some(rec.scope.clone()),
        ),
        None => (String::new(), None, None),
    };
    let labels = labels_for(&text, filter_config);
    FactView {
        id: String::new(),
        text,
        subject: Some(input.subject.clone()),
        scope,
        actor,
        topic: labels.topic,
        slot: labels.slot,
        kind: labels.kind,
        cardinality: labels.cardinality,
        safety: labels.safety,
        state: input.state,
        valid_from_ms: input.valid_from_ms,
    }
}

/// All live chain heads as fact views, at `at_ms`.
pub fn head_views(
    spine: &mut Spine,
    at_ms: i64,
    filter_config: &FilterConfig,
) -> Result<Vec<FactView>, SpineError> {
    let heads = spine.lookup_current(at_ms)?;
    Ok(heads.iter().map(|a| view_of(spine, a, filter_config)).collect())
}

/// The outcome of filing through the conflict engine.
#[derive(Debug)]
pub struct FileOutcome {
    /// The filed assertion; `None` when a `Duplicate`
    /// decision suppressed the filing (the old assertion
    /// already says it) or nothing could be filed.
    pub filed: Option<Assertion>,
    /// Old assertion ids actually superseded, in decision
    /// order.
    pub superseded: Vec<String>,
    /// Every pair decision, with its receipt.
    pub decisions: Vec<PairDecision>,
}

/// File a new assertion through the engine: decide it against
/// every live chain head, apply the first `Supersede`
/// decision via the spine's receipted supersession (further
/// `Supersede` decisions are returned in `decisions` for the
/// caller to chain — each names its old id), otherwise file
/// alongside. A `Duplicate` decision suppresses a plain
/// filing, but cannot veto a decided supersession (WO-FIX-7).
pub fn file_with_conflict(
    spine: &mut Spine,
    engine: &ConflictEngine,
    input: &AssertionInput,
    at_ms: i64,
    close_at_ms: i64,
    ts: &str,
    filter_config: &FilterConfig,
) -> Result<FileOutcome, SpineError> {
    let new_view = view_of_input(spine, input, filter_config);
    let heads = head_views(spine, at_ms, filter_config)?;
    let decisions = engine.decide_all(&new_view, &heads);

    let first_supersede = decisions
        .iter()
        .find(|d| d.decision == Decision::Supersede)
        .map(|d| d.receipt.old_id.clone());
    // WO-FIX-7 (the untreated twin named in the WO-FIX-6
    // receipt; demo §13 defect 3.1's shape, one layer down):
    // a Duplicate decision suppresses a plain filing, but it
    // cannot veto a decided supersession — a successor that
    // arrived as traffic first duplicates against its own
    // already-filed copy while superseding its predecessor,
    // and the old any-Duplicate early return left the
    // predecessor un-supersedable through this adapter.
    if first_supersede.is_none()
        && decisions.iter().any(|d| d.decision == Decision::Duplicate)
    {
        return Ok(FileOutcome {
            filed: None,
            superseded: Vec::new(),
            decisions,
        });
    }
    match first_supersede {
        Some(old_id) => {
            let sup = spine.supersede(&old_id, input, close_at_ms, ts)?;
            Ok(FileOutcome {
                filed: Some(sup.successor),
                superseded: vec![old_id],
                decisions,
            })
        }
        None => {
            let a = spine.file_assertion(input, ts)?;
            Ok(FileOutcome {
                filed: Some(a),
                superseded: Vec::new(),
                decisions,
            })
        }
    }
}
