//! `mneme-gate` — WO-A01, the grant & gate binding (Amendment 01 §A1).
//!
//! One composed gate in front of memory reads and writes, built from
//! three organelles and nothing else:
//!
//! - org-028 `ref-credential-broker` mints the grant handles. The gate
//!   issues handles only through the broker (which refuses refs it
//!   cannot resolve, fail-closed) and revokes only through the broker.
//!   No secret value ever crosses this crate's surface: handles are
//!   opaque ids, exactly as the broker defines them.
//! - org-029 `ref-policy-gate` renders the verdict. The caller hands
//!   the gate a complete policy document as data on every call; the
//!   gate assembles the factual inputs, runs the evaluation, and
//!   returns the verdict with the evaluation's trace hash for the
//!   receipt. This crate ships no policy of its own — no rules, no
//!   named groupings, no fallback values. Policy data that is
//!   incomplete cannot even be parsed into org-029's policy type
//!   (every field is required there), and unparseable policy data is
//!   a denial here, never a pass.
//! - org-034 `ref-replay-registry` seals every presentation. A
//!   presentation is the seal of (handle id, request nonce); the
//!   first presentation registers, and a replay is refused with the
//!   original registration record attached to the refusal.
//!
//! The gate stores nothing of the caller's memory and grants nothing
//! on its own authority: it holds only the records of handles it
//! issued through the broker (their scope data and presentation
//! counts), and a handle it did not issue is not a grant as far as
//! this gate is concerned.
//!
//! Time is an input. `now_ms` arrives on every request; this crate
//! reads no clock of its own for any decision (the broker stamps
//! handle expiry at mint time, and the gate compares the caller's
//! `now_ms` against that stamp — expiry past the stamp is refused
//! intrinsically, MSX-081, and the comparison is also handed to
//! policy evaluation as the `grant_expired` fact).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use ref_credential_broker::{
    Broker, BrokerError, BrokerReceipt, CredentialBackend, CredentialRef, GrantHandle,
};
use ref_https_transport::{HttpsRequest, HttpsResponse, HttpsTransport, TransportError};
use ref_policy_gate::{evaluate, Evaluation, Inputs, Policy, Verdict};
use ref_replay_registry::{
    seal_of, MemoryStore, Registration, Registry, RegistryError, Retention,
    Verdict as SealVerdict,
};

// ---------------------------------------------------------------------
// Transport that cannot transport. The gate performs no HTTP: broker
// redemption (an actual credentialed request) is a different act from
// gate admission, and it does not happen here. Broker operations the
// gate does use — mint and revoke — never touch the transport.
// ---------------------------------------------------------------------

pub struct NoTransport;

impl HttpsTransport for NoTransport {
    fn send(&self, _req: &HttpsRequest) -> Result<HttpsResponse, TransportError> {
        Err(TransportError::Unsupported(
            "mneme-gate performs no HTTP".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------
// Identity chain (Amendment 01 §A1.2). Authority descends
// orgs > policies > humans > software > bots > API > MCP. Each link
// carries a Merkle inclusion proof for its leaf against the root its
// level committed; verification is deterministic recompute. A link's
// subject is an identifier only — a human link names an opaque
// commitment id, never a person: the chain proves a human terminus
// exists, it does not name them.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainLevel {
    Org,
    Policy,
    Human,
    Software,
    Bot,
    Api,
    Mcp,
}

impl ChainLevel {
    /// Position in the descent: lower is higher authority. A valid
    /// chain's ranks strictly increase link by link.
    pub fn rank(self) -> u8 {
        match self {
            ChainLevel::Org => 0,
            ChainLevel::Policy => 1,
            ChainLevel::Human => 2,
            ChainLevel::Software => 3,
            ChainLevel::Bot => 4,
            ChainLevel::Api => 5,
            ChainLevel::Mcp => 6,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ChainLevel::Org => "org",
            ChainLevel::Policy => "policy",
            ChainLevel::Human => "human",
            ChainLevel::Software => "software",
            ChainLevel::Bot => "bot",
            ChainLevel::Api => "api",
            ChainLevel::Mcp => "mcp",
        }
    }
}

/// One Merkle proof step: a sibling hash and which side it sits on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct ProofStep {
    pub sibling: String,
    pub sibling_is_left: bool,
}

/// One link of the identity chain, with its inclusion proof.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct ChainLink {
    pub level: ChainLevel,
    pub subject: String,
    /// The Merkle root the issuing level committed (64 hex chars).
    pub level_root: String,
    pub proof: Vec<ProofStep>,
}

/// The reader's identity chain, presented as data on every request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct IdentityChain {
    pub links: Vec<ChainLink>,
}

fn hash_pair(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(left);
    h.update(right);
    h.finalize().into()
}

