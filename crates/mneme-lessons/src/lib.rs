//! mneme-lessons — MNEME WO-M12: lessons & skills (C13),
//! the procedural layer. SPEC §1.2 (Skill/Lesson record),
//! §1.5 (procedural layer), WO-M12 scope.
//!
//! Two record kinds, both filed in the WO-M02 spine as
//! assertions — there is no parallel store:
//!
//! * **Lesson** — a distilled rule ("when X, do Y, because
//!   Z"). Filing requires at least one evidence citation
//!   into a raw record held by the spine. Every citation is
//!   validated with the write path's discipline (WO-M06):
//!   the raw bytes at the cited span must equal the claimed
//!   quote byte-exactly, and the cited record must live in
//!   the lesson's own scope. Any failure refuses the whole
//!   filing with a typed error — nothing is stored. The
//!   head assertion's spine provenance is the first
//!   citation; the full citation set rides the body. A
//!   lesson files as `claimed` / `unverified`. It becomes
//!   `proven` / `verified` only when a caller supplies an
//!   outcome receipt attesting the lesson was followed and
//!   worked: this layer records the link (in its receipt
//!   registry, and as a Proven successor citing the same
//!   evidence) — it does not judge the outcome. A
//!   contradicting outcome is recorded the same way and
//!   promotes nothing; replacing the lesson then goes
//!   through mneme-conflict (`supersede_lesson`): the
//!   engine must decide `Supersede` or nothing is retired.
//!
//! * **Skill** — a named procedure, steps as data. Filing
//!   requires an execution receipt: a run previously
//!   recorded with this layer (`record_run`) under the
//!   same skill name and scope, with exit status 0. The
//!   run is receipted twice over: as a hash-chained record
//!   in the layer's registry, and as a raw record in the
//!   spine whose bytes the skill assertion cites — so a
//!   run receipt verifies against both. A skill filed
//!   without a qualifying run is refused with a typed
//!   error. No paper skills.
//!
//! Recall is the estate read path: a per-generation
//! mneme-index read model rebuilt by replaying the spine's
//! receipt chain (the WO-M13 mirror pattern — mirrored
//! text is the assertion's statement, scope is the cited
//! raw record's scope), so lessons and skills are
//! searchable through mneme-index and projectable through
//! mneme-perspective exactly like any other assertion.
//! The spine remains authoritative for standing state: the
//! read model may carry superseded versions as history.
//!
//! Configuration is caller data throughout (retrieval,
//! conflict, filter configs — no defaults). Timestamps are
//! caller-supplied; no clock is read. Nothing in this
//! crate can erase: filings are appends, replacements are
//! spine supersessions, registry records are append-only
//! and hash-chained.

use mneme_conflict::{ConflictConfig, ConflictEngine, Decision, FactView, PairDecision};
use mneme_filter::{filter, FilterConfig, Labels, Verdict};
use mneme_index::{Index, IndexError, RetrievalConfig};
use mneme_raw::{NewRawRecord, RawRecord};
use mneme_spine::{AssertionInput, IngestOutcome, Spine, SpineError};
use ref_graph_store::{Assertion, State, Term};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

// ── caller configuration ────────────────────────────────────

/// All policy for this layer, supplied by the caller.
/// No `Default`: a caller who has not stated a policy
/// does not get one invented (estate doctrine).
#[derive(Debug, Clone)]
pub struct LessonsConfig {
    pub retrieval: RetrievalConfig,
    pub conflict: ConflictConfig,
    pub filter: FilterConfig,
}

// ── evidence citations ──────────────────────────────────────

/// One citation into a raw record: the span claimed, and
/// the verbatim quote it must slice to. Validated
/// byte-exactly against the held raw record before any
/// filing (the WO-M06 discipline).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EvidenceCite {
    pub raw_id: String,
    pub span_start: usize,
    pub span_end: usize,
    pub quote: String,
}

impl EvidenceCite {
    fn span(&self) -> String {
        format!("{}..{}", self.span_start, self.span_end)
    }
    fn body_json(&self) -> Value {
        json!({ "raw_id": self.raw_id, "span": self.span() })
    }
}

// ── drafts and submissions (caller data) ────────────────────

/// A lesson as proposed by its distiller.
#[derive(Debug, Clone, PartialEq)]
pub struct LessonDraft {
    pub name: String,
    /// The trigger condition ("when X").
    pub when: String,
    /// The action ("do Y").
    pub do_act: String,
    /// The reason ("because Z").
    pub because: String,
    /// Evidence the rule was distilled from. Non-empty or
    /// the filing is refused.
    pub evidence: Vec<EvidenceCite>,
    /// The scope the lesson files into. Every cited record
    /// must live in this scope.
    pub scope: String,
    pub valid_from_ms: Option<i64>,
}

