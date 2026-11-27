//! mneme-verify — MNEME WO-M10: the verifier.
//!
//! A post-hoc, independent second pass over assertions that
//! are already filed in the spine (WO-M02) by the write path
//! (WO-M06). Filing-time validation proved the citation is
//! *real*: the cited bytes exist and equal the quote the
//! extractor claimed. This crate asks the harder question the
//! filing gate cannot: **does the claim actually follow from
//! the cited span?** A correctly cited span that does not
//! support the claim is the failure class this unit exists to
//! catch (the Primnox-audit lesson: citation validity is not
//! entailment).
//!
//! Method, in order:
//!
//! 1. Re-read the assertion's provenance (`raw:<id>#<span>`,
//!    spine-constructed), re-slice the raw record's bytes.
//! 2. Run deterministic entailment checks (this module):
//!    object grounding, subject grounding, number agreement,
//!    date agreement, negation polarity, hedge/quantifier
//!    preservation, ambiguity detection. Each check returns
//!    pass / contradict / abstain with a named reason.
//!    Deterministic checks decide wherever they reach.
//! 3. Only when the deterministic pass cannot decide
//!    (`unverifiable`) may a caller-supplied model lane
//!    (org-035, pinned — see [`model`]) propose a verdict for
//!    the semantic residue. A model verdict never overrides
//!    a deterministic verdict, and it is receipted as
//!    `claimed`, never `established`: a model's say-so is a
//!    claim, not a proof.
//!
//! Verdicts are ternary — `verified` / `contradicted` /
//! `unverifiable` — and every verdict is appended as a
//! `lucidota-receipt/1` envelope to this crate's own
//! verification chain ([`VerificationLog`]), hash-chained and
//! verified on open, exactly like the spine's chain.
//!
//! **Flag, never fix.** A contradicted assertion is flagged
//! by its verification receipt and nothing else happens: this
//! crate holds no reference capable of mutating the spine's
//! store, files no successor, and closes no interval.
//! Escalation — supersede, re-extract, ignore — is a caller
//! decision, made by something with hands. (The observer,
//! WO-OBSERVER, verifies chains and hashes; this crate
//! verifies meaning. The two audits are independent by
//! design.)
//!
//! False-accusation protection is a design constraint, not a
//! hope: every contradiction rule requires positive evidence
//! inside the cited span (a different number, a flipped
//! negation in the clause that carries the claim's own
//! relation words, a modal hedge the claim dropped, a
//! different named entity in subject position). Where the
//! span cannot decide, the verdict is `unverifiable` with
//! the reason named — never `contradicted`.

pub mod model;

use std::collections::BTreeSet;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use mneme_spine::receipt;
use mneme_spine::Spine;
use ref_graph_store::{Assertion, Term};
use serde::Serialize;
use serde_json::{Map, Value};

// ---------------------------------------------------------------------
// Verdicts and reasons.
// ---------------------------------------------------------------------

/// The ternary verdict of one verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The cited span supports the claim on every check that
    /// could reach it, and the claim is positively grounded
    /// (subject and object both located in the evidence).
    Verified,
    /// The cited span affirmatively disagrees with the claim
    /// (a named contradiction rule fired on positive
    /// evidence in the span).
    Contradicted,
    /// The cited span cannot decide the claim either way.
    /// The reason says why. This is a first-class outcome,
    /// not a failure: it is what protects faithful
    /// assertions from false accusation.
    Unverifiable,
}

impl Verdict {
    pub fn name(&self) -> &'static str {
        match self {
            Verdict::Verified => "verified",
            Verdict::Contradicted => "contradicted",
            Verdict::Unverifiable => "unverifiable",
        }
    }
}

/// Why a check contradicted the claim, or why the span could
/// not decide. Named, machine-readable, receipted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Reason {
    /// The provenance does not resolve to readable span
    /// bytes (raw record not held, span form unsupported,
    /// out of bounds, not UTF-8). The claim cannot be
    /// judged — unverifiable, not contradicted.
    CitationUnresolvable { detail: String },
    /// The assertion's object value does not appear in the
    /// cited span at all, and no number/date check grounds
    /// it: the span is about something else.
    ObjectAbsentFromSpan { object: String },
    /// The object names a known entity, the span names a
    /// different one.
    ObjectEntitySwapped { claimed: String, span_has: String },
    /// The assertion's subject does not appear in the span,
    /// and the span names a different known entity.
    SubjectSwapped { claimed: String, span_has: String },
    /// The subject cannot be located in the span and is not
    /// the record's speaker; no other entity appears either.
    /// Unverifiable: pronouns and reports defeat grounding.
    SubjectNotGrounded { subject: String },
    /// A number in the claim does not appear in the span.
    NumberMismatch { claimed: String, span_numbers: Vec<String> },
    /// A date in the claim does not appear in the span.
    DateMismatch { claimed: String },
    /// The clause carrying the claim's relation is negated
    /// in the span and not in the claim, or vice versa.
    NegationFlipped,
    /// The span hedges the claim's own clause with a modal
    /// (might / maybe / possibly / perhaps / probably) and
    /// the claim states it flat.
    HedgeDropped { hedge: String },
    /// The span hedges with a frequency word (sometimes /
    /// rarely / usually …). The claim may still hold; the
    /// span cannot prove it flat. Unverifiable.
    FrequencyHedged { hedge: String },
    /// The span offers alternatives ("Tuesday or
    /// Wednesday") under a hedge and the claim picks one.
    /// Unverifiable: picking is not entailed.
    AmbiguousAlternative,
    /// The claim's object is not positively grounded in the
    /// span by any check that reached it.
    ObjectNotGrounded { object: String },
    /// A model lane proposed this verdict (the reason is
    /// the lane's own words). Always receipted `claimed`.
    ModelProposal { detail: String },
    /// A model lane was configured but failed; the
    /// deterministic unverifiable verdict stands.
    ModelLaneFailed { detail: String },
}