fn decode_hash(s: &str) -> Option<[u8; 32]> {
    let bytes = hex::decode(s).ok()?;
    bytes.try_into().ok()
}

/// The leaf hash a link must prove inclusion for.
pub fn chain_leaf(level: ChainLevel, subject: &str) -> String {
    seal_of(format!("mneme-gate/chain-leaf/v1|{}|{}", level.as_str(), subject).as_bytes())
}

fn link_verifies(link: &ChainLink) -> bool {
    let leaf_hex = chain_leaf(link.level, &link.subject);
    let mut cur = match decode_hash(&leaf_hex) {
        Some(b) => b,
        None => return false,
    };
    for step in &link.proof {
        let sib = match decode_hash(&step.sibling) {
            Some(b) => b,
            None => return false,
        };
        cur = if step.sibling_is_left {
            hash_pair(&sib, &cur)
        } else {
            hash_pair(&cur, &sib)
        };
    }
    match decode_hash(&link.level_root) {
        Some(root) => cur == root,
        None => false,
    }
}

/// Facts the gate establishes about a chain before evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainFacts {
    /// Every link's proof recomputes to its stated root, and the
    /// levels descend in hierarchy order.
    pub verified: bool,
    /// A human-level link is present (meaningful only when verified).
    pub human_terminus_present: bool,
}

pub fn chain_facts(chain: &IdentityChain) -> ChainFacts {
    if chain.links.is_empty() {
        return ChainFacts {
            verified: false,
            human_terminus_present: false,
        };
    }
    let mut last_rank: Option<u8> = None;
    let mut human = false;
    for link in &chain.links {
        if !link_verifies(link) {
            return ChainFacts {
                verified: false,
                human_terminus_present: false,
            };
        }
        let rank = link.level.rank();
        if let Some(prev) = last_rank {
            if rank <= prev {
                return ChainFacts {
                    verified: false,
                    human_terminus_present: false,
                };
            }
        }
        last_rank = Some(rank);
        if link.level == ChainLevel::Human {
            human = true;
        }
    }
    ChainFacts {
        verified: true,
        human_terminus_present: human,
    }
}

// ---------------------------------------------------------------------
// Grant scope and scope ask. Both are caller data: the scope a grant
// carries is recorded verbatim at issuance, and the scope a request
// asks for is stated on the request. The gate attaches no meaning to
// the strings; meaning lives in the caller's policy document, which
// compares these facts like any others.
// ---------------------------------------------------------------------

/// The memory scope a grant covers, as data, recorded at issuance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct GrantScope {
    pub scopes: Vec<String>,
    pub layers: Vec<String>,
    pub ops: Vec<String>,
    pub max_state: String,
}

/// What one request asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct ScopeAsk {
    pub scope: String,
    pub layer: String,
    pub op: String,
    pub state: String,
}

/// One request at the gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct GateRequest {
    pub handle_id: String,
    pub chain: IdentityChain,
    pub ask: ScopeAsk,
    /// Per-request nonce: the presentation seal binds handle + nonce,
    /// so re-presenting the same request is the replayable act.
    pub nonce: String,
    pub now_ms: i64,
}

// ---------------------------------------------------------------------
// Decisions. Every path through `decide` ends in one of these; there
// is no path that ends in silence.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum DenyReason {
    /// The policy document could not be parsed into a complete
    /// policy at all (a required field absent, a value malformed).
    /// Underspecified policy data fails closed, by construction.
    PolicyDataInvalid { detail: String },
    /// The handle was never issued through this gate's broker.
    UnknownGrant,
    /// The handle was revoked through the broker.
    GrantRevoked,
    /// The handle's expiry stamp is in the past at the caller's
    /// stated `now_ms` (or `now_ms` is negative). Expiry is a gate
    /// intrinsic (MSX-081): it is refused here, before policy
    /// evaluation, so a caller policy that omits any EXPIRY gate
    /// cannot admit an expired grant.
    GrantExpired { expires_at_unix_ms: u64, now_ms: i64 },
    /// A chain link's proof does not recompute to its root, or the
    /// levels do not descend in order. As far as the gate is
    /// concerned, such a chain does not exist.
    ChainInvalid { detail: String },
    /// The same (handle, nonce) was presented before. The refusal
    /// carries the original registration record: first-seen instant
    /// and total presentation count, this presentation included.
    ReplayedPresentation { original: Registration },
    /// The handle's stated use budget is spent.
    UseBudgetExhausted { max_uses: u32, presentations: u64 },
    /// The seal registry itself failed (including saturation).
    RegistryFailure { detail: String },
    /// The caller's policy document evaluated to a denial.
    PolicyDenied { failed_gate: Option<String> },
    /// The caller's own policy configuration asked for evaluation to
    /// abort (org-029 reports this as an error, never a verdict).
    PolicyEvaluationAborted { detail: String },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum GateDecision {
    Allow {
        /// The first-presentation record for this request's seal.
        presentation: Registration,
        /// org-029's trace hash over the full evaluation record —
        /// the value that rides the caller's receipt.
        trace_sha256: String,
        evaluation: Evaluation,
    },
    Deny {
        reason: DenyReason,
        /// Present when an evaluation ran (policy denials); absent
        /// when the refusal happened before evaluation could run.
        #[serde(skip_serializing_if = "Option::is_none")]
        trace_sha256: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        evaluation: Option<Evaluation>,
    },
}

