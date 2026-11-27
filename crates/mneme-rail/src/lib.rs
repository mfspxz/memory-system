//! `mneme-rail` — WO-A03, the contract rail interface
//! (Amendment 01 §A1.3 + §A4.2 + §A5.3).
//!
//! Cross-scope access — reading outside a grant's home scope, or
//! moving an assertion's reach across a scope boundary — is the
//! only thing this crate adjudicates. Same-scope requests pass
//! through `mneme-gate` normally and touch no rail machinery.
//!
//! **Local adjudication mode only.** The live contract leg is
//! gated on decisions that are still open (custody, contract
//! fork, token form, stdio transport — §A1.3). Local mode runs
//! the same bounds and the same receipts with no chain: it is a
//! real operating mode, and it cannot do cross-party settlement.
//! The FHE payment leg is an interface with no implementation:
//! calling it returns a typed [`RailError::Unbuilt`], never a
//! local fallback dressed as settlement.
//!
//! Mechanism, per §A1.3: a cross-scope grant handle minted
//! through `mneme-gate` (org-028) is evaluated by the gate
//! (org-029 policy data, caller-supplied) and, when allowed,
//! settled as an exactly-bounded per-call token whose `jti` is
//! the grant handle id (TOKEN-CONTRACT-v1 field shape). Token
//! redemption is sealed by org-034: a single-use token's second
//! presentation is a replay verdict carrying the first
//! redemption's record — double-spend is a replay, not a race.
//!
//! Redemption state is **not** process memory (WO-FIX-4,
//! closing M17 #17): issuance receipts carry the full token
//! and its use bound, redemption receipts carry the token
//! fingerprint, the seal presented, and the presentation
//! instant, and [`Rail::new`] rebuilds the issued-token map
//! and the seal registry by replaying the verified per-scope
//! chains. A restart therefore loses nothing: a spent token
//! is still a replay, an unspent token still redeems, and the
//! rebuilt state is exactly the receipted history — auditable
//! from the chains alone.
//!
//! Every adjudication — allow or deny, issuance, redemption,
//! promotion — appends a `lucidota-receipt/1` envelope to BOTH
//! scopes' receipt chains (the requester's chain and the target
//! scope's chain), the two envelopes sharing one adjudication
//! id. Promotion never launders provenance: a promoted slice
//! names its birth scope and its original provenance verbatim,
//! in the returned value and in both receipts.
//!
//! Later hardening, same doctrine: mutating calls hold a
//! cross-process writer lock and reload from the chains
//! before deciding, so two processes over one store cannot
//! double-spend a single-use token (MSX-110); a
//! `rail_checkpoint` receipt can snapshot the replay state
//! so rebuild applies only what follows it (MSX-108); and
//! token bytes enter through one strict parser,
//! [`parse_token`], whose every refusal is a typed
//! [`RailError::Invalid`] (MSX-109).
//!
//! Time is an input (`now_ms`, `ts` on every call). Bounds are
//! caller data: this crate ships no policy, no scope taxonomy,
//! and no defaults.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use mneme_gate::{
    GateDecision, GateRequest, IdentityChain, MemoryGate, ScopeAsk,
};
use mneme_spine::receipt;
use ref_credential_broker::CredentialBackend;
use ref_replay_registry::{
    seal_of, MemoryStore, Registration, Registry, Retention, Verdict as SealVerdict,
};

// ---------------------------------------------------------------------
// The token (TOKEN-CONTRACT-v1 field shape, §A5.3 input).
// ---------------------------------------------------------------------

/// The exact bounds a token carries. Nothing ambient: scopes,
/// layers, max state and ops are the whole of what redemption
/// may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCaps {
    pub scopes: Vec<String>,
    pub layers: Vec<String>,
    pub max_state: String,
    pub ops: Vec<String>,
}

/// An exactly-bounded per-call token. `jti` is the org-028
/// grant handle id of the adjudicating cross-scope grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RailToken {
    pub v: u32,
    /// The requester: the identity-chain subject the token was
    /// issued to (its home scope travels in the rail's record).
    pub sub: String,
    pub caps: TokenCaps,
    pub iat: i64,
    pub exp: i64,
    pub jti: String,
    pub single_use: bool,
    pub aud: String,
}

impl RailToken {
    fn fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        hex::encode(Sha256::digest(&bytes))
    }
}