impl Reason {
    pub fn code(&self) -> &'static str {
        match self {
            Reason::CitationUnresolvable { .. } => "citation_unresolvable",
            Reason::ObjectAbsentFromSpan { .. } => "object_absent_from_span",
            Reason::ObjectEntitySwapped { .. } => "object_entity_swapped",
            Reason::SubjectSwapped { .. } => "subject_swapped",
            Reason::SubjectNotGrounded { .. } => "subject_not_grounded",
            Reason::NumberMismatch { .. } => "number_mismatch",
            Reason::DateMismatch { .. } => "date_mismatch",
            Reason::NegationFlipped => "negation_flipped",
            Reason::HedgeDropped { .. } => "hedge_dropped",
            Reason::FrequencyHedged { .. } => "frequency_hedged",
            Reason::AmbiguousAlternative => "ambiguous_alternative",
            Reason::ObjectNotGrounded { .. } => "object_not_grounded",
            Reason::ModelProposal { .. } => "model_proposal",
            Reason::ModelLaneFailed { .. } => "model_lane_failed",
        }
    }
}

/// One deterministic check's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckOutcome {
    pub check: String,
    /// "pass" | "contradict" | "abstain"
    pub outcome: String,
    pub detail: String,
}

/// The full result of verifying one assertion.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VerificationOutcome {
    pub assertion_id: String,
    pub verdict: Verdict,
    pub reasons: Vec<Reason>,
    pub checks: Vec<CheckOutcome>,
    /// "deterministic" | "model_lane"
    pub source: String,
    /// The receipt envelope this verdict was chained into.
    pub receipt_seal: String,
}

/// Caller configuration. All policy is data (estate
/// doctrine): no Default impl, no baked presets. The entity
/// lexicon is the caller's — subject/entity agreement can
/// only be judged against names the caller supplies.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifyConfig {
    /// Known entity names (people, places, orgs) for the
    /// subject/entity agreement checks. Case-insensitive;
    /// matched as whole tokens against the span.
    pub entities: Vec<String>,
}

#[derive(Debug)]
pub enum VerifyError {
    Store(String),
    Receipt(String),
    Invalid(String),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Store(m) => write!(f, "store: {m}"),
            VerifyError::Receipt(m) => write!(f, "receipt: {m}"),
            VerifyError::Invalid(m) => write!(f, "invalid: {m}"),
        }
    }
}

impl std::error::Error for VerifyError {}

// ---------------------------------------------------------------------
// The model lane seam. A lane PROPOSES a verdict for the
// semantic residue; deterministic checks have already had
// their say. Implementations: [`model::ModelVerdictLane`]
// (org-035, pinned) or a caller's own.
// ---------------------------------------------------------------------

/// Honesty fields of one model call, org-035's own shape:
/// what was requested, what was sent, what actually served,
/// whether a substitution happened. Carried into the
/// receipt so a model verdict can never hide its provenance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelCallInfo {
    pub lane: String,
    pub model_requested: Option<String>,
    pub model_sent: String,
    pub model_served: Option<String>,
    pub substituted: bool,
}

/// A verdict proposed by a model lane.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelProposal {
    pub verdict: Verdict,
    pub reason: String,
    pub call: Option<ModelCallInfo>,
}

/// The claim, rendered for a lane (and for receipts): the
/// assertion's triple in plain fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ClaimView {
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub state: String,
}

pub trait VerdictLane {
    /// Propose a verdict for `claim` against `span_text`.
    /// `Ok(None)` = the lane declines to judge. Errors are
    /// recorded on the outcome; they never change the
    /// deterministic verdict's standing as unverifiable.
    fn propose(&self, span_text: &str, claim: &ClaimView) -> Result<Option<ModelProposal>, String>;
}

// ---------------------------------------------------------------------
// The verification log: this crate's own append-only receipt
// chain, in its own directory. It never writes anywhere
// else; in particular it never writes to the spine's store.
// ---------------------------------------------------------------------

pub struct VerificationLog {
    dir: PathBuf,
    receipts: Vec<Map<String, Value>>,
    key: Vec<u8>,
    actor: String,
}