impl GateDecision {
    pub fn is_allow(&self) -> bool {
        matches!(self, GateDecision::Allow { .. })
    }

    pub fn trace_sha256(&self) -> Option<&str> {
        match self {
            GateDecision::Allow { trace_sha256, .. } => Some(trace_sha256),
            GateDecision::Deny { trace_sha256, .. } => trace_sha256.as_deref(),
        }
    }
}

fn deny(reason: DenyReason) -> GateDecision {
    GateDecision::Deny {
        reason,
        trace_sha256: None,
        evaluation: None,
    }
}

/// Failures of the gate's own operations (issuance, revocation) —
/// distinct from decisions, which are answers, not errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    Broker(String),
}

impl std::fmt::Display for GateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GateError::Broker(m) => write!(f, "mneme-gate broker: {m}"),
        }
    }
}

impl std::error::Error for GateError {}

impl From<BrokerError> for GateError {
    fn from(e: BrokerError) -> Self {
        GateError::Broker(e.to_string())
    }
}

impl From<RegistryError> for GateError {
    fn from(e: RegistryError) -> Self {
        GateError::Broker(e.to_string())
    }
}

struct IssuedGrant {
    handle: GrantHandle,
    scope: GrantScope,
    presentations: u64,
    revoked: bool,
}

/// The composed gate. Holds a broker, a seal registry, and the
/// issuance records of handles it minted — nothing else.
pub struct MemoryGate<B: CredentialBackend> {
    broker: Broker<B, NoTransport>,
    registry: Registry<MemoryStore>,
    issued: HashMap<String, IssuedGrant>,
}

impl<B: CredentialBackend> MemoryGate<B> {
    /// `retention` is the caller's stated seal-registry retention,
    /// passed through to org-034 untouched.
    pub fn new(backend: B, retention: Retention) -> Self {
        MemoryGate {
            broker: Broker::new(backend, NoTransport),
            registry: Registry::new(MemoryStore::new(), retention),
            issued: HashMap::new(),
        }
    }

    /// Mint a grant handle through the broker and record the memory
    /// scope it carries. The broker refuses refs it cannot resolve,
    /// so a handle for a nonexistent credential cannot be issued.
    pub fn issue_grant(
        &mut self,
        caller: &str,
        reference: &CredentialRef,
        scope_hosts: Vec<String>,
        ttl_ms: u64,
        max_uses: Option<u32>,
        scope: GrantScope,
    ) -> Result<GrantHandle, GateError> {
        let (handle, _receipt) =
            self.broker
                .grant(caller, reference, scope_hosts, ttl_ms, max_uses)?;
        self.issued.insert(
            handle.id.clone(),
            IssuedGrant {
                handle: handle.clone(),
                scope,
                presentations: 0,
                revoked: false,
            },
        );
        Ok(handle)
    }

    /// Revoke a handle through the broker and mark the gate's record.
    pub fn revoke(&mut self, caller: &str, handle_id: &str) -> Result<(), GateError> {
        self.broker.revoke_grant(caller, handle_id)?;
        if let Some(rec) = self.issued.get_mut(handle_id) {
            rec.revoked = true;
        }
        Ok(())
    }

    /// The broker's receipt log (issuance and revocation evidence).
    pub fn broker_receipts(&self) -> Vec<BrokerReceipt> {
        self.broker.receipts()
    }

