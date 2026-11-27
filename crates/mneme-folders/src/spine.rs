//! Spine adapter: derive folder facts from a [`Spine`]'s
//! chain heads (read-only), and file new assertions through
//! the folder-scoped conflict layer.
//!
//! Reading is the adapter's primary act: [`head_facts`]
//! rebuilds the folder-layer view of every live chain head
//! from the spine, so membership can be derived — and
//! re-derived under changed definitions — without the
//! spine being written to at all. Derivation holds no
//! state in the spine and appends no receipts; the
//! redefinition acceptance test proves the chain is
//! untouched by it.
//!
//! Filing ([`file_with_folders`]) mirrors the conflict
//! adapter's discipline with the folder rule applied: a
//! `Duplicate` decision suppresses a plain filing (but
//! cannot veto a decided supersession — WO-FIX-6); the first
//! *effective* supersession (engine supersession that the
//! folder rule lets stand) goes through the spine's own
//! receipted supersession; a blocked supersession files
//! the newcomer alongside — both facts stand, and the
//! block is in the returned outcomes for the caller to
//! receipt.

use crate::{decide_all_scoped, FolderDefSet, FolderFact, ScopedOutcome};
use mneme_conflict::spine::{head_views, view_of_input};
use mneme_conflict::{ConflictEngine, Decision};
use mneme_filter::FilterConfig;
use mneme_spine::{AssertionInput, Spine, SpineError};
use ref_graph_store::Assertion;

/// The folder-layer facts of every live chain head at
/// `at_ms`. Read-only: the spine is borrowed mutably only
/// because its lookup API is; nothing is filed, appended,
/// or receipted by this call.
pub fn head_facts(
    spine: &mut Spine,
    at_ms: i64,
    filter_config: &FilterConfig,
) -> Result<Vec<FolderFact>, SpineError> {
    let views = head_views(spine, at_ms, filter_config)?;
    Ok(views.iter().map(FolderFact::from_view).collect())
}

/// The outcome of filing through the folder-scoped layer.
#[derive(Debug)]
pub struct FolderFileOutcome {
    /// The filed assertion; `None` when a `Duplicate`
    /// decision suppressed the filing.
    pub filed: Option<Assertion>,
    /// Old assertion ids actually superseded (at most one:
    /// the first effective supersession is applied; any
    /// further effective supersessions are returned in
    /// `outcomes` for the caller to chain, exactly as the
    /// conflict adapter leaves them).
    pub superseded: Vec<String>,
    /// Every scoped pair outcome, with the engine decision
    /// preserved and the folder rule's verdict applied.
    pub outcomes: Vec<ScopedOutcome>,
}

/// File a new assertion through the folder-scoped conflict
/// layer: decide it against every live chain head under
/// folder scope, apply the first effective supersession
/// via the spine's receipted transition, otherwise file
/// alongside. Blocked supersessions retire nothing.
pub fn file_with_folders(
    spine: &mut Spine,
    engine: &ConflictEngine,
    defs: &FolderDefSet,
    input: &AssertionInput,
    at_ms: i64,
    close_at_ms: i64,
    ts: &str,
    filter_config: &FilterConfig,
) -> Result<FolderFileOutcome, SpineError> {
    let new_view = view_of_input(spine, input, filter_config);
    let heads = head_views(spine, at_ms, filter_config)?;
    let outcomes = decide_all_scoped(engine, defs, &new_view, &heads);

    let first_supersede = outcomes
        .iter()
        .find(|o| o.effective == Decision::Supersede)
        .map(|o| o.decision.receipt.old_id.clone());
    // WO-FIX-6 (demo §13 defect 3.1): a Duplicate outcome
    // suppresses a plain filing, but it cannot veto an
    // effective supersession the scoped layer has decided —
    // a successor that arrived as traffic first duplicates
    // against its own already-filed copy while superseding
    // its predecessor, and the old any-Duplicate early
    // return left the predecessor un-supersedable.
    if first_supersede.is_none()
        && outcomes
            .iter()
            .any(|o| o.decision.decision == Decision::Duplicate)
    {
        return Ok(FolderFileOutcome {
            filed: None,
            superseded: Vec::new(),
            outcomes,
        });
    }
    match first_supersede {
        Some(old_id) => {
            let sup = spine.supersede(&old_id, input, close_at_ms, ts)?;
            Ok(FolderFileOutcome {
                filed: Some(sup.successor),
                superseded: vec![old_id],
                outcomes,
            })
        }
        None => {
            let a = spine.file_assertion(input, ts)?;
            Ok(FolderFileOutcome {
                filed: Some(a),
                superseded: Vec::new(),
                outcomes,
            })
        }
    }
}
