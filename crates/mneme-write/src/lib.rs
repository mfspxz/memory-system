//! mneme-write — MNEME WO-M06: extraction lanes (C5) + the
//! validation gate (C6). SPEC §1.3 steps 6–7, §1.7.
//!
//! The write path's second half. A raw record that survived
//! the filter (WO-M03) is handed to an extraction lane; the
//! lane PROPOSES assertions; every proposal passes
//! deterministic validation before mneme-spine files it:
//!
//! * **Span citation** — the proposal's cited span must
//!   slice the raw record's bytes to exactly its claimed
//!   quote. A proposal that cannot cite its span does not
//!   exist: it is rejected, with the rejection receipted in
//!   the outcome (a payload the caller chains, the
//!   mneme-filter pattern).
//! * **Schema** — subject / predicate / object / quote all
//!   non-empty; the spine constructs the provenance
//!   (`raw:<id>#<span>`) itself.
//! * **State assignment** — ternary, deterministic:
//!   tool/web-sourced → `unknown` (+ quarantine flag);
//!   first-person user statements → `claimed`;
//!   extractor inferences → `claimed`. Extraction never
//!   assigns `proven`, and never exceeds the caller's
//!   state ceiling.
//! * **Scope check** — WO-A01's gate (mneme-gate), per
//!   Amendment 01 §A5.5: the scope check is the gate, not a
//!   local re-implementation. The pipeline builds the
//!   caller policy from its config and asks the gate for
//!   every filing; a denial rejects the proposal with the
//!   gate's reason and trace.
//!
//! Lanes, in measured order (SPEC §1.3.6): the pinned model
//! lane over org-035; the deterministic rule-splitter as
//! fallback (the only lane that runs when models are down);
//! whole-record storage (no proposals — the raw truth is
//! kept, nothing is filed). Mutations happen only inside
//! the memory system's own store: this crate writes through
//! mneme-spine and nothing else.

pub mod eval;
pub mod model;
pub mod splitter;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use mneme_filter::{filter, FilterConfig, RejectReason, Verdict};
use mneme_gate::{GateDecision, GateRequest, MemoryGate, ScopeAsk};
use mneme_raw::{NewRawRecord, RawRecord, SourceKind};
use mneme_spine::{AssertionInput, IngestOutcome, Spine, SpineError};
use ref_graph_store::{State, Term};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub use model::{ModelCallInfo, ModelExtractor};
pub use splitter::{RuleSplitter, SplitterConfig};

/// Which lane produced a set of proposals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneKind {
    Model,
    RuleSplitter,
    /// No lane produced proposals; the raw record stands
    /// alone (SPEC §1.3.6 lane c, the floor).
    WholeRecord,
}

/// One extraction proposal, as a lane emits it. `span` is a
/// byte range claimed against the text the lane was given;
/// `span_text` is the verbatim quote the fact rests on. The
/// validator re-derives the span against the raw record and
/// verifies the bytes — a lane's claimed range is a hint,
/// never evidence.
#[derive(Debug, Clone, PartialEq)]
pub struct RawProposal {
    /// The extracted fact, as one statement.
    pub text: String,
    pub subject: String,
    /// Slot/predicate hint; the pipeline fills it from the
    /// filter's labels when the lane leaves it open.
    pub predicate: Option<String>,
    /// The assertion's object value.
    pub object_text: String,
    /// The verbatim quote this fact cites.
    pub span_text: String,
    pub span: (usize, usize),
}

/// An extraction lane. Lanes propose; they never file.
pub trait Extractor {
    fn lane(&self) -> LaneKind;
    fn extract(&self, text: &str, speaker: &str) -> Result<Vec<RawProposal>, ExtractError>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExtractError {
    /// The lane itself failed (transport, provider, config).
    Lane(String),
    /// The lane answered, but its answer could not be parsed.
    BadModelOutput(String),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtractError::Lane(m) => write!(f, "extraction lane failed: {m}"),
            ExtractError::BadModelOutput(m) => write!(f, "bad model output: {m}"),
        }
    }
}