    /// Decide one request against one caller-supplied policy
    /// document. Order of the composition, per §A1.1: the policy
    /// document must parse whole; the handle must be one this gate
    /// issued and has not revoked; the chain must verify; the
    /// presentation is sealed (a replay refuses here, carrying the
    /// original record, whatever the policy would have said); the
    /// use budget is checked; then the caller's policy evaluates
    /// over the assembled facts and its verdict is the answer.
    pub fn decide(&mut self, req: &GateRequest, policy_data: &Value) -> GateDecision {
        // The policy document, whole or not at all.
        let policy: Policy = match serde_json::from_value(policy_data.clone()) {
            Ok(p) => p,
            Err(e) => {
                return deny(DenyReason::PolicyDataInvalid {
                    detail: e.to_string(),
                })
            }
        };

        // The handle must be one this gate issued, unrevoked.
        let rec = match self.issued.get(&req.handle_id) {
            Some(r) => r,
            None => return deny(DenyReason::UnknownGrant),
        };
        if rec.revoked {
            return deny(DenyReason::GrantRevoked);
        }
        let handle = rec.handle.clone();
        let grant_scope = rec.scope.clone();

        // The chain must verify before any fact from it is used.
        let facts = chain_facts(&req.chain);
        if !facts.verified {
            return deny(DenyReason::ChainInvalid {
                detail: "a link proof does not recompute to its root, or levels do not descend"
                    .to_string(),
            });
        }

        // Seal the presentation. A replay refuses here and carries
        // the original record; a registry failure refuses closed.
        let seal = seal_of(format!("{}|{}", req.handle_id, req.nonce).as_bytes());
        let presentation = match self.registry.present(&seal, req.now_ms) {
            Ok(SealVerdict::First { record }) => record,
            Ok(SealVerdict::Replay { record }) => {
                return deny(DenyReason::ReplayedPresentation { original: record })
            }
            Err(e) => {
                return deny(DenyReason::RegistryFailure {
                    detail: e.to_string(),
                })
            }
        };

        // Count the presentation against the handle's use budget.
        let rec = self
            .issued
            .get_mut(&req.handle_id)
            .expect("issuance record checked above");
        rec.presentations += 1;
        let presentations = rec.presentations;
        if let Some(max) = handle.max_uses {
            if presentations > max as u64 {
                return deny(DenyReason::UseBudgetExhausted {
                    max_uses: max,
                    presentations,
                });
            }
        }

        // Expiry is intrinsic (MSX-081): an expired grant is
        // refused by the gate itself, before the caller's policy
        // is consulted, so no policy document can admit one.
        let expired = req.now_ms < 0
            || (req.now_ms as i128) > (handle.expires_at_unix_ms as i128);
        if expired {
            return deny(DenyReason::GrantExpired {
                expires_at_unix_ms: handle.expires_at_unix_ms,
                now_ms: req.now_ms,
            });
        }

        // Assemble the facts and let the caller's policy decide.
        let mut inputs: Inputs = Inputs::new();
        inputs.insert(
            "identity_subject".to_string(),
            Value::String(
                req.chain
                    .links
                    .last()
                    .map(|l| l.subject.clone())
                    .unwrap_or_default(),
            ),
        );
        inputs.insert("chain_verified".to_string(), Value::Bool(true));
        inputs.insert(
            "human_terminus_present".to_string(),
            Value::Bool(facts.human_terminus_present),
        );
        inputs.insert("grant_expired".to_string(), Value::Bool(expired));
        inputs.insert(
            "grant_presentations".to_string(),
            Value::Number(presentations.into()),
        );
        inputs.insert(
            "scope_requested".to_string(),
            Value::String(req.ask.scope.clone()),
        );
        inputs.insert(
            "layer_requested".to_string(),
            Value::String(req.ask.layer.clone()),
        );
        inputs.insert("op_requested".to_string(), Value::String(req.ask.op.clone()));
        inputs.insert(
            "state_requested".to_string(),
            Value::String(req.ask.state.clone()),
        );
        let as_array = |items: &[String]| {
            Value::Array(items.iter().cloned().map(Value::String).collect())
        };
        inputs.insert("grant_scopes".to_string(), as_array(&grant_scope.scopes));
        inputs.insert("grant_layers".to_string(), as_array(&grant_scope.layers));
        inputs.insert("grant_ops".to_string(), as_array(&grant_scope.ops));
        inputs.insert(
            "grant_max_state".to_string(),
            Value::String(grant_scope.max_state.clone()),
        );
        inputs.insert("now_ms".to_string(), Value::Number(req.now_ms.into()));
        inputs.insert(
            "grant_expires_at_unix_ms".to_string(),
            Value::Number(handle.expires_at_unix_ms.into()),
        );

        match evaluate(&policy, &inputs) {
            Ok(evaluation) => {
                let trace_sha256 = evaluation.trace_sha256.clone();
                match evaluation.verdict {
                    Verdict::Allow => GateDecision::Allow {
                        presentation,
                        trace_sha256,
                        evaluation,
                    },
                    Verdict::Deny => GateDecision::Deny {
                        reason: DenyReason::PolicyDenied {
                            failed_gate: evaluation.failed_gate.clone(),
                        },
                        trace_sha256: Some(trace_sha256),
                        evaluation: Some(evaluation),
                    },
                }
            }
            Err(e) => deny(DenyReason::PolicyEvaluationAborted {
                detail: e.to_string(),
            }),
        }
    }
}