/// The TOKEN-CONTRACT-v1 token parser (MSX-109): parse a
/// token from its JSON bytes, strictly. The byte form must
/// be one JSON object carrying exactly the v1 fields
/// (`{v, sub, caps{scopes, layers, max_state, ops}, iat,
/// exp, jti, single_use, aud}`) — unknown fields, missing
/// fields, wrong types, and semantically empty bounds are
/// all refused. Every refusal is a typed
/// [`RailError::Invalid`]; this function never panics on
/// malformed input, however hostile.
pub fn parse_token(bytes: &[u8]) -> Result<RailToken, RailError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| RailError::Invalid(format!("token is not valid JSON: {e}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| RailError::Invalid("token is not a JSON object".to_string()))?;
    const FIELDS: [&str; 8] = ["v", "sub", "caps", "iat", "exp", "jti", "single_use", "aud"];
    for k in obj.keys() {
        if !FIELDS.contains(&k.as_str()) {
            return Err(RailError::Invalid(format!(
                "token carries unknown field {k:?}"
            )));
        }
    }
    if let Some(caps) = obj.get("caps").and_then(|c| c.as_object()) {
        const CAPS_FIELDS: [&str; 4] = ["scopes", "layers", "max_state", "ops"];
        for k in caps.keys() {
            if !CAPS_FIELDS.contains(&k.as_str()) {
                return Err(RailError::Invalid(format!(
                    "token caps carry unknown field {k:?}"
                )));
            }
        }
    }
    let token: RailToken = serde_json::from_value(value)
        .map_err(|e| RailError::Invalid(format!("token does not parse: {e}")))?;
    validate_token(&token)?;
    Ok(token)
}

/// The semantic half of the token contract, shared by
/// [`parse_token`] and the chain-replay rebuild: a parsed
/// token whose bounds are empty, whose version is not v1,
/// or whose TTL is already inverted is not a token this
/// rail issued, and is refused as [`RailError::Invalid`].
fn validate_token(token: &RailToken) -> Result<(), RailError> {
    if token.v != 1 {
        return Err(RailError::Invalid(format!(
            "token version {} is not TOKEN-CONTRACT-v1",
            token.v
        )));
    }
    if token.jti.is_empty() || token.sub.is_empty() || token.aud.is_empty() {
        return Err(RailError::Invalid(
            "token jti, sub and aud must be non-empty".to_string(),
        ));
    }
    if token.exp <= token.iat {
        return Err(RailError::Invalid(format!(
            "token exp {} is not after iat {}",
            token.exp, token.iat
        )));
    }
    if token.caps.scopes.is_empty() || token.caps.layers.is_empty() || token.caps.ops.is_empty() {
        return Err(RailError::Invalid(
            "token caps must bound at least one scope, layer and op".to_string(),
        ));
    }
    if state_rank(&token.caps.max_state).is_none() {
        return Err(RailError::Invalid(format!(
            "token caps max_state {:?} is not a state name",
            token.caps.max_state
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Requests.
// ---------------------------------------------------------------------

/// A request to cross from `home_scope` into `target_scope`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossScopeRequest {
    pub home_scope: String,
    pub target_scope: String,
    /// The cross-scope grant handle, minted through the gate by
    /// the target scope's owner chain (the adjudicating grant).
    pub grant_handle_id: String,
    pub chain: IdentityChain,
    pub layers: Vec<String>,
    pub max_state: String,
    pub op: String,
    pub aud: String,
    pub ttl_ms: i64,
    pub single_use: bool,
    /// Server-side use-count bound for multi-use tokens
    /// (caller data; `None` = bounded by TTL alone).
    pub max_uses: Option<u32>,
    pub nonce: String,
    pub now_ms: i64,
}

/// One redemption attempt against a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedeemAsk {
    pub scope: String,
    pub layer: String,
    pub state: String,
    pub op: String,
    pub aud: String,
    pub nonce: String,
    pub now_ms: i64,
}

/// A slice whose reach is to move. `birth_scope` and
/// `provenance` are the slice's origin, carried verbatim —
/// promotion never rewrites them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SliceRef {
    pub assertion_id: String,
    pub birth_scope: String,
    pub provenance: String,
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub state: String,
    /// The agent/lane that ingested this slice, if any. It can
    /// never adjudicate its own quarantine (§A4.2).
    pub ingested_by: Option<String>,
}

/// The slice after a promotion: same content, same birth
/// scope, same provenance — plus the scope it may now reach
/// and the grant that adjudicated the move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotedSlice {
    pub slice: SliceRef,
    pub reached_scope: String,
    pub adjudicating_grant: String,
    pub adjudication_id: String,
}

// ---------------------------------------------------------------------
// Outcomes and errors.
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Adjudication {
    pub adjudication_id: String,
    pub token: RailToken,
    /// org-029 trace hash from the gate evaluation.
    pub trace_sha256: String,
    /// Seals of the two receipt envelopes (requester scope,
    /// target scope).
    pub home_receipt_seal: String,
    pub target_receipt_seal: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Redemption {
    pub adjudication_id: String,
    pub jti: String,
    pub presentation: Registration,
    pub home_receipt_seal: String,
    pub target_receipt_seal: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RailError {
    /// The FHE / licensed-result leg was called. It is an
    /// interface with no implementation (§A6): this error is
    /// the honest answer, and there is no fallback behind it.
    Unbuilt { leg: String, detail: String },
    /// Malformed input (bad scope name, empty bounds, unknown
    /// state name, a chain that cannot be receipted).
    Invalid(String),
    /// The gate refused the adjudicating grant. The denial was
    /// receipted in both scopes' chains before this returned.
    GateDenied {
        detail: String,
        adjudication_id: String,
        home_receipt_seal: String,
        target_receipt_seal: String,
    },
    /// The token presented was never issued by this rail.
    UnknownToken,
    /// The token's TTL has run out at the stated `now_ms`.
    TokenExpired { exp: i64, now_ms: i64 },
    /// A redemption asked for more than the token's caps:
    /// the named bound is the one violated.
    BoundViolation { bound: String, detail: String },
    /// A single-use token was presented twice. Carries the
    /// first redemption's registration record (org-034).
    Replay { original: Registration },
    /// The token's stated use-count bound is spent.
    UseBudgetExhausted { max_uses: u32, redemptions: u64 },
    /// The ingester of a quarantined slice attempted its own
    /// promotion (§A4.2). Receipted in both scopes.
    SelfPromotionRefused { adjudication_id: String },
    /// A scope receipt chain failed to load, verify, or append.
    Chain(String),
}

impl std::fmt::Display for RailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RailError::Unbuilt { leg, detail } => {
                write!(f, "unbuilt: {leg} leg is not implemented ({detail})")
            }
            RailError::Invalid(m) => write!(f, "invalid: {m}"),
            RailError::GateDenied { detail, .. } => write!(f, "gate denied: {detail}"),
            RailError::UnknownToken => write!(f, "unknown token"),
            RailError::TokenExpired { exp, now_ms } => {
                write!(f, "token expired at {exp}, presented at {now_ms}")
            }
            RailError::BoundViolation { bound, detail } => {
                write!(f, "bound violation ({bound}): {detail}")
            }
            RailError::Replay { .. } => write!(f, "replay: single-use token already redeemed"),
            RailError::UseBudgetExhausted { max_uses, redemptions } => {
                write!(f, "use budget exhausted: {redemptions} redemptions, bound {max_uses}")
            }
            RailError::SelfPromotionRefused { .. } => {
                write!(f, "self-promotion refused: ingester cannot promote its own quarantine")
            }
            RailError::Chain(m) => write!(f, "receipt chain: {m}"),
        }
    }
}

impl std::error::Error for RailError {}

// ---------------------------------------------------------------------
// Per-scope receipt chains. Each scope has one append-only
// chain of lucidota-receipt/1 envelopes under the rail's own
// store dir, verified on open (a broken chain fails closed).
// ---------------------------------------------------------------------

struct ScopeChain {
    path: PathBuf,
    envelopes: Vec<Map<String, Value>>,
}

impl ScopeChain {
    fn open(root: &Path, scope: &str) -> Result<Self, RailError> {
        check_scope_name(scope)?;
        let dir = root.join("scopes").join(scope);
        std::fs::create_dir_all(&dir)
            .map_err(|e| RailError::Chain(format!("create {}: {e}", dir.display())))?;
        let path = dir.join("receipts.jsonl");
        let mut envelopes = Vec::new();
        if path.exists() {
            let f = std::fs::File::open(&path)
                .map_err(|e| RailError::Chain(format!("open {}: {e}", path.display())))?;
            for (i, line) in BufReader::new(f).lines().enumerate() {
                let line = line
                    .map_err(|e| RailError::Chain(format!("read line {}: {e}", i + 1)))?;
                if line.trim().is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(&line)
                    .map_err(|e| RailError::Chain(format!("parse line {}: {e}", i + 1)))?;
                envelopes.push(
                    v.as_object()
                        .cloned()
                        .ok_or_else(|| RailError::Chain(format!("line {} not an object", i + 1)))?,
                );
            }
        }
        Ok(Self { path, envelopes })
    }

    fn verify(&self, key: &[u8]) -> Result<(), RailError> {
        receipt::verify_chain_with(key, &self.envelopes).map_err(RailError::Chain)
    }

    fn append(
        &mut self,
        key: &[u8],
        actor: &str,
        claim_id: &str,
        status: &str,
        payload: Map<String, Value>,
        ts: &str,
    ) -> Result<String, RailError> {
        let prev = self
            .envelopes
            .last()
            .and_then(|e| e.get("seal"))
            .and_then(|v| v.as_str())
            .unwrap_or(receipt::GENESIS)
            .to_string();
        let env = receipt::wrap_with(key, actor, claim_id, status, payload, &prev, ts)
            .map_err(RailError::Chain)?;
        let seal = env
            .get("seal")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| RailError::Chain(format!("serialize: {e}")))?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| RailError::Chain(format!("open {}: {e}", self.path.display())))?;
        writeln!(f, "{line}")
            .map_err(|e| RailError::Chain(format!("append: {e}")))?;
        f.sync_data().map_err(|e| RailError::Chain(format!("sync: {e}")))?;
        self.envelopes.push(env);
        Ok(seal)
    }
}