impl std::error::Error for ExtractError {}

/// Primary lane with a deterministic fallback: when the
/// primary errors, the fallback runs and the switch is
/// recorded — degraded operation is loud, never silent
/// (SPEC §1.8: model lanes down → rule-splitter alone).
pub struct FallbackExtractor {
    primary: Box<dyn Extractor>,
    fallback: Box<dyn Extractor>,
    fell_back: Arc<AtomicBool>,
    last_lane: std::cell::RefCell<LaneKind>,
}

impl FallbackExtractor {
    pub fn new(primary: Box<dyn Extractor>, fallback: Box<dyn Extractor>) -> Self {
        let lane = primary.lane();
        FallbackExtractor {
            primary,
            fallback,
            fell_back: Arc::new(AtomicBool::new(false)),
            last_lane: std::cell::RefCell::new(lane),
        }
    }

    /// True when the most recent extraction ran on the
    /// fallback lane.
    pub fn fell_back(&self) -> bool {
        self.fell_back.load(Ordering::SeqCst)
    }
}

impl Extractor for FallbackExtractor {
    fn lane(&self) -> LaneKind {
        *self.last_lane.borrow()
    }

    fn extract(&self, text: &str, speaker: &str) -> Result<Vec<RawProposal>, ExtractError> {
        match self.primary.extract(text, speaker) {
            Ok(props) => {
                self.fell_back.store(false, Ordering::SeqCst);
                *self.last_lane.borrow_mut() = self.primary.lane();
                Ok(props)
            }
            Err(_) => {
                let props = self.fallback.extract(text, speaker)?;
                self.fell_back.store(true, Ordering::SeqCst);
                *self.last_lane.borrow_mut() = self.fallback.lane();
                Ok(props)
            }
        }
    }
}

// ---------------------------------------------------------------------
// Caller configuration. All policy is data (estate doctrine):
// no Default impls, no baked presets.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct WriteConfig {
    /// The writer grant's state ceiling: extraction never
    /// files above this state.
    pub max_state: State,
    /// Scopes this writer may file into (the grant's scopes,
    /// restated by the caller; the gate enforces its own
    /// copy — this list is the pipeline's fail-fast mirror).
    pub allowed_scopes: Vec<String>,
    /// Gate layer name for write asks (e.g. "semantic").
    pub layer: String,
}

fn state_rank(s: State) -> u8 {
    match s {
        State::Unknown => 0,
        State::Claimed => 1,
        State::Proven => 2,
    }
}

fn state_name(s: State) -> &'static str {
    match s {
        State::Unknown => "unknown",
        State::Claimed => "claimed",
        State::Proven => "proven",
    }
}

/// State names at or below a ceiling, for the gate policy.
fn states_at_or_below(ceiling: State) -> Vec<&'static str> {
    [State::Unknown, State::Claimed, State::Proven]
        .into_iter()
        .filter(|s| state_rank(*s) <= state_rank(ceiling))
        .map(state_name)
        .collect()
}

/// Ternary state assignment (SPEC §1.3.7). Deterministic:
/// the record's source kind and the statement's voice decide,
/// nothing else. Tool/web/agent-output sources enter as
/// `unknown`; a first-person user statement is `claimed`;
/// an inference is `claimed`. `proven` is never assigned
/// here — promotion is a separate, receipted act.
pub fn assign_state(source_kind: SourceKind, first_person: bool) -> State {
    match source_kind {
        SourceKind::Tool | SourceKind::Web => State::Unknown,
        _ => {
            let _ = first_person;
            State::Claimed
        }
    }
}

/// Quarantine (SPEC §1.7): tool/web-sourced assertions enter
/// quarantined — returned only when nothing else answers,
/// and marked. The flag rides the outcome and the filing
/// record; the state (`unknown`) is what the store carries.
pub fn is_quarantined(source_kind: SourceKind) -> bool {
    matches!(source_kind, SourceKind::Tool | SourceKind::Web)
}

