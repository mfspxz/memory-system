//! `mneme-boot` — the bootstrap assembler.
//!
//! An agent starts SMALL. It does not carry memory of everything; it
//! carries exactly four things, assembled here and nowhere else:
//!
//! 1. **Who it is** — an identity chain and a grant, presented to
//!    `mneme-gate` (WO-A01). The gate's verdict is the bundle's
//!    identity slot: granted (handle, presentation record, evaluation
//!    trace hash) or refused (the gate's typed reason, verbatim).
//! 2. **How to read the manual, and the manual for its job** — the
//!    universal manual format is small and fixed, so the how-to rides
//!    every bundle; the job's own sections come through a
//!    [`ManualResolver`] (the interface `mneme-manual` implements).
//!    A job with no manual gets an honest `NoManual`, never filler.
//! 3. **Where it stands** — a [`ProjectionRequest`] in Amendment 01
//!    §A2.1's shape: anchors, layers, depth, temporal position, state
//!    ceiling, hop bands. Boot stakes the position and hashes the
//!    request; building the projection is the perspective engine's
//!    job, not boot's.
//! 4. **How to ask for more** — recall handles: opaque, grant-bound
//!    tokens, one per recall channel. A handle is the *means to ask*;
//!    it carries no memory content.
//!
//! Nothing else is in the bundle. There is no field that can hold a
//! raw record, an assertion, or a corpus slice — boundedness is a
//! property of these types, and [`BootLimits`] (caller-supplied, no
//! defaults) caps even the manual sections a resolver hands back.
//!
//! Boundary law: boot mutates nothing outside the memory system's
//! own store. Its only contact with the world is the gate (which
//! stores nothing of the caller's memory) and the caller's resolver,
//! both read-only from boot's side. Time is an input: `now_ms` rides
//! the gate request; boot reads no clock.

use serde::Serialize;
use sha2::{Digest, Sha256};

use mneme_gate::{DenyReason, GateDecision, GateRequest, IdentityChain, MemoryGate};
use ref_credential_broker::CredentialBackend;
use ref_replay_registry::Registration;

// ---------------------------------------------------------------------
// The manual interface. `mneme-manual` implements this against the
// forged-manual corpus; boot builds against the trait only.
// ---------------------------------------------------------------------

/// What boot asks the manual system for: the manual for one job, in
/// one stated format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualQuery {
    pub job: String,
    pub format_ref: String,
}

/// One manual section, as resolved. Addressed in the universal
/// format (§part.section), titled, with its body text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualSection {
    pub address: String,
    pub title: String,
    pub body: String,
}

/// The resolver's honest answer: sections, or there is no manual
/// for this job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualOutcome {
    Sections(Vec<ManualSection>),
    NoManual,
}

/// A resolver failure (transport, corpus unavailable) — distinct
/// from "no manual exists", and reported as such.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualError(pub String);

impl std::fmt::Display for ManualError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "manual resolver: {}", self.0)
    }
}

impl std::error::Error for ManualError {}

/// The manual system's read surface, as boot consumes it.
pub trait ManualResolver {
    fn resolve(&self, query: &ManualQuery) -> Result<ManualOutcome, ManualError>;
}

/// How to read a manual in the universal format. This is format
/// knowledge, not memory: it is identical for every agent and every
/// job, small enough to ride every bundle, and it is what makes a
/// manual readable at all before any recall happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManualHowTo {
    pub format_ref: String,
    pub address_scheme: String,
    pub reading_rules: Vec<String>,
}

fn manual_how_to(format_ref: &str) -> ManualHowTo {
    ManualHowTo {
        format_ref: format_ref.to_string(),
        address_scheme: "sections are addressed §<part>.<section> (e.g. §3.7); \
                         every cross-reference is one of these addresses"
            .to_string(),
        reading_rules: vec![
            "Read the sections for your job; a section's stated law is the job's contract."
                .to_string(),
            "Resolve every §-cross-reference you rely on before acting on the section."
                .to_string(),
            "Where the manual is silent, the job is unspecified there — recall or ask; \
             do not improvise a procedure."
                .to_string(),
        ],
    }
}

// ---------------------------------------------------------------------
// Position: the projection request (Amendment 01 §A2.1 shape).
// ---------------------------------------------------------------------

/// A projection request, exactly the inputs §A2.1 names: who is
/// reading (post-gate), for what task, standing on which anchors,
/// over which layers, to what depth, at what temporal position,
/// under what state ceiling, with which hop bands (caller knobs —
/// the doctrine's 2/4 arrive as data, never as constants here).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectionRequest {
    pub reader_handle_id: String,
    pub chain: IdentityChain,
    pub task: String,
    pub anchors: Vec<String>,
    pub layers: Vec<String>,
    pub depth: u32,
    pub as_of_ms: i64,
    pub state_ceiling: String,
    pub hot_hops: u32,
    pub warm_hops: u32,
}