impl LessonDraft {
    /// The lesson's statement: the text that is indexed,
    /// recalled, and handed to the conflict engine.
    pub fn statement(&self) -> String {
        format!(
            "When {}, do {}, because {}",
            self.when, self.do_act, self.because
        )
    }
}

/// A skill as proposed by its author.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillDraft {
    pub name: String,
    /// The procedure, as data: ordered step texts.
    pub steps: Vec<String>,
    pub scope: String,
    /// The registry id of the recorded run that proves
    /// this procedure was executed. See [`Lessons::record_run`].
    pub run_id: String,
    pub valid_from_ms: Option<i64>,
}

impl SkillDraft {
    pub fn statement(&self) -> String {
        format!("Skill {}: {}", self.name, self.steps.join("; "))
    }
}

/// One executed run of a procedure, submitted by whoever
/// ran it. The hashes are the caller's sha256 hex digests
/// of the run's inputs and outputs; this layer records
/// them, it does not recompute them from payloads it
/// never sees.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSubmission {
    pub skill_name: String,
    pub scope: String,
    pub inputs_hash: String,
    pub outputs_hash: String,
    pub exit_status: i32,
    pub ts_observed_ms: i64,
}

/// A caller's outcome receipt for a lesson: the outcome
/// record (already ingested into the spine) cited
/// byte-exactly, plus the caller's attestation. The
/// attestation is the caller's judgment — this layer
/// records it verbatim and never re-derives it.
#[derive(Debug, Clone, PartialEq)]
pub struct OutcomeSubmission {
    /// The standing lesson head the outcome is about.
    pub lesson_head_id: String,
    /// Citation of the outcome record.
    pub evidence: EvidenceCite,
    /// Caller attests the lesson was followed.
    pub followed: bool,
    /// Caller attests following it worked.
    pub worked: bool,
    pub close_at_ms: i64,
}

// ── registry records (runs + outcome links) ─────────────────

/// One registry record as read back. `id` is the sha256 of
/// the record's canonical form chained over `prev_hash`.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistryRecord {
    pub id: String,
    pub prev_hash: String,
    /// "run" or "outcome".
    pub kind: String,
    pub payload: Value,
}

/// What `record_run` returns: the registry id of the run
/// record, and the spine raw record that carries the
/// run's canonical summary (the record a skill cites).
#[derive(Debug, Clone, PartialEq)]
pub struct RunReceipt {
    pub run_id: String,
    pub raw_id: String,
}

/// What `record_outcome` returns.
#[derive(Debug, Clone, PartialEq)]
pub enum OutcomeResult {
    /// The link is recorded; the lesson was not promoted
    /// (not followed, or followed and did not work). Its
    /// state and verification are unchanged.
    Recorded { outcome_id: String },
    /// Followed + worked: the head was superseded by a
    /// Proven successor carrying the outcome link. The
    /// original is intact; lineage resolves.
    Promoted {
        outcome_id: String,
        successor: Assertion,
        closed: Assertion,
    },
}

/// A filed lesson or skill, as read back from the spine.
#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralView {
    pub assertion_id: String,
    /// "lesson" or "skill".
    pub kind: String,
    pub name: String,
    pub statement: String,
    pub scope: String,
    pub state: State,
    /// unverified | verified (SPEC §1.2 verification field,
    /// distinct from the ternary state).
    pub verification: String,
    /// The parsed body (steps for a skill, when/do/because
    /// + evidence for a lesson, run/outcome refs).
    pub body: Value,
    pub provenance: String,
}

// ── errors ──────────────────────────────────────────────────

#[derive(Debug)]
pub enum LessonError {
    /// A citation failed validation: record not held, span
    /// out of bounds, or the bytes at the span are not the
    /// claimed quote. Nothing was filed.
    CitationInvalid {
        raw_id: String,
        span: String,
        reason: String,
    },
    /// A lesson was proposed with no evidence at all.
    NoEvidence { name: String },
    /// A cited record lives in a different scope than the
    /// record being filed: evidence cannot be laundered
    /// across scopes.
    ScopeMismatch {
        expected: String,
        found: String,
        raw_id: String,
    },
    /// A skill was filed naming a run this layer never
    /// recorded. No paper skills.
    RunReceiptMissing { run_id: String },
    /// The named run exists but is for a different skill
    /// or scope than the draft.
    RunMismatch { run_id: String, detail: String },
    /// The named run did not succeed (exit status != 0):
    /// it proves an attempt, not an execution that worked.
    RunNotSuccessful { run_id: String, exit_status: i32 },
    /// The conflict engine did not decide `Supersede` for
    /// a requested lesson replacement; nothing retired.
    ConflictRefused { decision: Decision, rule: String },
    /// The named assertion is not a lesson/skill head.
    NotProcedural { id: String },
    /// The named assertion does not exist in the spine.
    NotFound { id: String },
    Invalid(String),
    Registry(String),
    Store(String),
    Spine(SpineError),
    Index(IndexError),
}