// ---------------------------------------------------------------------
// The WO-A01 gate as the scope check (Amendment 01 §A5.5).
// ---------------------------------------------------------------------

/// A scope check backed by mneme-gate. Holds the caller's
/// gate, grant handle, identity chain, and layer; builds the
/// caller policy per ask from the write config. Every check
/// is one gate presentation (unique nonce), so every filing
/// carries a gate trace.
pub struct GateScopeCheck<B: ref_credential_broker::CredentialBackend> {
    gate: MemoryGate<B>,
    handle_id: String,
    chain: mneme_gate::IdentityChain,
    layer: String,
    nonce_prefix: String,
    counter: u64,
}

impl<B: ref_credential_broker::CredentialBackend> GateScopeCheck<B> {
    pub fn new(
        gate: MemoryGate<B>,
        handle_id: impl Into<String>,
        chain: mneme_gate::IdentityChain,
        layer: impl Into<String>,
        nonce_prefix: impl Into<String>,
    ) -> Self {
        GateScopeCheck {
            gate,
            handle_id: handle_id.into(),
            chain,
            layer: layer.into(),
            nonce_prefix: nonce_prefix.into(),
            counter: 0,
        }
    }

    pub fn gate(&mut self) -> &mut MemoryGate<B> {
        &mut self.gate
    }

    /// The caller policy for one write ask: human terminus,
    /// unexpired grant, the grant's own scopes contain the
    /// asked scope, the grant's layers contain the layer, the
    /// op is write, and the asked state is at or below the
    /// write config's ceiling. All thresholds are caller
    /// data assembled per ask — the gate ships none of it.
    fn policy(scope: &str, layer: &str, ceiling: State) -> Value {
        json!({
            "on_empty": "deny",
            "on_missing_input": "fail",
            "gates": [
                {"name": "CHAIN", "predicates": [
                    {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
                {"name": "EXPIRY", "predicates": [
                    {"input": "grant_expired", "op": "eq", "threshold": false}]},
                {"name": "SCOPE", "predicates": [
                    {"input": "grant_scopes", "op": "contains", "threshold": scope},
                    {"input": "grant_layers", "op": "contains", "threshold": layer},
                    {"input": "op_requested", "op": "eq", "threshold": "write"},
                    {"input": "state_requested", "op": "in",
                     "threshold": states_at_or_below(ceiling)}]}
            ]
        })
    }

    /// Ask the gate whether this writer may file `state`
    /// into `scope`. Ok carries the gate's trace hash.
    pub fn check(
        &mut self,
        scope: &str,
        state: State,
        ceiling: State,
        now_ms: i64,
    ) -> Result<String, GateDenial> {
        self.counter += 1;
        let req = GateRequest {
            handle_id: self.handle_id.clone(),
            chain: self.chain.clone(),
            ask: ScopeAsk {
                scope: scope.to_string(),
                layer: self.layer.clone(),
                op: "write".to_string(),
                state: state_name(state).to_string(),
            },
            nonce: format!("{}-{}", self.nonce_prefix, self.counter),
            now_ms,
        };
        let policy = Self::policy(scope, &self.layer.clone(), ceiling);
        match self.gate.decide(&req, &policy) {
            GateDecision::Allow { trace_sha256, .. } => Ok(trace_sha256),
            GateDecision::Deny {
                reason,
                trace_sha256,
                ..
            } => Err(GateDenial {
                reason: serde_json::to_string(&reason)
                    .unwrap_or_else(|_| "gate denial".to_string()),
                trace_sha256,
            }),
        }
    }
}

/// A gate refusal, carried into the proposal rejection.
#[derive(Debug, Clone, PartialEq)]
pub struct GateDenial {
    pub reason: String,
    pub trace_sha256: Option<String>,
}

// ---------------------------------------------------------------------
// Validation (C6) and its outcomes.
// ---------------------------------------------------------------------

/// Why a proposal was rejected. Every rejection is
/// receipted in the outcome; none is silently dropped.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RejectCode {
    /// The cited span does not slice the raw record to the
    /// claimed quote (out of bounds, or different bytes).
    SpanMismatch { span: String },
    /// A required field was empty.
    EmptyField { field: String },
    /// The filter refused the proposal's statement (e.g. it
    /// is an instruction to the assistant, not a fact).
    FilterRejected { reason: String },
    /// The record's scope is outside the writer's scopes.
    ScopeNotGranted { scope: String },
    /// The WO-A01 gate denied the write.
    GateDenied { reason: String },
    /// The assigned state exceeds the caller's ceiling.
    StateCeiling { state: String },
    /// The spine refused the filing.
    StoreRefused { detail: String },
}

/// One rejected proposal + its receipt payload. The payload
/// is the record the caller appends to its receipt chain;
/// its hash binds the proposal's exact content.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rejection {
    pub code: RejectCode,
    pub proposal_sha256: String,
    pub receipt_payload: Value,
}

/// One filed assertion, as read back from the spine's filing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FiledAssertion {
    pub assertion_id: String,
    /// Spine-constructed provenance: `raw:<id>#<span>`.
    pub provenance: String,
    pub span: String,
    pub state: String,
    pub quarantined: bool,
    /// The WO-A01 gate trace for this filing's scope check.
    pub gate_trace_sha256: String,
}