impl VerificationLog {
    /// Open (creating if needed) the log rooted at `dir`.
    /// The existing chain is verified against `key` on
    /// open; a broken or foreign chain fails closed.
    pub fn open(dir: &Path, actor: &str, key: &[u8]) -> Result<Self, VerifyError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| VerifyError::Store(format!("create {}: {e}", dir.display())))?;
        let mut receipts = Vec::new();
        let p = dir.join("verifications.jsonl");
        if p.exists() {
            let f = std::fs::File::open(&p)
                .map_err(|e| VerifyError::Store(format!("open {}: {e}", p.display())))?;
            for (i, line) in BufReader::new(f).lines().enumerate() {
                let line =
                    line.map_err(|e| VerifyError::Store(format!("read line {}: {e}", i + 1)))?;
                if line.trim().is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(&line)
                    .map_err(|e| VerifyError::Store(format!("parse line {}: {e}", i + 1)))?;
                let obj = v.as_object().cloned().ok_or_else(|| {
                    VerifyError::Store(format!("line {} is not an object", i + 1))
                })?;
                receipts.push(obj);
            }
        }
        receipt::verify_chain_with(key, &receipts)
            .map_err(|e| VerifyError::Receipt(format!("verification chain on open: {e}")))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            receipts,
            key: key.to_vec(),
            actor: actor.to_string(),
        })
    }

    pub fn receipts(&self) -> &[Map<String, Value>] {
        &self.receipts
    }

    pub fn verify_chain(&self) -> Result<(), VerifyError> {
        receipt::verify_chain_with(&self.key, &self.receipts).map_err(VerifyError::Receipt)
    }

    /// Append one verdict envelope and persist it. `status`
    /// is `established` for deterministic verdicts and
    /// `claimed` for model proposals — a model verdict is
    /// never receipted as established.
    fn append(
        &mut self,
        assertion_id: &str,
        status: &str,
        payload: Map<String, Value>,
        ts: &str,
    ) -> Result<Map<String, Value>, VerifyError> {
        let prev = self
            .receipts
            .last()
            .and_then(|e| e.get("seal"))
            .and_then(|v| v.as_str())
            .unwrap_or(receipt::GENESIS)
            .to_string();
        let env = receipt::wrap_with(&self.key, &self.actor, assertion_id, status, payload, &prev, ts)
            .map_err(VerifyError::Receipt)?;
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| VerifyError::Store(format!("serialize receipt: {e}")))?;
        let p = self.dir.join("verifications.jsonl");
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| VerifyError::Store(format!("open {}: {e}", p.display())))?;
        writeln!(f, "{line}").map_err(|e| VerifyError::Store(format!("append receipt: {e}")))?;
        f.sync_data()
            .map_err(|e| VerifyError::Store(format!("sync receipt: {e}")))?;
        self.receipts.push(env.clone());
        Ok(env)
    }
}

// ---------------------------------------------------------------------
// Text machinery for the deterministic checks. Everything
// here is small, total, and allocation-honest: no regex, no
// model, no clock.
// ---------------------------------------------------------------------