impl fmt::Display for LessonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LessonError::CitationInvalid {
                raw_id,
                span,
                reason,
            } => write!(f, "citation invalid (raw {raw_id}#{span}): {reason}"),
            LessonError::NoEvidence { name } => {
                write!(f, "lesson '{name}' has no evidence citation; refused")
            }
            LessonError::ScopeMismatch {
                expected,
                found,
                raw_id,
            } => write!(
                f,
                "scope mismatch: record {raw_id} lives in '{found}', filing scope is '{expected}'"
            ),
            LessonError::RunReceiptMissing { run_id } => {
                write!(f, "run receipt {run_id} not recorded; skill refused")
            }
            LessonError::RunMismatch { run_id, detail } => {
                write!(f, "run {run_id} does not match the skill draft: {detail}")
            }
            LessonError::RunNotSuccessful {
                run_id,
                exit_status,
            } => write!(
                f,
                "run {run_id} exited {exit_status}; a failed run does not verify a skill"
            ),
            LessonError::ConflictRefused { decision, rule } => write!(
                f,
                "conflict engine decided {} (rule {rule}); supersession refused",
                decision.code()
            ),
            LessonError::NotProcedural { id } => {
                write!(f, "assertion {id} is not a lesson/skill head")
            }
            LessonError::NotFound { id } => write!(f, "assertion {id} not found"),
            LessonError::Invalid(m) => write!(f, "invalid: {m}"),
            LessonError::Registry(m) => write!(f, "registry: {m}"),
            LessonError::Store(m) => write!(f, "store: {m}"),
            LessonError::Spine(e) => write!(f, "spine: {e}"),
            LessonError::Index(e) => write!(f, "index: {e}"),
        }
    }
}

impl std::error::Error for LessonError {}

impl From<SpineError> for LessonError {
    fn from(e: SpineError) -> Self {
        LessonError::Spine(e)
    }
}

impl From<IndexError> for LessonError {
    fn from(e: IndexError) -> Self {
        LessonError::Index(e)
    }
}