/// The full outcome of processing one raw record.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcessOutcome {
    pub record_id: String,
    /// The record was already held; nothing was extracted
    /// or filed (ingest idempotency, org-034 semantics).
    pub replayed: bool,
    /// The record's text was not valid UTF-8; extraction
    /// lanes run on text, so the record stands whole.
    pub non_utf8: bool,
    /// Set when the filter refused the record as a whole.
    pub filter_refusal: Option<String>,
    pub lane_used: LaneKind,
    pub filed: Vec<FiledAssertion>,
    pub rejected: Vec<Rejection>,
    /// Filter receipt payloads for statements the filter
    /// refused along the way (per-statement path).
    pub filter_receipts: Vec<Value>,
}

#[derive(Debug)]
pub enum WriteError {
    Spine(SpineError),
    Extraction(ExtractError),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Spine(e) => write!(f, "spine: {e}"),
            WriteError::Extraction(e) => write!(f, "extraction: {e}"),
        }
    }
}

impl std::error::Error for WriteError {}

impl From<SpineError> for WriteError {
    fn from(e: SpineError) -> Self {
        WriteError::Spine(e)
    }
}

impl From<ExtractError> for WriteError {
    fn from(e: ExtractError) -> Self {
        WriteError::Extraction(e)
    }
}

fn proposal_sha256(p: &RawProposal) -> String {
    let canonical = json!({
        "text": p.text,
        "subject": p.subject,
        "predicate": p.predicate,
        "object_text": p.object_text,
        "span_text": p.span_text,
        "span": [p.span.0, p.span.1],
    });
    hex::encode(Sha256::digest(
        serde_json::to_vec(&canonical).expect("a Value serializes"),
    ))
}

fn rejection(code: RejectCode, p: &RawProposal, record_id: &str) -> Rejection {
    let sha = proposal_sha256(p);
    let mut payload = Map::new();
    payload.insert("kind".into(), Value::String("extraction_rejected".into()));
    payload.insert("record_id".into(), Value::String(record_id.to_string()));
    payload.insert("proposal_sha256".into(), Value::String(sha.clone()));
    payload.insert(
        "code".into(),
        serde_json::to_value(&code).unwrap_or(Value::Null),
    );
    Rejection {
        code,
        proposal_sha256: sha,
        receipt_payload: Value::Object(payload),
    }
}