/// Normalize text for comparison: lowercase, `n't` expanded
/// to ` not` (so negation cues tokenize), punctuation to
/// spaces, whitespace collapsed.
fn normalize(text: &str) -> String {
    let lowered = text.to_lowercase().replace("n't", " not");
    let mut out = String::with_capacity(lowered.len());
    let mut last_space = true;
    for c in lowered.chars() {
        if c.is_alphanumeric() {
            out.push(c);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn tokens(text: &str) -> Vec<String> {
    normalize(text)
        .split(' ')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

fn token_set(text: &str) -> BTreeSet<String> {
    tokens(text).into_iter().collect()
}

/// Content tokens of a phrase: tokens minus a small
/// stopword set (function words carry no claim content).
fn content_tokens(text: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "a", "an", "to", "of", "in", "on", "at", "is", "are", "was", "were", "i", "he",
        "she", "it", "we", "they", "my", "his", "her", "their", "our", "and", "or", "for",
        "with", "by", "from", "that", "this", "as", "be", "been",
    ];
    tokens(text)
        .into_iter()
        .filter(|t| !STOP.contains(&t.as_str()))
        .collect()
}

/// Clauses of the original text: segments split on sentence
/// and clause punctuation. Negation and hedge checks are
/// scoped to the clause that carries the claim's object —
/// a negation three clauses away is not evidence about
/// this claim.
fn clauses(text: &str) -> Vec<String> {
    text.split(|c| matches!(c, '.' | '!' | '?' | ';' | ',' | '\n'))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The clause carrying the object: the first clause whose
/// normalized form contains the object's normalized phrase,
/// or (fallback) the clause containing the most object
/// content tokens.
fn object_clause(span_text: &str, object: &str) -> Option<String> {
    let cls = clauses(span_text);
    let obj_norm = normalize(object);
    if !obj_norm.is_empty() {
        for c in &cls {
            if normalize(c).contains(&obj_norm) {
                return Some(c.clone());
            }
        }
    }
    let obj_tokens = content_tokens(object);
    if obj_tokens.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    for c in &cls {
        let set = token_set(c);
        let hits = obj_tokens.iter().filter(|t| set.contains(*t)).count();
        if hits > 0 && best.as_ref().map(|(n, _)| hits > *n).unwrap_or(true) {
            best = Some((hits, c.clone()));
        }
    }
    best.map(|(_, c)| c)
}

/// Numbers in a text, normalized: commas stripped, `2.0`
/// and `2` the same number. ISO dates are blanked first —
/// their components are dates, not quantities.
fn extract_numbers(text: &str) -> Vec<String> {
    let scrubbed = blank_iso_dates(text);
    let chars: Vec<char> = scrubbed.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut j = i;
            let mut raw = String::new();
            while j < chars.len()
                && (chars[j].is_ascii_digit() || chars[j] == ',' || chars[j] == '.')
            {
                raw.push(chars[j]);
                j += 1;
            }
            let cleaned: String = raw.chars().filter(|c| *c != ',').collect();
            let trimmed = cleaned.trim_end_matches('.');
            if let Ok(v) = trimmed.parse::<f64>() {
                if v.fract() == 0.0 && v.abs() < 1e15 {
                    out.push(format!("{}", v as i64));
                } else {
                    out.push(format!("{v}"));
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Replace `YYYY-MM-DD` substrings with spaces.
fn blank_iso_dates(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        if i + 10 <= b.len()
            && b[i].is_ascii_digit()
            && b[i + 1].is_ascii_digit()
            && b[i + 2].is_ascii_digit()
            && b[i + 3].is_ascii_digit()
            && b[i + 4] == b'-'
            && b[i + 5].is_ascii_digit()
            && b[i + 6].is_ascii_digit()
            && b[i + 7] == b'-'
            && b[i + 8].is_ascii_digit()
            && b[i + 9].is_ascii_digit()
        {
            out.push(' ');
            i += 10;
        } else {
            // Push the byte as a char only at char boundaries;
            // the texts here are natural language, and a
            // lossy push keeps this total on any input.
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

/// One date-ish token found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DateTok {
    year: Option<i64>,
    month: Option<u32>,
    day: Option<u32>,
    weekday: Option<String>,
}

const MONTHS: &[(&str, u32)] = &[
    ("january", 1),
    ("february", 2),
    ("march", 3),
    ("april", 4),
    ("may", 5),
    ("june", 6),
    ("july", 7),
    ("august", 8),
    ("september", 9),
    ("october", 10),
    ("november", 11),
    ("december", 12),
    ("jan", 1),
    ("feb", 2),
    ("mar", 3),
    ("apr", 4),
    ("jun", 6),
    ("jul", 7),
    ("aug", 8),
    ("sep", 9),
    ("sept", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
];

const WEEKDAYS: &[&str] = &[
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
];

/// Dates in a text: ISO dates, month-name dates (with a
/// year or day nearby in the same clause), bare years, and
/// weekday names.
fn extract_dates(text: &str) -> Vec<DateTok> {
    let mut out = Vec::new();
    // ISO dates.
    let b = text.as_bytes();
    let mut i = 0;
    while i + 10 <= b.len() {
        if b[i].is_ascii_digit()
            && b[i + 4] == b'-'
            && b[i + 7] == b'-'
            && b[i + 1].is_ascii_digit()
            && b[i + 2].is_ascii_digit()
            && b[i + 3].is_ascii_digit()
            && b[i + 5].is_ascii_digit()
            && b[i + 6].is_ascii_digit()
            && b[i + 8].is_ascii_digit()
            && b[i + 9].is_ascii_digit()
        {
            let s = &text[i..i + 10];
            let year: i64 = s[0..4].parse().unwrap_or(0);
            let month: u32 = s[5..7].parse().unwrap_or(0);
            let day: u32 = s[8..10].parse().unwrap_or(0);
            if year > 0 && (1..=12).contains(&month) && (1..=31).contains(&day) {
                out.push(DateTok {
                    year: Some(year),
                    month: Some(month),
                    day: Some(day),
                    weekday: None,
                });
            }
            i += 10;
        } else {
            i += 1;
        }
    }
    // Token-level dates, per clause so a nearby year or day
    // attaches to its month.
    for clause in clauses(text) {
        let toks = tokens(&clause);
        let years: Vec<i64> = toks
            .iter()
            .filter_map(|t| t.parse::<i64>().ok())
            .filter(|y| (1900..=2099).contains(y))
            .collect();
        let small_nums: Vec<u32> = toks
            .iter()
            .filter_map(|t| t.parse::<u32>().ok())
            .filter(|n| (1..=31).contains(n))
            .collect();
        for t in &toks {
            if let Some((_, m)) = MONTHS.iter().find(|(name, _)| name == t) {
                // A month already covered by an ISO date in
                // this clause is not double-counted: the ISO
                // pass above is the precise form.
                out.push(DateTok {
                    year: years.first().copied(),
                    month: Some(*m),
                    day: small_nums
                        .iter()
                        .copied()
                        .find(|n| *n != years.first().map(|y| *y as u32).unwrap_or(0)),
                    weekday: None,
                });
            }
            if WEEKDAYS.contains(&t.as_str()) {
                out.push(DateTok {
                    year: None,
                    month: None,
                    day: None,
                    weekday: Some(t.clone()),
                });
            }
        }
        // Bare years not attached to a month name.
        let has_month = toks.iter().any(|t| MONTHS.iter().any(|(n, _)| n == t));
        if !has_month {
            for y in &years {
                out.push(DateTok {
                    year: Some(*y),
                    month: None,
                    day: None,
                    weekday: None,
                });
            }
        }
    }
    out
}

/// Does the span support the claimed date? Granularity is
/// honest: a claim is supported when a span date agrees on
/// every component the claim states.
fn date_supported(claim: &DateTok, span_dates: &[DateTok]) -> bool {
    span_dates.iter().any(|s| {
        if claim.weekday.is_some() || s.weekday.is_some() {
            return claim.weekday.is_some()
                && s.weekday.is_some()
                && claim.weekday == s.weekday;
        }
        let y_ok = claim.year.is_none() || claim.year == s.year;
        let m_ok = claim.month.is_none() || claim.month == s.month;
        let d_ok = claim.day.is_none() || claim.day == s.day;
        y_ok && m_ok && d_ok && (claim.year.is_some() || claim.month.is_some())
    })
}

const NEGATION_CUES: &[&str] = &[
    "not", "never", "no", "stopped", "quit", "without", "cannot", "cant", "wont", "dont",
    "doesnt", "didnt", "isnt", "arent", "wasnt",
];

const MODAL_HEDGES: &[&str] = &["maybe", "might", "possibly", "perhaps", "probably"];

const FREQUENCY_HEDGES: &[&str] = &[
    "sometimes", "occasionally", "rarely", "usually", "often", "frequently",
];

fn has_cue(toks: &BTreeSet<String>, cues: &[&str]) -> Option<String> {
    cues.iter()
        .find(|c| toks.contains(**c))
        .map(|c| c.to_string())
}

/// The claim rendered from an assertion: subject node id,
/// predicate, object string form.
pub fn claim_view(a: &Assertion) -> ClaimView {
    ClaimView {
        subject: a.subject.as_node().unwrap_or_default().to_string(),
        predicate: a.predicate.clone(),
        object: object_string(&a.object),
        state: match a.state {
            ref_graph_store::State::Proven => "proven".to_string(),
            ref_graph_store::State::Claimed => "claimed".to_string(),
            ref_graph_store::State::Unknown => "unknown".to_string(),
        },
    }
}

/// An assertion's object as one string: literal strings
/// verbatim, other JSON values in their JSON form, node ids
/// as themselves.
pub fn object_string(term: &Term) -> String {
    match term {
        Term::Node { id } => id.clone(),
        Term::Literal { value } => match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        },
    }
}

/// Parse spine-constructed provenance `raw:<id>#<span>` and
/// the byte-range span form `a..b`. Other span vocabularies
/// (the spine carries them verbatim) are named in the
/// refusal — this verifier judges byte ranges only.
fn parse_citation(provenance: &str) -> Result<(String, usize, usize), String> {
    let rest = provenance
        .strip_prefix("raw:")
        .ok_or_else(|| format!("provenance {provenance:?} is not a raw citation"))?;
    let (raw_id, span) = rest
        .split_once('#')
        .ok_or_else(|| format!("provenance {provenance:?} has no span"))?;
    let (a, b) = span
        .split_once("..")
        .ok_or_else(|| format!("span {span:?} is not a byte range this verifier can re-read"))?;
    let start: usize = a
        .trim()
        .parse()
        .map_err(|_| format!("span {span:?} start is not a byte offset"))?;
    let end: usize = b
        .trim()
        .parse()
        .map_err(|_| format!("span {span:?} end is not a byte offset"))?;
    Ok((raw_id.to_string(), start, end))
}

// ---------------------------------------------------------------------
// The deterministic entailment checks.
// ---------------------------------------------------------------------

fn fmt_date(d: &DateTok) -> String {
    if let Some(w) = &d.weekday {
        return w.clone();
    }
    match (d.year, d.month, d.day) {
        (Some(y), Some(m), Some(dd)) => format!("{y:04}-{m:02}-{dd:02}"),
        (Some(y), Some(m), None) => format!("{y:04}-{m:02}"),
        (Some(y), None, None) => format!("{y:04}"),
        (None, Some(m), Some(dd)) => format!("month {m:02} day {dd:02}"),
        (None, Some(m), None) => format!("month {m:02}"),
        _ => "date".to_string(),
    }
}

/// Entities from the caller's lexicon that appear in the
/// span (whole-token match on the normalized form).
fn entities_in_span(span_tokens: &BTreeSet<String>, entities: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for e in entities {
        let toks = tokens(e);
        if !toks.is_empty() && toks.iter().all(|t| span_tokens.contains(t)) {
            out.push(e.clone());
        }
    }
    out
}

/// The bare name of a subject: node ids may carry a prefix
/// (`person:zack`); the name is the last segment.
fn subject_name(subject: &str) -> String {
    subject
        .rsplit(|c| c == ':' || c == '/')
        .next()
        .unwrap_or(subject)
        .to_string()
}

struct DetResult {
    verdict: Verdict,
    reasons: Vec<Reason>,
    checks: Vec<CheckOutcome>,
}

fn check(name: &str, outcome: &str, detail: impl Into<String>) -> CheckOutcome {
    CheckOutcome {
        check: name.to_string(),
        outcome: outcome.to_string(),
        detail: detail.into(),
    }
}

/// Run every deterministic check over one claim and its
/// cited span. Contradiction requires positive evidence in
/// the span; anything less is an abstention, and
/// abstentions aggregate to `unverifiable`, never to
/// `contradicted`.
fn deterministic(span_text: &str, claim: &ClaimView, speaker: &str, config: &VerifyConfig) -> DetResult {
    let mut checks: Vec<CheckOutcome> = Vec::new();
    let mut contradictions: Vec<Reason> = Vec::new();
    let mut flags: Vec<Reason> = Vec::new();

    let span_tokens = token_set(span_text);
    let span_norm = normalize(span_text);
    let clause = object_clause(span_text, &claim.object);
    let clause_tokens: BTreeSet<String> = clause
        .as_ref()
        .map(|c| token_set(c))
        .unwrap_or_default();

    // --- Numbers -------------------------------------------------
    let claim_numbers = extract_numbers(&claim.object);
    let span_numbers = extract_numbers(span_text);
    let numbers_ok = if claim_numbers.is_empty() {
        checks.push(check("numbers", "abstain", "claim states no number"));
        true
    } else if let Some(missing) = claim_numbers.iter().find(|n| !span_numbers.contains(n)) {
        contradictions.push(Reason::NumberMismatch {
            claimed: missing.clone(),
            span_numbers: span_numbers.clone(),
        });
        checks.push(check(
            "numbers",
            "contradict",
            format!("claim number {missing} not among span numbers {span_numbers:?}"),
        ));
        false
    } else {
        checks.push(check("numbers", "pass", "every claim number appears in the span"));
        true
    };

    // --- Dates ---------------------------------------------------
    let claim_dates = extract_dates(&claim.object);
    let span_dates = extract_dates(span_text);
    let dates_ok = if claim_dates.is_empty() {
        checks.push(check("dates", "abstain", "claim states no date"));
        true
    } else if let Some(bad) = claim_dates.iter().find(|d| !date_supported(d, &span_dates)) {
        contradictions.push(Reason::DateMismatch {
            claimed: fmt_date(bad),
        });
        checks.push(check(
            "dates",
            "contradict",
            format!("claim date {} not supported by the span", fmt_date(bad)),
        ));
        false
    } else {
        checks.push(check("dates", "pass", "every claim date is supported by the span"));
        true
    };

    // --- Object grounding ----------------------------------------
    let obj_norm = normalize(&claim.object);
    let object_grounded = if obj_norm.is_empty() {
        flags.push(Reason::ObjectNotGrounded {
            object: claim.object.clone(),
        });
        checks.push(check("object_grounding", "abstain", "claim object is empty"));
        false
    } else if span_norm.contains(&obj_norm) {
        checks.push(check("object_grounding", "pass", "object phrase appears in the span"));
        true
    } else {
        let obj_content = content_tokens(&claim.object);
        if !obj_content.is_empty() && obj_content.iter().all(|t| span_tokens.contains(t)) {
            checks.push(check(
                "object_grounding",
                "pass",
                "every object content token appears in the span",
            ));
            true
        } else if claim_numbers.is_empty() && claim_dates.is_empty() {
            // The object is simply not there. If it names a
            // known entity and the span names a different
            // one, that is the sharper diagnosis.
            let claimed_entity = entities_in_span(
                &token_set(&claim.object),
                &config.entities,
            );
            let span_entities = entities_in_span(&span_tokens, &config.entities);
            if let (Some(ce), Some(se)) = (claimed_entity.first(), span_entities.first()) {
                if ce != se {
                    contradictions.push(Reason::ObjectEntitySwapped {
                        claimed: ce.clone(),
                        span_has: se.clone(),
                    });
                    checks.push(check(
                        "object_grounding",
                        "contradict",
                        format!("object entity {ce} but the span names {se}"),
                    ));
                    false
                } else {
                    flags.push(Reason::ObjectNotGrounded {
                        object: claim.object.clone(),
                    });
                    checks.push(check(
                        "object_grounding",
                        "abstain",
                        "object entity present but its phrase is not grounded",
                    ));
                    false
                }
            } else {
                contradictions.push(Reason::ObjectAbsentFromSpan {
                    object: claim.object.clone(),
                });
                checks.push(check(
                    "object_grounding",
                    "contradict",
                    "object does not appear in the cited span at all",
                ));
                false
            }
        } else if numbers_ok && dates_ok {
            checks.push(check(
                "object_grounding",
                "pass",
                "object is numeric/date content, grounded by those checks",
            ));
            true
        } else {
            checks.push(check(
                "object_grounding",
                "contradict",
                "object content is not grounded and its numbers/dates disagree",
            ));
            false
        }
    };

    // --- Subject grounding ---------------------------------------
    let subj = subject_name(&claim.subject);
    let subj_tokens = tokens(&subj);
    let subject_grounded = if !subj_tokens.is_empty()
        && subj_tokens.iter().all(|t| span_tokens.contains(t))
    {
        checks.push(check("subject_grounding", "pass", "subject appears in the span"));
        true
    } else if normalize(&subj) == normalize(speaker) && !subj.is_empty() {
        checks.push(check(
            "subject_grounding",
            "pass",
            "subject is the record's speaker",
        ));
        true
    } else {
        let span_entities = entities_in_span(&span_tokens, &config.entities);
        let other = span_entities
            .iter()
            .find(|e| normalize(e) != normalize(&subj));
        if let Some(other) = other {
            contradictions.push(Reason::SubjectSwapped {
                claimed: subj.clone(),
                span_has: other.clone(),
            });
            checks.push(check(
                "subject_grounding",
                "contradict",
                format!("subject {subj} absent; the span names {other}"),
            ));
            false
        } else {
            flags.push(Reason::SubjectNotGrounded {
                subject: subj.clone(),
            });
            checks.push(check(
                "subject_grounding",
                "abstain",
                "subject not located in the span; no other entity named either",
            ));
            false
        }
    };

    // --- Negation --------------------------------------------------
    // Scoped hard: the check fires only when the clause that
    // carries the object also carries the claim's own
    // relation words. A negation elsewhere in the record is
    // not evidence about this claim.
    match &clause {
        None => checks.push(check("negation", "abstain", "no object clause found")),
        Some(_) => {
            let pred_content = content_tokens(&claim.predicate.replace('_', " "));
            let relation_present = pred_content.iter().any(|t| clause_tokens.contains(t));
            if !relation_present {
                checks.push(check(
                    "negation",
                    "abstain",
                    "the object clause does not carry the claim's relation words",
                ));
            } else {
                let span_neg = has_cue(&clause_tokens, NEGATION_CUES);
                let claim_text = format!("{} {}", claim.predicate.replace('_', " "), claim.object);
                let claim_neg = has_cue(&token_set(&claim_text), NEGATION_CUES);
                if span_neg.is_some() != claim_neg.is_some() {
                    contradictions.push(Reason::NegationFlipped);
                    checks.push(check(
                        "negation",
                        "contradict",
                        format!(
                            "span negation {:?} vs claim negation {:?} in the relation clause",
                            span_neg, claim_neg
                        ),
                    ));
                } else {
                    checks.push(check(
                        "negation",
                        "pass",
                        "negation polarity agrees in the relation clause",
                    ));
                }
            }
        }
    }

    // --- Hedges, quantifiers, ambiguity ----------------------------
    match &clause {
        None => checks.push(check("hedges", "abstain", "no object clause found")),
        Some(_) => {
            let claim_text = format!("{} {}", claim.predicate.replace('_', " "), claim.object);
            let claim_tokens = token_set(&claim_text);
            let claim_hedged = has_cue(&claim_tokens, MODAL_HEDGES)
                .or_else(|| has_cue(&claim_tokens, FREQUENCY_HEDGES));
            let modal = has_cue(&clause_tokens, MODAL_HEDGES);
            let freq = has_cue(&clause_tokens, FREQUENCY_HEDGES);
            if modal.is_some() && clause_tokens.contains("or") {
                // The span offers hedged alternatives and
                // the claim picks one: picking is not
                // entailed, but the span does not deny the
                // pick either. Unverifiable, by design.
                flags.push(Reason::AmbiguousAlternative);
                checks.push(check(
                    "hedges",
                    "abstain",
                    "span offers hedged alternatives; the claim picks one",
                ));
            } else if let Some(h) = &modal {
                if claim_hedged.is_none() {
                    contradictions.push(Reason::HedgeDropped { hedge: h.clone() });
                    checks.push(check(
                        "hedges",
                        "contradict",
                        format!("span hedges with '{h}'; the claim states it flat"),
                    ));
                } else {
                    checks.push(check("hedges", "pass", "claim preserves the span's hedge"));
                }
            } else if let Some(h) = &freq {
                if claim_hedged.is_none() {
                    flags.push(Reason::FrequencyHedged { hedge: h.clone() });
                    checks.push(check(
                        "hedges",
                        "abstain",
                        format!("span hedges frequency with '{h}'; flat claim unprovable from it"),
                    ));
                } else {
                    checks.push(check("hedges", "pass", "claim preserves the frequency hedge"));
                }
            } else {
                checks.push(check("hedges", "pass", "no hedge in the object clause"));
            }
        }
    }

    // --- Aggregation ----------------------------------------------
    // Contradiction outranks uncertainty; uncertainty
    // outranks verification; verification requires positive
    // grounding of both subject and object.
    let verdict = if !contradictions.is_empty() {
        Verdict::Contradicted
    } else if !flags.is_empty() {
        Verdict::Unverifiable
    } else if object_grounded && subject_grounded {
        Verdict::Verified
    } else {
        if !object_grounded {
            flags.push(Reason::ObjectNotGrounded {
                object: claim.object.clone(),
            });
        }
        if !subject_grounded {
            flags.push(Reason::SubjectNotGrounded { subject: subj });
        }
        Verdict::Unverifiable
    };
    let reasons = if verdict == Verdict::Contradicted {
        contradictions
    } else {
        flags
    };
    DetResult {
        verdict,
        reasons,
        checks,
    }
}

// ---------------------------------------------------------------------
// The verifier.
// ---------------------------------------------------------------------

pub struct Verifier {
    log: VerificationLog,
    config: VerifyConfig,
    lane: Option<Box<dyn VerdictLane>>,
}

impl Verifier {
    pub fn new(log: VerificationLog, config: VerifyConfig) -> Self {
        Verifier {
            log,
            config,
            lane: None,
        }
    }

    /// Attach a model lane for the semantic residue. The
    /// lane is consulted only on deterministic
    /// `unverifiable` outcomes with a readable span.
    pub fn with_lane(mut self, lane: Box<dyn VerdictLane>) -> Self {
        self.lane = Some(lane);
        self
    }

    pub fn log(&self) -> &VerificationLog {
        &self.log
    }

    /// Verify one filed assertion by id. The verdict is
    /// receipted into the verification chain before this
    /// returns. The spine is only ever read.
    pub fn verify_one(
        &mut self,
        spine: &mut Spine,
        assertion_id: &str,
        ts: &str,
    ) -> Result<VerificationOutcome, VerifyError> {
        let assertion = spine
            .get_assertion(assertion_id)
            .map_err(|e| VerifyError::Store(format!("get assertion: {e}")))?
            .ok_or_else(|| {
                VerifyError::Invalid(format!("assertion {assertion_id} not held by this spine"))
            })?;
        let claim = claim_view(&assertion);

        // Re-read the cited span: the evidence itself, not
        // the filing-time quote. A citation that cannot be
        // re-read cannot be judged — unverifiable, with the
        // reason named.
        let resolved: Result<(String, String), String> = (|| {
            let (raw_id, start, end) = parse_citation(&assertion.provenance)?;
            let rec = spine
                .get_raw(&raw_id)
                .ok_or_else(|| format!("raw record {raw_id} not held by this spine"))?;
            if end > rec.text.len() || start > end {
                return Err(format!(
                    "span {start}..{end} out of bounds for {} raw bytes",
                    rec.text.len()
                ));
            }
            let text = String::from_utf8(rec.text[start..end].to_vec())
                .map_err(|_| "cited span is not valid UTF-8".to_string())?;
            Ok((text, rec.speaker.clone()))
        })();
        match resolved {
            Err(detail) => {
                let checks = vec![check("citation", "abstain", detail.clone())];
                self.finish(
                    assertion_id,
                    &claim,
                    &assertion,
                    Verdict::Unverifiable,
                    vec![Reason::CitationUnresolvable { detail }],
                    checks,
                    "deterministic",
                    None,
                    ts,
                )
            }
            Ok((span_text, speaker)) => {
                let det = deterministic(&span_text, &claim, &speaker, &self.config);
                let mut checks = vec![check(
                    "citation",
                    "pass",
                    "provenance re-read; span re-sliced from the raw bytes",
                )];
                checks.extend(det.checks.clone());
                self.decide(assertion_id, &claim, &assertion, det, checks, span_text, ts)
            }
        }
    }

    /// Deterministic verdict in hand: consult the lane only
    /// when the verdict is unverifiable, then receipt.
    #[allow(clippy::too_many_arguments)]
    fn decide(
        &mut self,
        assertion_id: &str,
        claim: &ClaimView,
        assertion: &Assertion,
        det: DetResult,
        checks: Vec<CheckOutcome>,
        span_text: String,
        ts: &str,
    ) -> Result<VerificationOutcome, VerifyError> {
        if det.verdict == Verdict::Unverifiable {
            if let Some(lane) = &self.lane {
                match lane.propose(&span_text, claim) {
                    Ok(Some(prop)) => {
                        let reasons = vec![Reason::ModelProposal {
                            detail: prop.reason.clone(),
                        }];
                        return self.finish(
                            assertion_id,
                            claim,
                            assertion,
                            prop.verdict,
                            reasons,
                            checks,
                            "model_lane",
                            prop.call,
                            ts,
                        );
                    }
                    Ok(None) => {
                        // The lane declines; the
                        // deterministic verdict stands.
                    }
                    Err(detail) => {
                        let mut reasons = det.reasons;
                        reasons.push(Reason::ModelLaneFailed { detail });
                        return self.finish(
                            assertion_id,
                            claim,
                            assertion,
                            Verdict::Unverifiable,
                            reasons,
                            checks,
                            "deterministic",
                            None,
                            ts,
                        );
                    }
                }
            }
        }
        self.finish(
            assertion_id,
            claim,
            assertion,
            det.verdict,
            det.reasons,
            checks,
            "deterministic",
            None,
            ts,
        )
    }

    /// Receipt one verdict and return the outcome. The
    /// receipt is the flag: nothing in the spine changes.
    #[allow(clippy::too_many_arguments)]
    fn finish(
        &mut self,
        assertion_id: &str,
        claim: &ClaimView,
        assertion: &Assertion,
        verdict: Verdict,
        reasons: Vec<Reason>,
        checks: Vec<CheckOutcome>,
        source: &str,
        model_call: Option<ModelCallInfo>,
        ts: &str,
    ) -> Result<VerificationOutcome, VerifyError> {
        let mut payload = Map::new();
        payload.insert(
            "kind".into(),
            Value::String("assertion_verification".into()),
        );
        payload.insert(
            "assertion_id".into(),
            Value::String(assertion_id.to_string()),
        );
        payload.insert(
            "verdict".into(),
            Value::String(verdict.name().to_string()),
        );
        payload.insert(
            "reasons".into(),
            serde_json::to_value(&reasons).unwrap_or(Value::Null),
        );
        payload.insert(
            "checks".into(),
            serde_json::to_value(&checks).unwrap_or(Value::Null),
        );
        payload.insert("source".into(), Value::String(source.to_string()));
        payload.insert(
            "subject".into(),
            Value::String(claim.subject.clone()),
        );
        payload.insert(
            "predicate".into(),
            Value::String(claim.predicate.clone()),
        );
        payload.insert("object".into(), Value::String(claim.object.clone()));
        payload.insert(
            "assertion_state".into(),
            Value::String(claim.state.clone()),
        );
        payload.insert(
            "provenance".into(),
            Value::String(assertion.provenance.clone()),
        );
        if let Some(mc) = &model_call {
            payload.insert(
                "model".into(),
                serde_json::to_value(mc).unwrap_or(Value::Null),
            );
        }
        // Deterministic verdicts are established by code.
        // Model proposals are claims — receipted as such,
        // never established.
        let status = if source == "model_lane" {
            "claimed"
        } else {
            "established"
        };
        let env = self.log.append(assertion_id, status, payload, ts)?;
        let seal = env
            .get("seal")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        Ok(VerificationOutcome {
            assertion_id: assertion_id.to_string(),
            verdict,
            reasons,
            checks,
            source: source.to_string(),
            receipt_seal: seal,
        })
    }

    /// Verify a caller-supplied sample of assertion ids, in
    /// order. One receipt per assertion.
    pub fn verify_ids(
        &mut self,
        spine: &mut Spine,
        ids: &[String],
        ts: &str,
    ) -> Result<Vec<VerificationOutcome>, VerifyError> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(self.verify_one(spine, id, ts)?);
        }
        Ok(out)
    }

    /// Verify every standing assertion at `at_ms` (the
    /// spine's lineage-resolved current view).
    pub fn verify_current(
        &mut self,
        spine: &mut Spine,
        at_ms: i64,
        ts: &str,
    ) -> Result<Vec<VerificationOutcome>, VerifyError> {
        let ids: Vec<String> = spine
            .lookup_current(at_ms)
            .map_err(|e| VerifyError::Store(format!("lookup current: {e}")))?
            .into_iter()
            .map(|a| a.id)
            .collect();
        self.verify_ids(spine, &ids, ts)
    }
}