// ── hashing helpers ─────────────────────────────────────────

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn q(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

const REGISTRY_GENESIS: &str = "GENESIS";

// ── the layer ───────────────────────────────────────────────

pub struct Lessons {
    dir: PathBuf,
    spine: Spine,
    index: Index,
    engine: ConflictEngine,
    filter_config: FilterConfig,
    registry: Vec<RegistryRecord>,
}

impl Lessons {
    /// Open the layer rooted at `dir`: canonical spine at
    /// `dir/spine`, receipt registry at `dir/registry.jsonl`
    /// (loaded and chain-verified, fail-closed), and a
    /// fresh-generation mneme-index read model at
    /// `dir/index/gen-<n>` rebuilt by replaying the spine's
    /// receipt chain (prior generations left in place,
    /// untouched — the WO-M13 pattern).
    pub fn open(
        dir: &Path,
        actor: &str,
        key: &[u8],
        config: LessonsConfig,
    ) -> Result<Self, LessonError> {
        std::fs::create_dir_all(dir)
            .map_err(|e| LessonError::Store(format!("create {}: {e}", dir.display())))?;
        let spine = Spine::open(&dir.join("spine"), actor, key)?;
        let registry = Self::load_registry(dir)?;
        Self::verify_registry_chain(&registry)?;

        let gen_path = dir.join("index-generation");
        let prev_gen: u64 = std::fs::read_to_string(&gen_path)
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0);
        let gen = prev_gen + 1;
        std::fs::write(&gen_path, format!("{gen}\n"))
            .map_err(|e| LessonError::Store(format!("write index generation: {e}")))?;
        let index = Index::open(
            &dir.join("index").join(format!("gen-{gen}")),
            actor,
            key,
            config.retrieval,
        )?;

        let mut layer = Lessons {
            dir: dir.to_path_buf(),
            spine,
            index,
            engine: ConflictEngine::new(config.conflict),
            filter_config: config.filter,
            registry,
        };
        layer.rebuild_read_model()?;
        Ok(layer)
    }

    // ── accessors (the spine is authoritative) ──────────

    pub fn spine_mut(&mut self) -> &mut Spine {
        &mut self.spine
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    pub fn registry(&self) -> &[RegistryRecord] {
        &self.registry
    }

    /// Ingest a source record into the spine (evidence and
    /// outcome records enter here, through the spine's own
    /// receipted ingest).
    pub fn ingest_record(
        &mut self,
        new: NewRawRecord,
        ts: &str,
    ) -> Result<RawRecord, LessonError> {
        match self.spine.ingest(new, ts)? {
            IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => Ok(r),
        }
    }

    // ── citation validation (the WO-M06 discipline) ─────

    /// Validate one citation byte-exactly against the held
    /// raw record, and check the record's scope when the
    /// filing scope is given.
    fn validate_cite(
        &self,
        cite: &EvidenceCite,
        filing_scope: Option<&str>,
    ) -> Result<RawRecord, LessonError> {
        let invalid = |reason: String| LessonError::CitationInvalid {
            raw_id: cite.raw_id.clone(),
            span: cite.span(),
            reason,
        };
        let rec = self.spine.get_raw(&cite.raw_id).ok_or_else(|| {
            invalid("raw record is not held by this spine".to_string())
        })?;
        if cite.span_end > rec.text.len() || cite.span_start > cite.span_end {
            return Err(invalid(format!(
                "span out of bounds for a {}-byte record",
                rec.text.len()
            )));
        }
        if rec.text[cite.span_start..cite.span_end] != *cite.quote.as_bytes() {
            return Err(invalid(
                "the bytes at the cited span are not the claimed quote".to_string(),
            ));
        }
        if let Some(scope) = filing_scope {
            if rec.scope != scope {
                return Err(LessonError::ScopeMismatch {
                    expected: scope.to_string(),
                    found: rec.scope.clone(),
                    raw_id: cite.raw_id.clone(),
                });
            }
        }
        Ok(rec)
    }

    // ── lessons ─────────────────────────────────────────

    /// File a lesson. Every citation is validated before
    /// anything is filed: a single bad citation refuses
    /// the whole lesson and stores nothing. Files as
    /// `claimed` / `unverified`.
    pub fn file_lesson(
        &mut self,
        draft: &LessonDraft,
        ts: &str,
    ) -> Result<Assertion, LessonError> {
        if draft.name.trim().is_empty() {
            return Err(LessonError::Invalid("lesson name is empty".into()));
        }
        if draft.evidence.is_empty() {
            return Err(LessonError::NoEvidence {
                name: draft.name.clone(),
            });
        }
        // Validate ALL citations first — refusal is atomic.
        for cite in &draft.evidence {
            self.validate_cite(cite, Some(&draft.scope))?;
        }
        let body = json!({
            "kind": "lesson",
            "name": draft.name,
            "when": draft.when,
            "do": draft.do_act,
            "because": draft.because,
            "statement": draft.statement(),
            "scope": draft.scope,
            "evidence": draft.evidence.iter().map(|c| c.body_json()).collect::<Vec<_>>(),
            "verification": "unverified",
        });
        let first = &draft.evidence[0];
        let input = AssertionInput {
            subject: format!("lesson:{}", draft.name),
            predicate: "lesson".into(),
            object: Term::literal(body),
            state: State::Claimed,
            raw_id: first.raw_id.clone(),
            span: first.span(),
            valid_from_ms: draft.valid_from_ms,
        };
        let a = self.spine.file_assertion(&input, ts)?;
        self.mirror(&a)?;
        Ok(a)
    }

    /// Replace a standing lesson with a newer one, through
    /// mneme-conflict: the pair (new statement, old
    /// statement) is decided by the engine, and only a
    /// `Supersede` decision retires the old head — via the
    /// spine's receipted supersession, original intact.
    /// Any other decision refuses with the decision named.
    pub fn supersede_lesson(
        &mut self,
        old_head_id: &str,
        draft: &LessonDraft,
        close_at_ms: i64,
        ts: &str,
    ) -> Result<(Assertion, PairDecision), LessonError> {
        let old = self
            .spine
            .get_assertion(old_head_id)?
            .ok_or_else(|| LessonError::NotFound {
                id: old_head_id.to_string(),
            })?;
        let old_view = self.view_of_head(&old)?;
        if draft.evidence.is_empty() {
            return Err(LessonError::NoEvidence {
                name: draft.name.clone(),
            });
        }
        for cite in &draft.evidence {
            self.validate_cite(cite, Some(&draft.scope))?;
        }
        let new_body = json!({
            "kind": "lesson",
            "name": draft.name,
            "when": draft.when,
            "do": draft.do_act,
            "because": draft.because,
            "statement": draft.statement(),
            "scope": draft.scope,
            "evidence": draft.evidence.iter().map(|c| c.body_json()).collect::<Vec<_>>(),
            "verification": "unverified",
        });
        let first = &draft.evidence[0];
        let new_input = AssertionInput {
            subject: format!("lesson:{}", draft.name),
            predicate: "lesson".into(),
            object: Term::literal(new_body),
            state: State::Claimed,
            raw_id: first.raw_id.clone(),
            span: first.span(),
            valid_from_ms: Some(close_at_ms),
        };
        let new_view = self.statement_view(
            String::new(),
            &draft.statement(),
            &format!("lesson:{}", draft.name),
            &draft.scope,
            self.actor_of(&first.raw_id),
            State::Claimed,
            Some(close_at_ms),
        );
        let decision = self.engine.decide(&new_view, &old_view);
        if decision.decision != Decision::Supersede {
            return Err(LessonError::ConflictRefused {
                decision: decision.decision,
                rule: decision.rule.clone(),
            });
        }
        let sup = self.spine.supersede(old_head_id, &new_input, close_at_ms, ts)?;
        self.mirror(&sup.successor)?;
        Ok((sup.successor, decision))
    }

    // ── outcome links ───────────────────────────────────

    /// Record a caller's outcome receipt for a lesson.
    /// The citation is validated byte-exactly; the link is
    /// appended to the registry. Followed + worked
    /// promotes: the head is superseded by a Proven
    /// successor whose body carries the outcome link and
    /// `verification: "verified"`, citing the same first
    /// evidence span. Any other attestation is recorded
    /// and promotes nothing. This layer records the link;
    /// the judgment is the caller's.
    pub fn record_outcome(
        &mut self,
        sub: &OutcomeSubmission,
        ts: &str,
    ) -> Result<OutcomeResult, LessonError> {
        let head = self
            .spine
            .get_assertion(&sub.lesson_head_id)?
            .ok_or_else(|| LessonError::NotFound {
                id: sub.lesson_head_id.clone(),
            })?;
        if head.predicate != "lesson" {
            return Err(LessonError::NotProcedural {
                id: sub.lesson_head_id.clone(),
            });
        }
        // The outcome record must be held and cited
        // byte-exactly. Its scope is its own business —
        // outcomes are reported from wherever the work
        // happened — so no scope check here.
        self.validate_cite(&sub.evidence, None)?;
        let payload = json!({
            "lesson_head_id": sub.lesson_head_id,
            "outcome_raw_id": sub.evidence.raw_id,
            "outcome_span": sub.evidence.span(),
            "followed": sub.followed,
            "worked": sub.worked,
            "ts": ts,
        });
        let outcome_id = self.append_registry("outcome", payload)?;

        if !(sub.followed && sub.worked) {
            return Ok(OutcomeResult::Recorded { outcome_id });
        }
        // Promote: same body + verification + outcome link,
        // state Proven, same provenance (the lesson's first
        // evidence citation — byte-exact by construction,
        // re-validated by the spine on filing).
        let mut body = body_of(&head).ok_or_else(|| LessonError::NotProcedural {
            id: head.id.clone(),
        })?;
        body["verification"] = json!("verified");
        body["outcome_ref"] = json!(outcome_id);
        let (raw_id, span) = parse_provenance(&head.provenance).ok_or_else(|| {
            LessonError::Invalid(format!("unparseable provenance {}", head.provenance))
        })?;
        let succ_input = AssertionInput {
            subject: head.subject.as_node().unwrap_or_default().to_string(),
            predicate: head.predicate.clone(),
            object: Term::literal(body),
            state: State::Proven,
            raw_id,
            span,
            valid_from_ms: Some(sub.close_at_ms),
        };
        let sup = self
            .spine
            .supersede(&head.id, &succ_input, sub.close_at_ms, ts)?;
        self.mirror(&sup.successor)?;
        Ok(OutcomeResult::Promoted {
            outcome_id,
            successor: sup.successor,
            closed: sup.closed,
        })
    }

    // ── runs and skills ─────────────────────────────────

    /// Record one executed run. The run's canonical
    /// summary is ingested into the spine as a raw record
    /// (the record a skill will cite), and the run is
    /// appended to the hash-chained registry.
    pub fn record_run(
        &mut self,
        run: &RunSubmission,
        ts: &str,
    ) -> Result<RunReceipt, LessonError> {
        if run.skill_name.trim().is_empty() {
            return Err(LessonError::Invalid("run skill_name is empty".into()));
        }
        if !is_sha256_hex(&run.inputs_hash) || !is_sha256_hex(&run.outputs_hash) {
            return Err(LessonError::Invalid(
                "run inputs_hash/outputs_hash must be sha256 hex digests".into(),
            ));
        }
        let summary = run_summary(run);
        let rec = self.ingest_record(
            NewRawRecord {
                source_kind: mneme_raw::SourceKind::Tool,
                speaker: "skill-runner".into(),
                session_id: "mneme-lessons".into(),
                ts_observed_ms: run.ts_observed_ms,
                ts_valid_ms: None,
                text: summary.as_bytes().to_vec(),
                provenance_ref: format!("skill-run:{}", run.skill_name),
                scope: run.scope.clone(),
            },
            ts,
        )?;
        let payload = json!({
            "skill_name": run.skill_name,
            "scope": run.scope,
            "inputs_hash": run.inputs_hash,
            "outputs_hash": run.outputs_hash,
            "exit_status": run.exit_status,
            "raw_id": rec.id,
            "ts": ts,
        });
        let run_id = self.append_registry("run", payload)?;
        Ok(RunReceipt {
            run_id,
            raw_id: rec.id,
        })
    }

    /// Verify a recorded run: the registry chain is intact,
    /// the record exists, and the spine still holds the
    /// run's raw record with exactly the canonical summary
    /// bytes the registry fields imply.
    pub fn verify_run(&self, run_id: &str) -> Result<bool, LessonError> {
        Self::verify_registry_chain(&self.registry)?;
        let Some(rec) = self.registry.iter().find(|r| r.id == run_id) else {
            return Ok(false);
        };
        if rec.kind != "run" {
            return Ok(false);
        }
        let p = &rec.payload;
        let (Some(skill_name), Some(inputs_hash), Some(outputs_hash), Some(exit_status), Some(raw_id)) = (
            p["skill_name"].as_str(),
            p["inputs_hash"].as_str(),
            p["outputs_hash"].as_str(),
            p["exit_status"].as_i64(),
            p["raw_id"].as_str(),
        ) else {
            return Ok(false);
        };
        let run = RunSubmission {
            skill_name: skill_name.to_string(),
            scope: p["scope"].as_str().unwrap_or_default().to_string(),
            inputs_hash: inputs_hash.to_string(),
            outputs_hash: outputs_hash.to_string(),
            exit_status: exit_status as i32,
            ts_observed_ms: 0,
        };
        let Some(raw) = self.spine.get_raw(raw_id) else {
            return Ok(false);
        };
        Ok(raw.text == run_summary(&run).as_bytes())
    }

    /// File a skill. Requires the named run to be recorded
    /// under the same skill name and scope with exit
    /// status 0 — otherwise a typed refusal and nothing
    /// stored. The skill assertion cites the run's raw
    /// record in full: its provenance IS the execution
    /// receipt.
    pub fn file_skill(
        &mut self,
        draft: &SkillDraft,
        ts: &str,
    ) -> Result<Assertion, LessonError> {
        if draft.name.trim().is_empty() || draft.steps.is_empty() {
            return Err(LessonError::Invalid(
                "a skill needs a name and at least one step".into(),
            ));
        }
        let run = self
            .registry
            .iter()
            .find(|r| r.id == draft.run_id && r.kind == "run")
            .ok_or_else(|| LessonError::RunReceiptMissing {
                run_id: draft.run_id.clone(),
            })?;
        let p = run.payload.clone();
        if p["skill_name"].as_str() != Some(draft.name.as_str()) {
            return Err(LessonError::RunMismatch {
                run_id: draft.run_id.clone(),
                detail: format!(
                    "run is for skill '{}', draft is '{}'",
                    p["skill_name"].as_str().unwrap_or_default(),
                    draft.name
                ),
            });
        }
        if p["scope"].as_str() != Some(draft.scope.as_str()) {
            return Err(LessonError::RunMismatch {
                run_id: draft.run_id.clone(),
                detail: format!(
                    "run scope is '{}', draft scope is '{}'",
                    p["scope"].as_str().unwrap_or_default(),
                    draft.scope
                ),
            });
        }
        let exit_status = p["exit_status"].as_i64().unwrap_or(-1) as i32;
        if exit_status != 0 {
            return Err(LessonError::RunNotSuccessful {
                run_id: draft.run_id.clone(),
                exit_status,
            });
        }
        let raw_id = p["raw_id"]
            .as_str()
            .ok_or_else(|| LessonError::Registry("run record has no raw_id".into()))?
            .to_string();
        let raw = self.spine.get_raw(&raw_id).ok_or_else(|| {
            LessonError::Registry(format!("run raw record {raw_id} not held"))
        })?;
        let body = json!({
            "kind": "skill",
            "name": draft.name,
            "steps": draft.steps,
            "statement": draft.statement(),
            "scope": draft.scope,
            "run_ref": draft.run_id,
            "run_raw_id": raw_id,
            "verification": "verified",
        });
        let input = AssertionInput {
            subject: format!("skill:{}", draft.name),
            predicate: "skill".into(),
            object: Term::literal(body),
            state: State::Claimed,
            raw_id: raw.id.clone(),
            span: format!("0..{}", raw.text.len()),
            valid_from_ms: draft.valid_from_ms,
        };
        let a = self.spine.file_assertion(&input, ts)?;
        self.mirror(&a)?;
        Ok(a)
    }

    // ── read paths ──────────────────────────────────────

    /// The standing lesson/skill head for `name` in
    /// `kind` ("lesson" | "skill"), from the spine (the
    /// authoritative read): among standing heads with the
    /// subject, the one with the latest valid_from.
    pub fn get_procedural(
        &mut self,
        kind: &str,
        name: &str,
        at_ms: i64,
    ) -> Result<Option<ProceduralView>, LessonError> {
        let subject = format!("{kind}:{name}");
        let mut best: Option<Assertion> = None;
        for a in self.spine.lookup_current(at_ms)? {
            if a.predicate == kind && a.subject.as_node() == Some(subject.as_str()) {
                let better = match &best {
                    None => true,
                    Some(b) => a.valid_from_ms >= b.valid_from_ms,
                };
                if better {
                    best = Some(a);
                }
            }
        }
        Ok(best.as_ref().and_then(|a| view_of_assertion(a)))
    }

    /// Recall through mneme-index (the layer's read
    /// model): hybrid search over the mirrored statements.
    pub fn recall(
        &self,
        query: &str,
        today: mneme_index::date::Date,
        limit: usize,
    ) -> Vec<mneme_index::Hit> {
        self.index.search(query, today, limit)
    }

    // ── views ───────────────────────────────────────────

    fn actor_of(&self, raw_id: &str) -> Option<String> {
        self.spine.get_raw(raw_id).map(|r| r.speaker.clone())
    }

    /// A FactView over a lesson head, built from its
    /// statement (the text the conflict engine judges),
    /// with labels from the filter and standing from the
    /// spine.
    fn view_of_head(&self, a: &Assertion) -> Result<FactView, LessonError> {
        let body = body_of(a).ok_or_else(|| LessonError::NotProcedural { id: a.id.clone() })?;
        let statement = body["statement"]
            .as_str()
            .ok_or_else(|| LessonError::NotProcedural { id: a.id.clone() })?
            .to_string();
        let scope = body["scope"].as_str().unwrap_or_default().to_string();
        let actor = parse_provenance(&a.provenance)
            .and_then(|(raw_id, _)| self.actor_of(&raw_id));
        Ok(self.statement_view(
            a.id.clone(),
            &statement,
            a.subject.as_node().unwrap_or_default(),
            &scope,
            actor,
            a.state,
            a.valid_from_ms,
        ))
    }

    fn statement_view(
        &self,
        id: String,
        statement: &str,
        subject: &str,
        scope: &str,
        actor: Option<String>,
        state: State,
        valid_from_ms: Option<i64>,
    ) -> FactView {
        let labels = match filter(statement, &self.filter_config) {
            Verdict::Accepted(a) => a.labels,
            Verdict::Rejected(_) => Labels {
                topic: None,
                slot: None,
                kind: mneme_filter::Kind::Fact,
                cardinality: None,
                safety: false,
            },
        };
        FactView {
            id,
            text: statement.to_string(),
            subject: Some(subject.to_string()),
            scope: Some(scope.to_string()),
            actor,
            topic: labels.topic,
            slot: labels.slot,
            kind: labels.kind,
            cardinality: labels.cardinality,
            safety: labels.safety,
            state,
            valid_from_ms,
        }
    }

    // ── read-model mirror (the WO-M13 pattern) ──────────

    /// Replay the spine's receipt chain into the read
    /// model: every filed lesson/skill head and every
    /// superseding successor, under its assertion id.
    fn rebuild_read_model(&mut self) -> Result<(), LessonError> {
        let receipts = self.spine.receipts().to_vec();
        let mut mirrored: std::collections::HashSet<String> =
            self.index.doc_metas().into_iter().map(|m| m.key).collect();
        for env in &receipts {
            let Some(payload) = env.get("payload") else {
                continue;
            };
            let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let id_field = match kind {
                "assertion_filed" => "assertion_id",
                "assertion_superseded" => "successor_id",
                _ => continue,
            };
            if let Some(id) = payload.get(id_field).and_then(|v| v.as_str()) {
                if !mirrored.contains(id) {
                    if let Some(a) = self.spine.get_assertion(id)? {
                        if a.predicate == "lesson" || a.predicate == "skill" {
                            self.mirror(&a)?;
                        }
                    }
                    mirrored.insert(id.to_string());
                }
            }
        }
        Ok(())
    }

    /// Mirror one lesson/skill assertion into the read
    /// model: text is the assertion's statement, scope is
    /// the cited raw record's scope, date is its
    /// valid_from day.
    fn mirror(&mut self, a: &Assertion) -> Result<(), LessonError> {
        let Some(body) = body_of(a) else {
            return Ok(());
        };
        let Some(statement) = body["statement"].as_str() else {
            return Ok(());
        };
        let (raw_id, _) = parse_provenance(&a.provenance).ok_or_else(|| {
            LessonError::Invalid(format!("unparseable provenance {}", a.provenance))
        })?;
        let raw = self.spine.get_raw(&raw_id).ok_or_else(|| {
            LessonError::Invalid(format!("mirror: raw {raw_id} not held"))
        })?;
        let date = mneme_index::date::Date::from_days(
            a.valid_from_ms
                .unwrap_or(raw.ts_observed_ms)
                .div_euclid(86_400_000),
        )
        .ok_or_else(|| LessonError::Invalid("mirror: date out of range".into()))?;
        self.index
            .ingest_full(&a.id, date, statement, a.state, &raw.scope)?;
        Ok(())
    }

    // ── registry (append-only, hash-chained) ────────────

    fn registry_path(dir: &Path) -> PathBuf {
        dir.join("registry.jsonl")
    }

    fn load_registry(dir: &Path) -> Result<Vec<RegistryRecord>, LessonError> {
        let p = Self::registry_path(dir);
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = std::fs::File::open(&p)
            .map_err(|e| LessonError::Store(format!("open {}: {e}", p.display())))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line =
                line.map_err(|e| LessonError::Store(format!("read line {}: {e}", i + 1)))?;
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(&line)
                .map_err(|e| LessonError::Registry(format!("parse line {}: {e}", i + 1)))?;
            let rec = RegistryRecord {
                id: v["id"].as_str().unwrap_or_default().to_string(),
                prev_hash: v["prev_hash"].as_str().unwrap_or_default().to_string(),
                kind: v["kind"].as_str().unwrap_or_default().to_string(),
                payload: v["payload"].clone(),
            };
            out.push(rec);
        }
        Ok(out)
    }

    /// The canonical string a registry id binds: previous
    /// hash + kind + payload in a fixed field order.
    fn registry_canonical(prev_hash: &str, kind: &str, payload: &Value) -> String {
        let payload_str = serde_json::to_string(payload).unwrap_or_default();
        format!(
            "{{\"prev_hash\":{},\"kind\":{},\"payload\":{}}}",
            q(prev_hash),
            q(kind),
            payload_str
        )
    }

    fn verify_registry_chain(records: &[RegistryRecord]) -> Result<(), LessonError> {
        let mut prev = REGISTRY_GENESIS.to_string();
        for (i, r) in records.iter().enumerate() {
            if r.prev_hash != prev {
                return Err(LessonError::Registry(format!(
                    "record {}: prev_hash does not chain",
                    i + 1
                )));
            }
            let expect = sha256_hex(Self::registry_canonical(&r.prev_hash, &r.kind, &r.payload).as_bytes());
            if expect != r.id {
                return Err(LessonError::Registry(format!(
                    "record {}: id does not match its content",
                    i + 1
                )));
            }
            prev = r.id.clone();
        }
        Ok(())
    }

    fn append_registry(&mut self, kind: &str, payload: Value) -> Result<String, LessonError> {
        let prev = self
            .registry
            .last()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| REGISTRY_GENESIS.to_string());
        let id = sha256_hex(Self::registry_canonical(&prev, kind, &payload).as_bytes());
        let rec = RegistryRecord {
            id: id.clone(),
            prev_hash: prev,
            kind: kind.to_string(),
            payload,
        };
        let line = serde_json::to_string(&json!({
            "id": rec.id,
            "prev_hash": rec.prev_hash,
            "kind": rec.kind,
            "payload": rec.payload,
        }))
        .map_err(|e| LessonError::Registry(format!("serialize record: {e}")))?;
        let p = Self::registry_path(&self.dir);
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| LessonError::Store(format!("open {}: {e}", p.display())))?;
        writeln!(f, "{line}")
            .map_err(|e| LessonError::Store(format!("append registry: {e}")))?;
        f.sync_data()
            .map_err(|e| LessonError::Store(format!("sync registry: {e}")))?;
        self.registry.push(rec);
        Ok(id)
    }
}