// ---------------------------------------------------------------------
// Recall handles.
// ---------------------------------------------------------------------

/// One recall channel: the kind of "more" an agent can ask for.
pub const RECALL_CHANNELS: [&str; 3] = ["by_anchor", "by_query", "successors"];

/// The means to ask the memory system for more, on demand. Opaque,
/// bound to the grant that boot was allowed under (handle id +
/// gate trace), scoped to the position's scope and state ceiling.
/// Carries no content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecallHandle {
    pub channel: String,
    pub handle: String,
    pub scope: String,
    pub max_state: String,
}

fn recall_handle(grant_handle_id: &str, trace_sha256: &str, channel: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"mneme-boot/recall/v1|");
    h.update(grant_handle_id.as_bytes());
    h.update(b"|");
    h.update(trace_sha256.as_bytes());
    h.update(b"|");
    h.update(channel.as_bytes());
    hex::encode(h.finalize())
}

// ---------------------------------------------------------------------
// Limits: caller-supplied, no defaults. These are the bundle's hard
// bounds; a resolver or a request that exceeds them degrades the
// affected slot to a typed refusal, never a silent truncation.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootLimits {
    pub max_manual_sections: usize,
    pub max_section_bytes: usize,
    pub max_bundle_bytes: usize,
}

// ---------------------------------------------------------------------
// The request and the bundle.
// ---------------------------------------------------------------------