/// Re-locate a proposal's quote in the raw text, in order:
/// lanes cite the text they were given (sanitized, or a
/// segment of the record); the raw record is the authority.
/// Returns the byte range in the raw text, or None when the
/// quote does not appear verbatim — the validator then
/// rejects the proposal on its claimed span.
fn locate_in_raw(raw_text: &str, quote: &str, cursor: usize) -> Option<(usize, usize)> {
    if quote.is_empty() {
        return None;
    }
    if let Some(off) = raw_text[cursor.min(raw_text.len())..].find(quote) {
        let s = cursor + off;
        return Some((s, s + quote.len()));
    }
    raw_text.find(quote).map(|s| (s, s + quote.len()))
}

/// The pipeline: one raw record in, filed assertions and
/// receipted rejections out. `ts` / `now_ms` are
/// caller-supplied (no clock is read here).
#[allow(clippy::too_many_arguments)]
pub fn process_record<B: ref_credential_broker::CredentialBackend>(
    spine: &mut Spine,
    scope_check: &mut GateScopeCheck<B>,
    extractor: &dyn Extractor,
    new: NewRawRecord,
    config: &WriteConfig,
    filter_config: &FilterConfig,
    ts: &str,
    now_ms: i64,
) -> Result<ProcessOutcome, WriteError> {
    let scope = new.scope.clone();
    let source_kind = new.source_kind;
    let speaker = new.speaker.clone();

    // Ingest first: the raw record is the ground truth every
    // proposal must cite, and it is stored whatever the lanes
    // do (SPEC §1.3.6 lane c is a storage outcome, not a loss).
    let (record, replayed) = match spine.ingest(new, ts)? {
        IngestOutcome::Stored(r) => (r, false),
        IngestOutcome::Replay(r) => (r, true),
    };
    let mut outcome = ProcessOutcome {
        record_id: record.id.clone(),
        replayed,
        non_utf8: false,
        filter_refusal: None,
        lane_used: LaneKind::WholeRecord,
        filed: Vec::new(),
        rejected: Vec::new(),
        filter_receipts: Vec::new(),
    };
    if replayed {
        return Ok(outcome);
    }

    let raw_text = match String::from_utf8(record.text.clone()) {
        Ok(t) => t,
        Err(_) => {
            outcome.non_utf8 = true;
            return Ok(outcome);
        }
    };

    // Filter, then extract (SPEC §1.3 order). A record within
    // the one-fact cap is filtered whole: a refusal ends the
    // record here. A longer record routes to extraction (the
    // length gate's own instruction), and each extracted
    // statement is filtered in turn.
    let over_cap = raw_text.chars().count() > filter_config.max_chars;
    let extract_text = if over_cap {
        raw_text.clone()
    } else {
        match filter(&raw_text, filter_config) {
            Verdict::Accepted(a) => a.text,
            Verdict::Rejected(r) => {
                outcome.filter_refusal = Some(match &r.reason {
                    RejectReason::Directive { .. } => "directive".to_string(),
                    RejectReason::TooLong { .. } => "too_long".to_string(),
                    RejectReason::Empty => "empty".to_string(),
                });
                outcome.filter_receipts.push(r.receipt.payload());
                return Ok(outcome);
            }
        }
    };

    // Extract: the lane proposes.
    let proposals = extractor.extract(&extract_text, &speaker)?;
    outcome.lane_used = extractor.lane();
    if proposals.is_empty() {
        outcome.lane_used = LaneKind::WholeRecord;
        return Ok(outcome);
    }

    // Validate and file, proposal by proposal, in order.
    let mut cursor = 0usize;
    for mut p in proposals {
        // The raw record is the span authority.
        if let Some((s, e)) = locate_in_raw(&raw_text, &p.span_text, cursor) {
            p.span = (s, e);
            cursor = e;
        }
        validate_and_file(
            spine,
            scope_check,
            &record,
            &scope,
            source_kind,
            p,
            config,
            filter_config,
            ts,
            now_ms,
            &mut outcome,
        );
    }
    Ok(outcome)
}