// ── shared helpers ──────────────────────────────────────────

/// The canonical summary bytes of a run: the exact text
/// ingested into the spine and re-derived at verify time.
fn run_summary(run: &RunSubmission) -> String {
    format!(
        "skill-run skill={} inputs={} outputs={} exit={}",
        run.skill_name, run.inputs_hash, run.outputs_hash, run.exit_status
    )
}

/// The structured body of a lesson/skill assertion, when
/// the assertion is one (object is a literal JSON object
/// carrying a "kind" of lesson/skill).
fn body_of(a: &Assertion) -> Option<Value> {
    match &a.object {
        Term::Literal { value } if value.is_object() => {
            let kind = value["kind"].as_str()?;
            if kind == "lesson" || kind == "skill" {
                Some(value.clone())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn view_of_assertion(a: &Assertion) -> Option<ProceduralView> {
    let body = body_of(a)?;
    Some(ProceduralView {
        assertion_id: a.id.clone(),
        kind: body["kind"].as_str()?.to_string(),
        name: body["name"].as_str()?.to_string(),
        statement: body["statement"].as_str()?.to_string(),
        scope: body["scope"].as_str()?.to_string(),
        state: a.state,
        verification: body["verification"]
            .as_str()
            .unwrap_or("unverified")
            .to_string(),
        body,
        provenance: a.provenance.clone(),
    })
}

fn parse_provenance(p: &str) -> Option<(String, String)> {
    let rest = p.strip_prefix("raw:")?;
    let (id, span) = rest.split_once('#')?;
    Some((id.to_string(), span.to_string()))
}