fn check_scope_name(scope: &str) -> Result<(), RailError> {
    if scope.is_empty()
        || scope.contains('/')
        || scope.contains('\\')
        || scope.contains("..")
        || scope.chars().any(|c| c.is_control())
    {
        return Err(RailError::Invalid(format!(
            "scope name {scope:?} cannot name a chain directory"
        )));
    }
    Ok(())
}

/// Ternary state ordering (org-033 semantics): a request is
/// within a cap when its state ranks no higher than the cap.
fn state_rank(state: &str) -> Option<u8> {
    match state {
        "unknown" => Some(0),
        "claimed" => Some(1),
        "proven" => Some(2),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// The rail.
// ---------------------------------------------------------------------

struct IssuedToken {
    token: RailToken,
    home_scope: String,
    max_uses: Option<u32>,
    redemptions: u64,
}

// ---------------------------------------------------------------------
// Cross-process writer lock (MSX-110). The rail's chains are
// files; two processes over one store must not interleave
// their check-and-append redemption sequences, or a
// single-use token could be spent twice — once per process
// memory. Mutating calls (adjudicate, redeem, promote,
// checkpoint) hold this lock and reload their state from
// the chains before deciding, so the second process to the
// lock sees the first process's committed receipts.
//
// The lock is a create-new file carrying the holder's pid.
// Release renames it aside (this workspace's no-delete
// discipline: nothing is unlinked; released and stale lock
// markers stay on disk as the record that locking happened).
// A lock whose holder pid no longer exists is stale: a
// contender renames it aside and retries — that is also the
// recovery path after a holder is killed mid-call (MSX-112).
// ---------------------------------------------------------------------

struct RailLock {
    path: PathBuf,
    aside: PathBuf,
}

impl RailLock {
    fn acquire(root: &Path) -> Result<RailLock, RailError> {
        let path = root.join(".mneme-rail.lock");
        let me = std::process::id();
        let aside = root.join(format!(".mneme-rail.lock.released-{me}"));
        let deadline = Instant::now() + Duration::from_millis(15_000);
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let _ = writeln!(f, "pid {me}");
                    let _ = f.sync_data();
                    return Ok(RailLock { path, aside });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Stale-holder recovery: a dead pid's lock
                    // is renamed aside, never silently ignored.
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Some(pid) = text
                            .split_whitespace()
                            .nth(1)
                            .and_then(|s| s.parse::<u32>().ok())
                        {
                            if pid != me
                                && !Path::new(&format!("/proc/{pid}")).exists()
                            {
                                let stale = root.join(format!(
                                    ".mneme-rail.lock.stale-{pid}-by-{me}"
                                ));
                                if std::fs::rename(&path, &stale).is_ok() {
                                    continue;
                                }
                            }
                        }
                    }
                    if Instant::now() >= deadline {
                        return Err(RailError::Chain(format!(
                            "rail lock {} held by another live process for over 15s",
                            path.display()
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => {
                    return Err(RailError::Chain(format!(
                        "rail lock {}: {e}",
                        path.display()
                    )))
                }
            }
        }
    }
}

impl Drop for RailLock {
    fn drop(&mut self) {
        // Rename-aside release: the marker stays as evidence.
        let _ = std::fs::rename(&self.path, &self.aside);
    }
}

// ---------------------------------------------------------------------
// Replay state + chain checkpoints (MSX-108). A checkpoint
// is a `rail_checkpoint` receipt appended to every scope
// chain, carrying a snapshot of the replay state (issued
// tokens with their redemption counts, and the seal
// presentations in order) plus, per scope, how many
// envelopes of that chain the snapshot covers. Rebuild
// seeds its state from the best checkpoint and applies
// only the envelopes after each chain's covered prefix —
// rebuild work is O(since-checkpoint) in state application
// instead of O(chain). (Loading and hash-verifying the
// chains themselves remains O(chain): the hash chain is
// the integrity proof and is never skipped.)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CheckpointIssued {
    fingerprint: String,
    token: RailToken,
    home_scope: String,
    max_uses: Option<u32>,
    redemptions: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CheckpointSeal {
    seal: String,
    presentation_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CheckpointSnapshot {
    covered: BTreeMap<String, usize>,
    issued: Vec<CheckpointIssued>,
    seals: Vec<CheckpointSeal>,
}

impl CheckpointSnapshot {
    fn total_covered(&self) -> usize {
        self.covered.values().sum()
    }
    fn from_payload(payload: &Map<String, Value>) -> Option<CheckpointSnapshot> {
        let v = payload.get("checkpoint")?;
        serde_json::from_value(v.clone()).ok()
    }
}

#[derive(Default)]
struct ReplayState {
    issued: HashMap<String, IssuedToken>,
    /// Seal presentations in the order the chains record
    /// them: (seal, presentation_ms), one per receipted
    /// allow-redemption.
    seals: Vec<(String, i64)>,
}

/// Apply one receipt payload to the replay state — the
/// single definition of what an adjudication/redemption
/// envelope means, shared by rebuild, checkpoint seeding,
/// and checkpoint writing. Pre-checkpoint envelopes (which
/// carry neither token nor seal record) are skipped, as
/// they always were.
fn apply_replay_event(
    state: &mut ReplayState,
    payload: &Map<String, Value>,
) -> Result<(), RailError> {
    let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    let decision = payload
        .get("decision")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match (kind, decision) {
        ("rail_adjudication", "allow") => {
            let Some(tok) = payload.get("token") else {
                return Ok(());
            };
            let token: RailToken = serde_json::from_value(tok.clone()).map_err(|e| {
                RailError::Chain(format!("rebuild: receipted token does not parse: {e}"))
            })?;
            validate_token(&token).map_err(|e| {
                RailError::Chain(format!("rebuild: receipted token is invalid: {e}"))
            })?;
            let fingerprint = payload
                .get("token_fingerprint")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| token.fingerprint());
            let home_scope = payload
                .get("home_scope")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let max_uses = payload
                .get("max_uses")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32);
            state.issued.entry(fingerprint).or_insert(IssuedToken {
                token,
                home_scope,
                max_uses,
                redemptions: 0,
            });
        }
        ("rail_redemption", "allow") => {
            let (Some(fingerprint), Some(seal), Some(ms)) = (
                payload.get("token_fingerprint").and_then(|v| v.as_str()),
                payload.get("seal").and_then(|v| v.as_str()),
                payload.get("presentation_ms").and_then(|v| v.as_i64()),
            ) else {
                return Ok(());
            };
            if let Some(rec) = state.issued.get_mut(fingerprint) {
                rec.redemptions += 1;
                state.seals.push((seal.to_string(), ms));
            }
        }
        _ => {}
    }
    Ok(())
}

pub struct Rail<B: CredentialBackend> {
    gate: MemoryGate<B>,
    seals: Registry<MemoryStore>,
    root: PathBuf,
    key: Vec<u8>,
    actor: String,
    retention: Retention,
    chains: HashMap<String, ScopeChain>,
    issued: HashMap<String, IssuedToken>,
}

impl<B: CredentialBackend> Rail<B> {
    /// `root` is the rail's own store dir (inside the memory
    /// system's store). `retention` is caller data, passed to
    /// both the gate and the redemption seal registry.
    pub fn new(
        root: &Path,
        backend: B,
        retention: Retention,
        actor: &str,
        key: &[u8],
    ) -> Result<Self, RailError> {
        std::fs::create_dir_all(root)
            .map_err(|e| RailError::Chain(format!("create {}: {e}", root.display())))?;
        let mut rail = Self {
            gate: MemoryGate::new(backend, retention.clone()),
            seals: Registry::new(MemoryStore::new(), retention.clone()),
            root: root.to_path_buf(),
            key: key.to_vec(),
            actor: actor.to_string(),
            retention,
            chains: HashMap::new(),
            issued: HashMap::new(),
        };
        rail.rebuild_from_chains()?;
        Ok(rail)
    }

    /// Reload all durable state from the chains, discarding
    /// the in-memory projection. Called under the writer
    /// lock at the head of every mutating operation, so a
    /// process never decides from state another process has
    /// already moved past (MSX-110).
    fn reload(&mut self) -> Result<(), RailError> {
        self.chains.clear();
        self.issued.clear();
        self.seals = Registry::new(MemoryStore::new(), self.retention.clone());
        self.rebuild_from_chains()
    }

    /// Rebuild the issued-token map and the seal registry
    /// from the rail's own per-scope receipt chains — the
    /// chains are the durable record; the in-memory maps are
    /// a projection of them (WO-FIX-4). Every scope chain on
    /// disk is loaded and verified first (a broken chain
    /// fails the open, fail-closed, as it does on first use).
    /// Envelopes are then replayed in chain order, each
    /// adjudication applied once (every event is receipted
    /// in two chains; the shared adjudication id dedupes):
    ///
    /// - an allow adjudication carrying its token restores
    ///   the issued record (first issuance wins — a repeated
    ///   issuance of the identical token never resets its
    ///   redemption count);
    /// - an allow redemption restores one count on its
    ///   token and re-presents its seal at the receipted
    ///   instant, reproducing the original registration.
    ///
    /// Envelopes written before WO-FIX-4 carry neither the
    /// token nor the seal record; they are skipped, so a
    /// pre-FIX-4 token stays unknown after a restart —
    /// exactly the pre-fix behavior, no worse and no
    /// invented state.
    fn rebuild_from_chains(&mut self) -> Result<(), RailError> {
        let scopes_dir = self.root.join("scopes");
        let mut names: Vec<String> = Vec::new();
        if scopes_dir.is_dir() {
            let rd = std::fs::read_dir(&scopes_dir).map_err(|e| {
                RailError::Chain(format!("read {}: {e}", scopes_dir.display()))
            })?;
            for entry in rd {
                let entry = entry
                    .map_err(|e| RailError::Chain(format!("read scopes dir: {e}")))?;
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
        }
        names.sort();
        // Per-scope payloads in chain order. Every rail
        // envelope carries an object payload, so payload
        // index == envelope index — the alignment the
        // checkpoint coverage counts rely on.
        let mut per_scope: Vec<(String, Vec<Map<String, Value>>)> = Vec::new();
        for name in &names {
            let chain = ScopeChain::open(&self.root, name)?;
            chain.verify(&self.key)?;
            let payloads: Vec<Map<String, Value>> = chain
                .envelopes
                .iter()
                .map(|env| {
                    env.get("payload")
                        .and_then(|v| v.as_object())
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
            per_scope.push((name.clone(), payloads));
            self.chains.insert(name.clone(), chain);
        }
        // The best checkpoint on record: the snapshot
        // covering the most envelopes (MSX-108). State is
        // seeded from it; only envelopes past each chain's
        // covered prefix are applied on top.
        let mut best: Option<CheckpointSnapshot> = None;
        for (_, payloads) in &per_scope {
            for p in payloads {
                if p.get("kind").and_then(|v| v.as_str()) == Some("rail_checkpoint") {
                    if let Some(snap) = CheckpointSnapshot::from_payload(p) {
                        if snap.total_covered()
                            >= best.as_ref().map(|b| b.total_covered()).unwrap_or(0)
                            && snap.total_covered() > 0
                        {
                            best = Some(snap);
                        }
                    }
                }
            }
        }
        let mut state = ReplayState::default();
        if let Some(snap) = &best {
            for ci in &snap.issued {
                state.issued.insert(
                    ci.fingerprint.clone(),
                    IssuedToken {
                        token: ci.token.clone(),
                        home_scope: ci.home_scope.clone(),
                        max_uses: ci.max_uses,
                        redemptions: ci.redemptions,
                    },
                );
            }
            state.seals = snap
                .seals
                .iter()
                .map(|s| (s.seal.clone(), s.presentation_ms))
                .collect();
        }
        let mut seen: HashSet<String> = HashSet::new();
        for (scope, payloads) in &per_scope {
            let skip = best
                .as_ref()
                .and_then(|b| b.covered.get(scope))
                .copied()
                .unwrap_or(0);
            for payload in payloads.iter().skip(skip) {
                if let Some(id) = payload.get("adjudication_id").and_then(|v| v.as_str()) {
                    if !seen.insert(id.to_string()) {
                        continue;
                    }
                }
                apply_replay_event(&mut state, payload)?;
            }
        }
        // Present the seals in recorded order. A seal that
        // answers Replay here means the chains record it
        // presented twice — an inconsistent history, refused
        // fail-closed exactly as before.
        for (seal, ms) in &state.seals {
            match self.seals.present(seal, *ms) {
                Ok(SealVerdict::First { .. }) => {}
                Ok(SealVerdict::Replay { .. }) => {
                    return Err(RailError::Chain(format!(
                        "rebuild: redemption chain re-presents spent seal {seal}"
                    )));
                }
                Err(e) => {
                    return Err(RailError::Chain(format!(
                        "rebuild: seal registry: {e}"
                    )));
                }
            }
        }
        self.issued = state.issued;
        Ok(())
    }

    /// Append a `rail_checkpoint` receipt to every scope
    /// chain (MSX-108): a snapshot of the full replay state
    /// at this moment, plus per-scope coverage counts.
    /// Later rebuilds seed from the newest such checkpoint
    /// and apply only the envelopes after each chain's
    /// covered prefix. Returns the checkpoint's id.
    /// Checkpoints are receipts like any other: hash-chained
    /// into both scopes' histories, never a side file.
    pub fn write_checkpoint(&mut self, ts: &str) -> Result<String, RailError> {
        let _lock = RailLock::acquire(&self.root)?;
        self.reload()?;
        // Full replay over the loaded chains, in sorted
        // scope order, deduped by adjudication id — the
        // same event stream rebuild consumes.
        let mut names: Vec<String> = self.chains.keys().cloned().collect();
        names.sort();
        let mut state = ReplayState::default();
        let mut seen: HashSet<String> = HashSet::new();
        for name in &names {
            let envelopes = self.chains[name].envelopes.clone();
            for env in &envelopes {
                if let Some(p) = env.get("payload").and_then(|v| v.as_object()) {
                    if let Some(id) = p.get("adjudication_id").and_then(|v| v.as_str()) {
                        if !seen.insert(id.to_string()) {
                            continue;
                        }
                    }
                    apply_replay_event(&mut state, p)?;
                }
            }
        }
        let mut covered = BTreeMap::new();
        for name in &names {
            covered.insert(name.clone(), self.chains[name].envelopes.len());
        }
        let mut issued: Vec<CheckpointIssued> = state
            .issued
            .iter()
            .map(|(fp, rec)| CheckpointIssued {
                fingerprint: fp.clone(),
                token: rec.token.clone(),
                home_scope: rec.home_scope.clone(),
                max_uses: rec.max_uses,
                redemptions: rec.redemptions,
            })
            .collect();
        issued.sort_by(|a, b| a.fingerprint.cmp(&b.fingerprint));
        let snap = CheckpointSnapshot {
            covered,
            issued,
            seals: state
                .seals
                .iter()
                .map(|(seal, ms)| CheckpointSeal {
                    seal: seal.clone(),
                    presentation_ms: *ms,
                })
                .collect(),
        };
        let snap_json = serde_json::to_string(&snap)
            .map_err(|e| RailError::Chain(format!("checkpoint serialize: {e}")))?;
        let checkpoint_id = Self::adjudication_id("checkpoint", &[&snap_json]);
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_checkpoint".into()));
        payload.insert(
            "adjudication_id".into(),
            Value::String(checkpoint_id.clone()),
        );
        payload.insert(
            "checkpoint".into(),
            serde_json::to_value(&snap)
                .map_err(|e| RailError::Chain(format!("checkpoint serialize: {e}")))?,
        );
        let key = self.key.clone();
        let actor = self.actor.clone();
        for name in &names {
            self.chain(name)?.append(
                &key,
                &actor,
                &checkpoint_id,
                "authorized",
                payload.clone(),
                ts,
            )?;
        }
        Ok(checkpoint_id)
    }

    /// Direct access to the composed gate (grant issuance and
    /// revocation stay the gate's operations).
    pub fn gate_mut(&mut self) -> &mut MemoryGate<B> {
        &mut self.gate
    }

    fn chain(&mut self, scope: &str) -> Result<&mut ScopeChain, RailError> {
        if !self.chains.contains_key(scope) {
            let chain = ScopeChain::open(&self.root, scope)?;
            chain.verify(&self.key)?;
            self.chains.insert(scope.to_string(), chain);
        }
        Ok(self.chains.get_mut(scope).expect("inserted above"))
    }

    /// The envelopes on one scope's rail chain, in order.
    pub fn scope_receipts(&mut self, scope: &str) -> Result<Vec<Map<String, Value>>, RailError> {
        Ok(self.chain(scope)?.envelopes.clone())
    }

    /// Append one adjudication envelope to each of the two
    /// scopes' chains; returns (home seal, target seal). When
    /// the two scopes are the same, one envelope is appended
    /// and its seal returned twice.
    fn receipt_both(
        &mut self,
        home_scope: &str,
        target_scope: &str,
        adjudication_id: &str,
        status: &str,
        mut payload: Map<String, Value>,
        ts: &str,
    ) -> Result<(String, String), RailError> {
        payload.insert(
            "adjudication_id".into(),
            Value::String(adjudication_id.to_string()),
        );
        payload.insert(
            "home_scope".into(),
            Value::String(home_scope.to_string()),
        );
        payload.insert(
            "target_scope".into(),
            Value::String(target_scope.to_string()),
        );
        let key = self.key.clone();
        let actor = self.actor.clone();
        let home_seal = self
            .chain(home_scope)?
            .append(&key, &actor, adjudication_id, status, payload.clone(), ts)?;
        if target_scope == home_scope {
            return Ok((home_seal.clone(), home_seal));
        }
        let target_seal = self
            .chain(target_scope)?
            .append(&key, &actor, adjudication_id, status, payload, ts)?;
        Ok((home_seal, target_seal))
    }

    fn adjudication_id(kind: &str, parts: &[&str]) -> String {
        let mut h = Sha256::new();
        h.update(b"mneme-rail/v1|");
        h.update(kind.as_bytes());
        for p in parts {
            h.update(b"|");
            h.update(p.as_bytes());
        }
        hex::encode(h.finalize())
    }

    // ---------------------------------------------------------
    // Same-scope: straight through the gate, no rail machinery.
    // ---------------------------------------------------------

    /// A request inside the requester's home scope: decided by
    /// the gate alone (§A1.3 — home-scope reads touch no
    /// contract). The rail adds no token and no adjudication.
    pub fn decide_same_scope(
        &mut self,
        req: &GateRequest,
        policy_data: &Value,
    ) -> GateDecision {
        self.gate.decide(req, policy_data)
    }

    // ---------------------------------------------------------
    // Cross-scope adjudication + token issuance.
    // ---------------------------------------------------------

    /// Adjudicate a cross-scope request against the target
    /// scope's policy data. The gate evaluates the adjudicating
    /// grant once per requested layer; every layer must allow.
    /// On allow, an exactly-bounded token is minted with
    /// `jti` = the grant handle id. Allow and deny are both
    /// receipted in both scopes' chains.
    pub fn adjudicate(
        &mut self,
        req: &CrossScopeRequest,
        policy_data: &Value,
        ts: &str,
    ) -> Result<Adjudication, RailError> {
        let _lock = RailLock::acquire(&self.root)?;
        self.reload()?;
        self.adjudicate_locked(req, policy_data, ts)
    }

    fn adjudicate_locked(
        &mut self,
        req: &CrossScopeRequest,
        policy_data: &Value,
        ts: &str,
    ) -> Result<Adjudication, RailError> {
        check_scope_name(&req.home_scope)?;
        check_scope_name(&req.target_scope)?;
        if req.home_scope == req.target_scope {
            return Err(RailError::Invalid(
                "same-scope request does not belong on the rail; use the gate".to_string(),
            ));
        }
        if req.layers.is_empty() {
            return Err(RailError::Invalid("a token must bound at least one layer".into()));
        }
        if state_rank(&req.max_state).is_none() {
            return Err(RailError::Invalid(format!(
                "unknown state name {:?}",
                req.max_state
            )));
        }
        let adjudication_id = Self::adjudication_id(
            "issue",
            &[&req.grant_handle_id, &req.nonce, &req.target_scope],
        );
        let sub = req
            .chain
            .links
            .last()
            .map(|l| l.subject.clone())
            .unwrap_or_default();

        let mut trace_sha256 = String::new();
        for layer in &req.layers {
            let gate_req = GateRequest {
                handle_id: req.grant_handle_id.clone(),
                chain: req.chain.clone(),
                ask: ScopeAsk {
                    scope: req.target_scope.clone(),
                    layer: layer.clone(),
                    op: req.op.clone(),
                    state: req.max_state.clone(),
                },
                nonce: format!("{}#{}", req.nonce, layer),
                now_ms: req.now_ms,
            };
            match self.gate.decide(&gate_req, policy_data) {
                GateDecision::Allow { trace_sha256: t, .. } => trace_sha256 = t,
                GateDecision::Deny { reason, trace_sha256: t, .. } => {
                    let detail = serde_json::to_string(&reason).unwrap_or_default();
                    let mut payload = Map::new();
                    payload.insert("kind".into(), Value::String("rail_adjudication".into()));
                    payload.insert("decision".into(), Value::String("deny".into()));
                    payload.insert("reason".into(), Value::String(detail.clone()));
                    payload.insert("op".into(), Value::String(req.op.clone()));
                    payload.insert(
                        "grant_handle".into(),
                        Value::String(req.grant_handle_id.clone()),
                    );
                    if let Some(t) = &t {
                        payload.insert("gate_trace_sha256".into(), Value::String(t.clone()));
                    }
                    let (home_seal, target_seal) = self.receipt_both(
                        &req.home_scope,
                        &req.target_scope,
                        &adjudication_id,
                        "claimed",
                        payload,
                        ts,
                    )?;
                    return Err(RailError::GateDenied {
                        detail,
                        adjudication_id,
                        home_receipt_seal: home_seal,
                        target_receipt_seal: target_seal,
                    });
                }
            }
        }

        let token = RailToken {
            v: 1,
            sub,
            caps: TokenCaps {
                scopes: vec![req.target_scope.clone()],
                layers: req.layers.clone(),
                max_state: req.max_state.clone(),
                ops: vec![req.op.clone()],
            },
            iat: req.now_ms,
            exp: req.now_ms.saturating_add(req.ttl_ms),
            jti: req.grant_handle_id.clone(),
            single_use: req.single_use,
            aud: req.aud.clone(),
        };
        let fingerprint = token.fingerprint();

        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_adjudication".into()));
        payload.insert("decision".into(), Value::String("allow".into()));
        payload.insert("op".into(), Value::String(req.op.clone()));
        payload.insert(
            "grant_handle".into(),
            Value::String(req.grant_handle_id.clone()),
        );
        payload.insert("jti".into(), Value::String(token.jti.clone()));
        payload.insert(
            "gate_trace_sha256".into(),
            Value::String(trace_sha256.clone()),
        );
        payload.insert(
            "token_fingerprint".into(),
            Value::String(fingerprint.clone()),
        );
        // The receipt is the token's durable record: the full
        // token and its server-side use bound ride in the
        // issuance envelope, so a restarted rail rebuilds the
        // issued map from the chains alone (WO-FIX-4).
        payload.insert(
            "token".into(),
            serde_json::to_value(&token)
                .map_err(|e| RailError::Chain(format!("serialize token: {e}")))?,
        );
        payload.insert(
            "max_uses".into(),
            req.max_uses.map(Value::from).unwrap_or(Value::Null),
        );
        let (home_seal, target_seal) = self.receipt_both(
            &req.home_scope,
            &req.target_scope,
            &adjudication_id,
            "authorized",
            payload,
            ts,
        )?;
        // The chains have committed; the in-memory projection
        // follows. First issuance wins: re-adjudicating the
        // identical token never resets its redemption count.
        self.issued.entry(fingerprint).or_insert(IssuedToken {
            token: token.clone(),
            home_scope: req.home_scope.clone(),
            max_uses: req.max_uses,
            redemptions: 0,
        });
        Ok(Adjudication {
            adjudication_id,
            token,
            trace_sha256,
            home_receipt_seal: home_seal,
            target_receipt_seal: target_seal,
        })
    }

    // ---------------------------------------------------------
    // Redemption.
    // ---------------------------------------------------------

    fn bound_fail(
        &mut self,
        home: &str,
        target: &str,
        jti: &str,
        bound: &str,
        detail: &str,
        ts: &str,
    ) -> RailError {
        let adjudication_id = Self::adjudication_id("redeem-deny", &[jti, bound, detail]);
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_redemption".into()));
        payload.insert("decision".into(), Value::String("deny".into()));
        payload.insert("bound".into(), Value::String(bound.to_string()));
        payload.insert("jti".into(), Value::String(jti.to_string()));
        let _ = self.receipt_both(home, target, &adjudication_id, "claimed", payload, ts);
        RailError::BoundViolation {
            bound: bound.to_string(),
            detail: detail.to_string(),
        }
    }

    /// Redeem a token for one bounded act. Every cap is
    /// checked — scope, layer, state ceiling, op, audience,
    /// TTL, use count — and the presentation is sealed
    /// (org-034): a single-use token's second presentation is
    /// refused as a replay carrying the first record.
    pub fn redeem(
        &mut self,
        token: &RailToken,
        ask: &RedeemAsk,
        ts: &str,
    ) -> Result<Redemption, RailError> {
        let _lock = RailLock::acquire(&self.root)?;
        self.reload()?;
        self.redeem_locked(token, ask, ts)
    }

    fn redeem_locked(
        &mut self,
        token: &RailToken,
        ask: &RedeemAsk,
        ts: &str,
    ) -> Result<Redemption, RailError> {
        let fingerprint = token.fingerprint();
        let (home_scope, max_uses, redemptions) = match self.issued.get(&fingerprint) {
            Some(rec) => (rec.home_scope.clone(), rec.max_uses, rec.redemptions),
            None => return Err(RailError::UnknownToken),
        };
        let target_scope = ask.scope.clone();

        if ask.now_ms > token.exp {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "ttl",
                "token expired", ts,
            ));
        }
        if ask.aud != token.aud {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "aud",
                "audience mismatch", ts,
            ));
        }
        if !token.caps.scopes.contains(&ask.scope) {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "scope",
                "scope outside caps", ts,
            ));
        }
        if !token.caps.layers.contains(&ask.layer) {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "layers",
                "layer outside caps", ts,
            ));
        }
        if !token.caps.ops.contains(&ask.op) {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "ops",
                "op outside caps", ts,
            ));
        }
        let ask_rank = state_rank(&ask.state)
            .ok_or_else(|| RailError::Invalid(format!("unknown state name {:?}", ask.state)))?;
        let cap_rank = state_rank(&token.caps.max_state).unwrap_or(0);
        if ask_rank > cap_rank {
            return Err(self.bound_fail(
                &home_scope, &target_scope, &token.jti, "max_state",
                "state above cap", ts,
            ));
        }
        if let Some(max) = max_uses {
            if redemptions >= max as u64 {
                return Err(RailError::UseBudgetExhausted {
                    max_uses: max,
                    redemptions,
                });
            }
        }
        if token.single_use && redemptions >= 1 {
            // The seal below is the authority; this is the
            // fast path to the same verdict.
            let seal = seal_of(token.jti.as_bytes());
            if let Ok(SealVerdict::Replay { record }) = self.seals.present(&seal, ask.now_ms) {
                return Err(RailError::Replay { original: record });
            }
        }

        // Seal the presentation. Single-use tokens seal on the
        // jti alone (any second presentation is the replay);
        // multi-use tokens seal per (jti, nonce).
        let seal_material = if token.single_use {
            token.jti.clone()
        } else {
            format!("{}|{}", token.jti, ask.nonce)
        };
        let seal = seal_of(seal_material.as_bytes());

        // A seal already held is a replay the counter fast
        // path above does not cover (a multi-use token
        // re-presented under the same nonce). Answer with the
        // registry's own verdict, so the carried record is
        // the registry's, presentations counted — exactly as
        // the pre-FIX-4 flow answered it.
        match self.seals.check(&seal) {
            Ok(Some(_)) => {
                return match self.seals.present(&seal, ask.now_ms) {
                    Ok(SealVerdict::Replay { record }) => {
                        Err(RailError::Replay { original: record })
                    }
                    Ok(SealVerdict::First { .. }) => Err(RailError::Chain(
                        "seal registry: held seal answered First".to_string(),
                    )),
                    Err(e) => Err(RailError::Chain(format!("seal registry: {e}"))),
                };
            }
            Ok(None) => {}
            Err(e) => return Err(RailError::Chain(format!("seal registry: {e}"))),
        }

        // Check-and-append, one deterministic operation
        // (WO-FIX-4): the redemption commits to BOTH scopes'
        // receipt chains first — the chains are the durable
        // record a restarted rail rebuilds this exact state
        // from. If the append fails, nothing in memory has
        // moved and the redemption has not happened. The
        // payload carries the rebuild record: which token,
        // which seal, at what instant. The saturation
        // pre-check keeps the append from recording a
        // redemption the seal registry cannot hold.
        if let Some(capacity) = self.seals.retention().capacity {
            match self.seals.stats() {
                Ok(s) if s.count >= capacity => {
                    return Err(RailError::Chain(format!(
                        "seal registry: {}",
                        ref_replay_registry::RegistryError::Saturated {
                            capacity,
                            count: s.count,
                        }
                    )));
                }
                Ok(_) => {}
                Err(e) => return Err(RailError::Chain(format!("seal registry: {e}"))),
            }
        }
        let adjudication_id = Self::adjudication_id(
            "redeem",
            &[&token.jti, &ask.nonce, &ask.scope, &ask.layer],
        );
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_redemption".into()));
        payload.insert("decision".into(), Value::String("allow".into()));
        payload.insert("jti".into(), Value::String(token.jti.clone()));
        payload.insert("scope".into(), Value::String(ask.scope.clone()));
        payload.insert("layer".into(), Value::String(ask.layer.clone()));
        payload.insert("op".into(), Value::String(ask.op.clone()));
        payload.insert(
            "token_fingerprint".into(),
            Value::String(fingerprint.clone()),
        );
        payload.insert("seal".into(), Value::String(seal.clone()));
        payload.insert("presentation_ms".into(), Value::from(ask.now_ms));
        let (home_seal, target_seal) = self.receipt_both(
            &home_scope,
            &target_scope,
            &adjudication_id,
            "authorized",
            payload,
            ts,
        )?;

        // The chains have committed; the in-memory projection
        // follows them. `present` cannot answer Replay here:
        // the seal was checked unheld above and this method
        // holds `&mut self` throughout.
        let presentation = match self.seals.present(&seal, ask.now_ms) {
            Ok(SealVerdict::First { record }) => record,
            Ok(SealVerdict::Replay { record }) => {
                return Err(RailError::Replay { original: record })
            }
            Err(e) => return Err(RailError::Chain(format!("seal registry: {e}"))),
        };
        if let Some(rec) = self.issued.get_mut(&fingerprint) {
            rec.redemptions += 1;
        }
        Ok(Redemption {
            adjudication_id,
            jti: token.jti.clone(),
            presentation,
            home_receipt_seal: home_seal,
            target_receipt_seal: target_seal,
        })
    }

    // ---------------------------------------------------------
    // Promotion (A4.2).
    // ---------------------------------------------------------

    /// Promote a slice's reach into a target scope, under a
    /// token whose caps carry the `promote` op for that scope.
    /// The source scope's receipt names what left and under
    /// whose grant; the target scope's receipt names what
    /// arrived; both name the slice's birth scope and its
    /// provenance, unchanged. The ingester of the slice cannot
    /// promote it.
    pub fn promote(
        &mut self,
        token: &RailToken,
        slice: &SliceRef,
        target_scope: &str,
        requester_subject: &str,
        now_ms: i64,
        ts: &str,
    ) -> Result<PromotedSlice, RailError> {
        let _lock = RailLock::acquire(&self.root)?;
        self.reload()?;
        self.promote_locked(token, slice, target_scope, requester_subject, now_ms, ts)
    }

    fn promote_locked(
        &mut self,
        token: &RailToken,
        slice: &SliceRef,
        target_scope: &str,
        requester_subject: &str,
        now_ms: i64,
        ts: &str,
    ) -> Result<PromotedSlice, RailError> {
        check_scope_name(target_scope)?;
        check_scope_name(&slice.birth_scope)?;
        let adjudication_id = Self::adjudication_id(
            "promote",
            &[&token.jti, &slice.assertion_id, target_scope],
        );
        if let Some(ingester) = &slice.ingested_by {
            if ingester == requester_subject {
                let mut payload = Map::new();
                payload.insert("kind".into(), Value::String("rail_promotion".into()));
                payload.insert("decision".into(), Value::String("deny".into()));
                payload.insert(
                    "reason".into(),
                    Value::String("ingester cannot promote its own quarantine".into()),
                );
                payload.insert(
                    "assertion_id".into(),
                    Value::String(slice.assertion_id.clone()),
                );
                let _ = self.receipt_both(
                    &slice.birth_scope,
                    target_scope,
                    &adjudication_id,
                    "claimed",
                    payload,
                    ts,
                );
                return Err(RailError::SelfPromotionRefused { adjudication_id });
            }
        }
        // The token must be one this rail issued, live, and
        // bounded for exactly this act.
        let ask = RedeemAsk {
            scope: target_scope.to_string(),
            layer: token
                .caps
                .layers
                .first()
                .cloned()
                .unwrap_or_default(),
            state: slice.state.clone(),
            op: "promote".to_string(),
            aud: token.aud.clone(),
            nonce: format!("promote:{}", slice.assertion_id),
            now_ms,
        };
        if ask.layer.is_empty() {
            return Err(RailError::Invalid("token bounds no layer".into()));
        }
        self.redeem_locked(token, &ask, ts)?;

        let promoted = PromotedSlice {
            slice: slice.clone(),
            reached_scope: target_scope.to_string(),
            adjudicating_grant: token.jti.clone(),
            adjudication_id: adjudication_id.clone(),
        };
        // One promotion act, receipts in both scopes: the
        // birth scope's names what left and under whose grant;
        // the target scope's names what arrived. Birth scope
        // and provenance ride verbatim in both.
        let mut payload = Map::new();
        payload.insert("kind".into(), Value::String("rail_promotion".into()));
        payload.insert("decision".into(), Value::String("allow".into()));
        payload.insert(
            "assertion_id".into(),
            Value::String(slice.assertion_id.clone()),
        );
        payload.insert(
            "birth_scope".into(),
            Value::String(slice.birth_scope.clone()),
        );
        payload.insert(
            "provenance".into(),
            Value::String(slice.provenance.clone()),
        );
        payload.insert(
            "adjudicating_grant".into(),
            Value::String(token.jti.clone()),
        );
        self.receipt_both(
            &slice.birth_scope,
            target_scope,
            &adjudication_id,
            "authorized",
            payload,
            ts,
        )?;
        Ok(promoted)
    }

    // ---------------------------------------------------------
    // The FHE leg: interface, no implementation (A6).
    // ---------------------------------------------------------

    /// Licensed-result settlement over FHE: the result would
    /// decrypt only on payment. **Unbuilt.** This call returns
    /// a typed unbuilt error in every mode, including local
    /// adjudication mode — local mode settles adjudication, it
    /// does not simulate FHE settlement.
    pub fn settle_licensed_result(
        &self,
        _jti: &str,
        _payment_proof: &[u8],
    ) -> Result<FheSettlement, RailError> {
        Err(RailError::Unbuilt {
            leg: "fhe_payment".to_string(),
            detail: "FHE-gated decryption is doctrine + interface only; no FHE implementation exists in the estate, and custody + contract fork decisions are still open".to_string(),
        })
    }
}

/// What an FHE settlement would return, if the leg existed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FheSettlement {
    pub jti: String,
    pub decryption_key_share: Vec<u8>,
}