#[allow(clippy::too_many_arguments)]
fn validate_and_file<B: ref_credential_broker::CredentialBackend>(
    spine: &mut Spine,
    scope_check: &mut GateScopeCheck<B>,
    record: &RawRecord,
    scope: &str,
    source_kind: SourceKind,
    p: RawProposal,
    config: &WriteConfig,
    filter_config: &FilterConfig,
    ts: &str,
    now_ms: i64,
    outcome: &mut ProcessOutcome,
) {
    let rid = record.id.clone();
    let reject = |code: RejectCode, p: &RawProposal, outcome: &mut ProcessOutcome| {
        outcome.rejected.push(rejection(code, p, &rid));
    };

    // Schema: no empty fields.
    for (field, value) in [
        ("text", &p.text),
        ("subject", &p.subject),
        ("object_text", &p.object_text),
        ("span_text", &p.span_text),
    ] {
        if value.trim().is_empty() {
            reject(
                RejectCode::EmptyField {
                    field: field.to_string(),
                },
                &p,
                outcome,
            );
            return;
        }
    }

    // Span citation: the cited bytes of the raw record must
    // be exactly the claimed quote. This is the gate the
    // whole unit exists for — a proposal that cannot cite
    // its span does not exist.
    let (s, e) = p.span;
    let span_ok = e <= record.text.len()
        && s <= e
        && record.text[s..e] == *p.span_text.as_bytes();
    if !span_ok {
        reject(
            RejectCode::SpanMismatch {
                span: format!("{s}..{e}"),
            },
            &p,
            outcome,
        );
        return;
    }

    // The filter vets the proposal's own statement: a lane
    // may not smuggle an instruction past the record-level
    // gate by rephrasing it as a "fact".
    let labels = match filter(&p.text, filter_config) {
        Verdict::Accepted(a) => a.labels,
        Verdict::Rejected(r) => {
            outcome.filter_receipts.push(r.receipt.payload());
            reject(
                RejectCode::FilterRejected {
                    reason: r.reason.code().to_string(),
                },
                &p,
                outcome,
            );
            return;
        }
    };

    // Scope: the pipeline's fail-fast mirror first, then the
    // WO-A01 gate — the gate's verdict is the one that counts.
    if !config.allowed_scopes.iter().any(|x| x == scope) {
        reject(
            RejectCode::ScopeNotGranted {
                scope: scope.to_string(),
            },
            &p,
            outcome,
        );
        return;
    }

    // State assignment + ceiling.
    let first_person = splitter::speaks_first_person(&p.span_text);
    let state = assign_state(source_kind, first_person);
    if state_rank(state) > state_rank(config.max_state) {
        reject(
            RejectCode::StateCeiling {
                state: state_name(state).to_string(),
            },
            &p,
            outcome,
        );
        return;
    }

    // The gate decides the scope check (Amendment 01 §A5.5).
    let trace = match scope_check.check(scope, state, config.max_state, now_ms) {
        Ok(t) => t,
        Err(denial) => {
            reject(
                RejectCode::GateDenied {
                    reason: denial.reason,
                },
                &p,
                outcome,
            );
            return;
        }
    };

    // File. The spine constructs the provenance itself.
    let input = AssertionInput {
        subject: p.subject.clone(),
        predicate: p
            .predicate
            .clone()
            .or_else(|| labels.slot.clone())
            .unwrap_or_else(|| "statement".to_string()),
        object: Term::literal(json!(p.object_text)),
        state,
        raw_id: record.id.clone(),
        span: format!("{s}..{e}"),
        valid_from_ms: record.ts_valid_ms.or(Some(record.ts_observed_ms)),
    };
    match spine.file_assertion(&input, ts) {
        Ok(a) => outcome.filed.push(FiledAssertion {
            assertion_id: a.id,
            provenance: a.provenance,
            span: format!("{s}..{e}"),
            state: state_name(state).to_string(),
            quarantined: is_quarantined(source_kind),
            gate_trace_sha256: trace,
        }),
        Err(err) => reject(
            RejectCode::StoreRefused {
                detail: err.to_string(),
            },
            &p,
            outcome,
        ),
    }
}