/// Everything boot needs, stated by the caller. The gate request
/// carries identity + grant presentation; the rest is position and
/// job data.
#[derive(Debug, Clone)]
pub struct BootRequest {
    pub gate_request: GateRequest,
    pub policy_data: serde_json::Value,
    pub job: String,
    pub manual_format_ref: String,
    pub anchors: Vec<String>,
    pub layers: Vec<String>,
    pub depth: u32,
    pub as_of_ms: i64,
    pub state_ceiling: String,
    pub hot_hops: u32,
    pub warm_hops: u32,
    pub limits: BootLimits,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
pub enum IdentitySlot {
    Granted {
        handle_id: String,
        trace_sha256: String,
        presentation: Registration,
        chain: IdentityChain,
    },
    Refused {
        reason: DenyReason,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
pub enum ManualSlot {
    Ready {
        how_to: ManualHowTo,
        sections: Vec<ManualSection>,
    },
    NoManual {
        job: String,
        how_to: ManualHowTo,
    },
    Refused {
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
pub enum PositionSlot {
    Staked {
        request: ProjectionRequest,
        request_hash: String,
    },
    Refused {
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
pub enum RecallSlot {
    Handles { handles: Vec<RecallHandle> },
    Refused { detail: String },
}

/// The whole starting bundle. Four slots; each is filled or carries
/// a typed refusal. There is no fifth thing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BootBundle {
    pub identity: IdentitySlot,
    pub manual: ManualSlot,
    pub position: PositionSlot,
    pub recall: RecallSlot,
}

impl BootBundle {
    /// True only when every slot is filled: identity granted, a
    /// manual resolved (sections or an honest NoManual), position
    /// staked, handles issued.
    pub fn is_complete(&self) -> bool {
        matches!(self.identity, IdentitySlot::Granted { .. })
            && matches!(
                self.manual,
                ManualSlot::Ready { .. } | ManualSlot::NoManual { .. }
            )
            && matches!(self.position, PositionSlot::Staked { .. })
            && matches!(self.recall, RecallSlot::Handles { .. })
    }

    /// The bundle's size as it would cross a wire: canonical JSON
    /// bytes. The boundedness tests assert against this.
    pub fn serialized_size(&self) -> usize {
        serde_json::to_vec(self).map(|v| v.len()).unwrap_or(usize::MAX)
    }
}

fn deny_tag(reason: &DenyReason) -> &'static str {
    match reason {
        DenyReason::PolicyDataInvalid { .. } => "policy_data_invalid",
        DenyReason::UnknownGrant => "unknown_grant",
        DenyReason::GrantRevoked => "grant_revoked",
        DenyReason::GrantExpired { .. } => "grant_expired",
        DenyReason::ChainInvalid { .. } => "chain_invalid",
        DenyReason::ReplayedPresentation { .. } => "replayed_presentation",
        DenyReason::UseBudgetExhausted { .. } => "use_budget_exhausted",
        DenyReason::RegistryFailure { .. } => "registry_failure",
        DenyReason::PolicyDenied { .. } => "policy_denied",
        DenyReason::PolicyEvaluationAborted { .. } => "policy_evaluation_aborted",
    }
}

fn request_hash(request: &ProjectionRequest) -> String {
    let bytes = serde_json::to_vec(request).expect("a ProjectionRequest always serializes");
    hex::encode(Sha256::digest(&bytes))
}

/// Assemble the bundle. The gate decides identity first; the manual
/// resolves independently (knowing how to read, and what your job's
/// manual says, is not a memory grant); position and recall exist
/// only post-gate, so a refused identity refuses both, in their own
/// slots, with the gate's reason named.
pub fn boot<B: CredentialBackend, M: ManualResolver>(
    gate: &mut MemoryGate<B>,
    manuals: &M,
    req: BootRequest,
) -> BootBundle {
    let BootRequest {
        gate_request,
        policy_data,
        job,
        manual_format_ref,
        anchors,
        layers,
        depth,
        as_of_ms,
        state_ceiling,
        hot_hops,
        warm_hops,
        limits,
    } = req;

    // 1 — identity, through the gate and only through the gate.
    let decision = gate.decide(&gate_request, &policy_data);

    // 2 — the manual, through the caller's resolver, limits enforced.
    let how_to = manual_how_to(&manual_format_ref);
    let manual = match manuals.resolve(&ManualQuery {
        job: job.clone(),
        format_ref: manual_format_ref,
    }) {
        Ok(ManualOutcome::NoManual) => ManualSlot::NoManual {
            job: job.clone(),
            how_to: how_to.clone(),
        },
        Ok(ManualOutcome::Sections(sections)) => {
            if sections.len() > limits.max_manual_sections {
                ManualSlot::Refused {
                    detail: format!(
                        "manual for job {job} has {} sections, over the stated limit {}",
                        sections.len(),
                        limits.max_manual_sections
                    ),
                }
            } else if let Some(big) = sections
                .iter()
                .find(|s| s.body.len() > limits.max_section_bytes)
            {
                ManualSlot::Refused {
                    detail: format!(
                        "manual section {} is {} bytes, over the stated limit {}",
                        big.address,
                        big.body.len(),
                        limits.max_section_bytes
                    ),
                }
            } else {
                ManualSlot::Ready { how_to, sections }
            }
        }
        Err(e) => ManualSlot::Refused {
            detail: e.to_string(),
        },
    };

    // 3 + 4 — position and recall, post-gate only.
    let (identity, position, recall) = match decision {
        GateDecision::Allow {
            presentation,
            trace_sha256,
            ..
        } => {
            let request = ProjectionRequest {
                reader_handle_id: gate_request.handle_id.clone(),
                chain: gate_request.chain.clone(),
                task: job.clone(),
                anchors,
                layers,
                depth,
                as_of_ms,
                state_ceiling: state_ceiling.clone(),
                hot_hops,
                warm_hops,
            };
            let hash = request_hash(&request);
            let handles = RECALL_CHANNELS
                .iter()
                .map(|channel| RecallHandle {
                    channel: channel.to_string(),
                    handle: recall_handle(
                        &gate_request.handle_id,
                        &trace_sha256,
                        channel,
                    ),
                    scope: gate_request.ask.scope.clone(),
                    max_state: state_ceiling.clone(),
                })
                .collect();
            (
                IdentitySlot::Granted {
                    handle_id: gate_request.handle_id.clone(),
                    trace_sha256,
                    presentation,
                    chain: gate_request.chain.clone(),
                },
                PositionSlot::Staked {
                    request,
                    request_hash: hash,
                },
                RecallSlot::Handles { handles },
            )
        }
        GateDecision::Deny { reason, .. } => {
            let detail = format!("identity refused: {}", deny_tag(&reason));
            (
                IdentitySlot::Refused { reason },
                PositionSlot::Refused {
                    detail: detail.clone(),
                },
                RecallSlot::Refused { detail },
            )
        }
    };

    let mut bundle = BootBundle {
        identity,
        manual,
        position,
        recall,
    };

    // The final bound: if the assembled bundle exceeds the caller's
    // stated ceiling, the manual sections are the only slot that can
    // shrink, and they degrade to a typed refusal — never a silent
    // truncation, and identity/position/recall are never touched.
    if bundle.serialized_size() > limits.max_bundle_bytes {
        if let ManualSlot::Ready { .. } = bundle.manual {
            bundle.manual = ManualSlot::Refused {
                detail: format!(
                    "bundle would exceed the stated ceiling of {} bytes",
                    limits.max_bundle_bytes
                ),
            };
        }
    }

    bundle
}
