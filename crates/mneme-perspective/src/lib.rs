//! mneme-perspective — MNEME WO-A02: the projection engine
//! of Amendment 01 §A2, Stage-0 of the amended read path
//! (§A3.2).
//!
//! A read returns a **projection**, never the store. A
//! projection is a value computed from exactly the §A2.1
//! inputs (reader, task, grant scope set, anchors, layers,
//! depth, temporal position, state ceiling) — the set of
//! assertions reachable from the anchors over the selected
//! layers to the stated depth, intersected with the
//! grant's scope set and state ceiling, at the stated
//! temporal position. Nothing else exists for that reader
//! in that task.
//!
//! Composition with WO-M04 (the load-bearing ordering,
//! §A3.2): the projected read intersects the candidate
//! pool with the projection **before** either retrieval
//! arm ranks anything, and every corpus statistic (idf,
//! document frequencies, average length, the trusted-
//! lexical cap) is computed over the projection alone.
//! Filter-then-rank, never rank-then-filter: rank position
//! cannot leak a scoped fact's existence, and no text
//! outside the projection is ever materialized into a
//! result — the only text-bearing outputs of this crate
//! are projection entries, so a future reranker (WO-M07)
//! consuming [`ProjectedHit`]s can never be handed
//! ungranted text.
//!
//! Relevancy closure (§A3.1): hop distance from the
//! anchors over the selected layers bands each entry Hot
//! (≤ hot_hops, full text), Warm (≤ warm_hops, card form;
//! a retrieval hit promotes the full record via
//! [`promote`]), or Cold (beyond the warm band: in the
//! projection manifest, outside the working set —
//! reachable only by a new projection). Bands are caller-
//! supplied knobs carried on the request. Promotion and
//! banding are computed per read; nothing is written to
//! the store to mark temperature.
//!
//! Determinism (§A2.3): the same request over the same
//! store state yields a byte-identical projection
//! manifest; the manifest hash is the projection's
//! content address.
//!
//! Prior art (BUILD-STATE.md discrepancy D4): RFC-
//! LUCIDOTA-CM-001's `ModeProjection` projects *reasoning
//! modes* over a graph snapshot — a different contract
//! from this grant-scoped assertion projection, and it is
//! deliberately not composed. What is reused from CM-001
//! is conceptual, and it is real: the bitemporal
//! distinction (valid time vs recorded time — the
//! projection's `as_of_ms` and valid-window are evaluated
//! over validity intervals, never over arrival order),
//! and the rule that a viewpoint change is a projection
//! over stable ids, never an overwrite (assertion ids are
//! identical in every projection that contains them).

use mneme_index::date::Date;
use mneme_index::{AssertionState, DocMeta, Index};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

// ── request ─────────────────────────────────────────────────────────────────

/// Epistemic-state ceiling (Amendment §A2.1): the most
/// unsettled state the grant admits. `Proven` admits only
/// proven assertions; `Claimed` admits proven + claimed;
/// `Unknown` admits all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateCeiling {
    Proven,
    Claimed,
    Unknown,
}

impl StateCeiling {
    fn unsettledness(self) -> u8 {
        match self {
            StateCeiling::Proven => 0,
            StateCeiling::Claimed => 1,
            StateCeiling::Unknown => 2,
        }
    }
    fn admits(self, state: AssertionState) -> bool {
        let rank = match state {
            AssertionState::Proven => 0,
            AssertionState::Claimed => 1,
            AssertionState::Unknown => 2,
        };
        rank <= self.unsettledness()
    }
    fn as_str(self) -> &'static str {
        match self {
            StateCeiling::Proven => "proven",
            StateCeiling::Claimed => "claimed",
            StateCeiling::Unknown => "unknown",
        }
    }
}

/// The part of CM-001's `PerspectiveCoordinate` that
/// genuinely fits §A2.1: a named domain, the reader's
/// role, and a valid-time window. (CM-001's evidence
/// filter does not fit: the spine's states are the
/// ternary Proven/Claimed/Unknown, carried here by
/// [`StateCeiling`] instead.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewCoordinate {
    pub domain: String,
    pub role: String,
    pub valid_from_ms: Option<i64>,
    pub valid_to_ms: Option<i64>,
}

/// A projection request (Amendment §A2.1). Every field is
/// caller data; this crate ships no policy of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionRequest {
    /// Reader identity (post-gate chain label).
    pub reader: String,
    /// Opaque task descriptor.
    pub task: String,
    /// The evaluated grant's scope set.
    pub scopes: BTreeSet<String>,
    /// Selected layer names, a subset of the grant's
    /// layer set; each must exist in the layer registry
    /// supplied alongside the request.
    pub layers: Vec<String>,
    /// Anchor statement keys the task starts from. An
    /// empty anchor set is the pass-through shape: the
    /// whole granted set, banded Hot.
    pub anchors: Vec<String>,
    /// Maximum hop distance from the anchors (ignored
    /// when the anchor set is empty).
    pub depth: usize,
    /// Temporal position: only assertions whose validity
    /// interval covers this instant are candidates.
    pub as_of_ms: Option<i64>,
    pub state_ceiling: StateCeiling,
    /// Relevancy-closure knobs (§A3.1): Hot ≤ hot_hops,
    /// Warm ≤ warm_hops, Cold beyond.
    pub hot_hops: usize,
    pub warm_hops: usize,
    /// The gate's org-029 trace hash for this read, when
    /// the read came through WO-A01's gate; carried into
    /// the manifest verbatim.
    pub gate_trace_sha256: Option<String>,
    pub coordinate: ViewCoordinate,
}

// ── layers (registry as data, §A2.2) ────────────────────────────────────────

/// An edge generator: which predicate set makes two
/// assertions adjacent under a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerKind {
    /// `supersedes` links (the Temporal seed layer).
    Successor,
    /// Sharing any content token (the Entity seed layer:
    /// co-mention as co-membership's available proxy over
    /// statement-level assertions).
    SharedToken,
    /// Sharing a content token whose document frequency
    /// over the candidate set is at most `max_df` (the
    /// Semantic seed layer).
    SharedSpecificToken,
    /// Sharing one RawRecord: two assertions citing spans
    /// of the same raw record are provenance-adjacent
    /// (the Ownership layer, §A2.2: "from which
    /// RawRecord" — the provenance edge this store
    /// carries; writer identity rides the raw record,
    /// not the assertion).
    SameRawRecord,
    /// Declared cause→effect pairs carried in the
    /// registry entry's `edges` data (the Causal layer,
    /// §A2.2: cause/effect predicates as asserted — the
    /// taxonomy owner asserts them as registry data,
    /// provenance-cited in their own records; the
    /// statement-level store carries no causal predicate
    /// of its own to generate them from).
    CausalEdges,
    /// Declared pairs carried in the registry entry's
    /// `edges` data (the Task layer, §A2.2: the working
    /// layer a task declares — its own predicate subset,
    /// expressed here as the key pairs that subset joins).
    TaskEdges,
}

impl LayerKind {
    fn as_str(self) -> &'static str {
        match self {
            LayerKind::Successor => "successor",
            LayerKind::SharedToken => "shared-token",
            LayerKind::SharedSpecificToken => "shared-specific-token",
            LayerKind::SameRawRecord => "same-raw-record",
            LayerKind::CausalEdges => "causal-edges",
            LayerKind::TaskEdges => "task-edges",
        }
    }
}

/// One registry entry. The registry is data supplied by
/// the caller; the seed registry below is the §A2.2 seed
/// expressed in the generators this adapter implements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerDef {
    pub name: String,
    pub kind: LayerKind,
    /// Document-frequency cap for `SharedSpecificToken`;
    /// ignored by the other kinds.
    pub max_df: Option<usize>,
    /// Declared key-pair edges for `CausalEdges` /
    /// `TaskEdges`; empty (and ignored) for the computed
    /// kinds. Registry data, supplied by the taxonomy
    /// owner / the declaring task — never code constants
    /// beyond the empty seed.
    pub edges: Vec<(String, String)>,
}

/// The seed layer registry (Amendment §A2.2), as data.
/// All six §A2.2 layers register here. Causal and Task
/// register with empty declared-edge sets: their
/// predicate sets are the taxonomy owner's / the task's
/// data, supplied by extending the registry entry —
/// the seed invents no causal claims and no task's
/// subset. Ownership's generator is computed from the
/// store (shared RawRecord provenance). (Pre-MSX-119
/// the seed carried only Semantic / Temporal / Entity;
/// the WO-A02 receipt records that gap.)
pub fn seed_layers() -> Vec<LayerDef> {
    vec![
        LayerDef {
            name: "Semantic".into(),
            kind: LayerKind::SharedSpecificToken,
            max_df: Some(2),
            edges: Vec::new(),
        },
        LayerDef {
            name: "Temporal".into(),
            kind: LayerKind::Successor,
            max_df: None,
            edges: Vec::new(),
        },
        LayerDef {
            name: "Entity".into(),
            kind: LayerKind::SharedToken,
            max_df: None,
            edges: Vec::new(),
        },
        LayerDef {
            name: "Causal".into(),
            kind: LayerKind::CausalEdges,
            max_df: None,
            edges: Vec::new(),
        },
        LayerDef {
            name: "Ownership".into(),
            kind: LayerKind::SameRawRecord,
            max_df: None,
            edges: Vec::new(),
        },
        LayerDef {
            name: "Task".into(),
            kind: LayerKind::TaskEdges,
            max_df: None,
            edges: Vec::new(),
        },
    ]
}

// ── projection ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Hot,
    Warm,
    Cold,
}

impl Band {
    pub fn as_str(self) -> &'static str {
        match self {
            Band::Hot => "hot",
            Band::Warm => "warm",
            Band::Cold => "cold",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedEntry {
    pub key: String,
    pub assertion_id: String,
    pub raw_id: String,
    pub scope: String,
    pub state: AssertionState,
    /// Hop distance from the nearest anchor over the
    /// selected layers (0 for every entry of a
    /// pass-through projection).
    pub hops: usize,
    pub band: Band,
    /// Selected layers through which this entry is
    /// reachable from the anchors, sorted.
    pub layers: Vec<String>,
}

/// The projection manifest (§A2.3): the checkable
/// identity of a projection.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionManifest {
    pub request_hash: String,
    pub assertion_id_list_hash: String,
    pub raw_id_list_hash: String,
    pub counts_by_state: BTreeMap<String, usize>,
    pub counts_by_layer: BTreeMap<String, usize>,
    pub gate_trace_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Projection {
    pub manifest: ProjectionManifest,
    /// sha256 of the canonical manifest — the
    /// projection's content address.
    pub manifest_hash: String,
    /// Entries sorted by assertion id (deterministic).
    pub entries: Vec<ProjectedEntry>,
}

impl Projection {
    /// Keys of the working set: Hot + Warm entries. Cold
    /// entries are in the manifest but outside the
    /// working set (§A3.1).
    pub fn working_keys(&self) -> HashSet<String> {
        self.entries
            .iter()
            .filter(|e| e.band != Band::Cold)
            .map(|e| e.key.clone())
            .collect()
    }
    pub fn entry(&self, key: &str) -> Option<&ProjectedEntry> {
        self.entries.iter().find(|e| e.key == key)
    }
    /// The canonical manifest bytes (§A2.3): the exact
    /// byte string whose sha256 is `manifest_hash`. Two
    /// projections are byte-identical iff these bytes are
    /// equal (and their entries are).
    pub fn manifest_bytes(&self) -> Vec<u8> {
        canonical_manifest(&self.manifest).into_bytes()
    }
}

#[derive(Debug)]
pub enum PerspectiveError {
    /// A selected layer is not in the supplied registry
    /// (fail closed: an unnamed layer contributes no
    /// edges, and silently dropping it would understate
    /// the projection the caller asked for).
    UnknownLayer(String),
}

impl fmt::Display for PerspectiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PerspectiveError::UnknownLayer(n) => write!(f, "unknown layer '{n}'"),
        }
    }
}

impl std::error::Error for PerspectiveError {}

// ── hashing / canonical forms ───────────────────────────────────────────────

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn q(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn opt_ms(v: Option<i64>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "null".into())
}

/// Canonical request string: fixed field order, sorted
/// sets — the input to `request_hash`.
fn canonical_request(req: &ProjectionRequest, selected: &[&LayerDef]) -> String {
    let scopes: Vec<String> = req.scopes.iter().map(|s| q(s)).collect();
    let mut layers: Vec<&LayerDef> = selected.to_vec();
    layers.sort_by(|a, b| a.name.cmp(&b.name));
    let layer_json: Vec<String> = layers
        .iter()
        .map(|l| {
            let mut edges: Vec<&(String, String)> = l.edges.iter().collect();
            edges.sort();
            let edges_json: Vec<String> = edges
                .iter()
                .map(|(a, b)| format!("[{},{}]", q(a), q(b)))
                .collect();
            format!(
                "{{\"name\":{},\"kind\":{},\"max_df\":{},\"edges\":[{}]}}",
                q(&l.name),
                q(l.kind.as_str()),
                l.max_df.map(|n| n.to_string()).unwrap_or_else(|| "null".into()),
                edges_json.join(",")
            )
        })
        .collect();
    let mut anchors: Vec<String> = req.anchors.clone();
    anchors.sort();
    let anchors: Vec<String> = anchors.iter().map(|a| q(a)).collect();
    format!(
        "{{\"reader\":{},\"task\":{},\"scopes\":[{}],\"layers\":[{}],\"anchors\":[{}],\"depth\":{},\"as_of_ms\":{},\"state_ceiling\":{},\"hot_hops\":{},\"warm_hops\":{},\"gate_trace_sha256\":{},\"coordinate\":{{\"domain\":{},\"role\":{},\"valid_from_ms\":{},\"valid_to_ms\":{}}}}}",
        q(&req.reader),
        q(&req.task),
        scopes.join(","),
        layer_json.join(","),
        anchors.join(","),
        req.depth,
        opt_ms(req.as_of_ms),
        q(req.state_ceiling.as_str()),
        req.hot_hops,
        req.warm_hops,
        req.gate_trace_sha256.as_deref().map(q).unwrap_or_else(|| "null".into()),
        q(&req.coordinate.domain),
        q(&req.coordinate.role),
        opt_ms(req.coordinate.valid_from_ms),
        opt_ms(req.coordinate.valid_to_ms),
    )
}

fn canonical_manifest(m: &ProjectionManifest) -> String {
    let states: Vec<String> = m
        .counts_by_state
        .iter()
        .map(|(k, v)| format!("{}:{}", q(k), v))
        .collect();
    let layers: Vec<String> = m
        .counts_by_layer
        .iter()
        .map(|(k, v)| format!("{}:{}", q(k), v))
        .collect();
    format!(
        "{{\"request_hash\":{},\"assertion_id_list_hash\":{},\"raw_id_list_hash\":{},\"counts_by_state\":{{{}}},\"counts_by_layer\":{{{}}},\"gate_trace_sha256\":{}}}",
        q(&m.request_hash),
        q(&m.assertion_id_list_hash),
        q(&m.raw_id_list_hash),
        states.join(","),
        layers.join(","),
        m.gate_trace_sha256.as_deref().map(q).unwrap_or_else(|| "null".into()),
    )
}

// ── edge construction ───────────────────────────────────────────────────────

fn layer_adjacency(
    def: &LayerDef,
    candidates: &[&DocMeta],
    by_key: &HashMap<&str, &DocMeta>,
) -> HashMap<String, BTreeSet<String>> {
    let mut adj: HashMap<String, BTreeSet<String>> = HashMap::new();
    let link = |adj: &mut HashMap<String, BTreeSet<String>>, a: &str, b: &str| {
        if a != b {
            adj.entry(a.to_string()).or_default().insert(b.to_string());
            adj.entry(b.to_string()).or_default().insert(a.to_string());
        }
    };
    match def.kind {
        LayerKind::Successor => {
            for m in candidates {
                if let Some(succ) = &m.successor_key {
                    if by_key.contains_key(succ.as_str()) {
                        link(&mut adj, &m.key, succ);
                    }
                }
            }
        }
        LayerKind::SharedToken | LayerKind::SharedSpecificToken => {
            // token -> candidate keys sharing it
            let mut df: HashMap<&str, usize> = HashMap::new();
            if def.kind == LayerKind::SharedSpecificToken {
                for m in candidates {
                    for t in &m.content_tokens {
                        *df.entry(t.as_str()).or_insert(0) += 1;
                    }
                }
            }
            let mut by_token: HashMap<&str, Vec<&str>> = HashMap::new();
            for m in candidates {
                for t in &m.content_tokens {
                    if def.kind == LayerKind::SharedSpecificToken {
                        let cap = def.max_df.unwrap_or(0);
                        if df.get(t.as_str()).copied().unwrap_or(0) > cap {
                            continue;
                        }
                    }
                    by_token.entry(t.as_str()).or_default().push(m.key.as_str());
                }
            }
            for keys in by_token.values() {
                for i in 0..keys.len() {
                    for j in (i + 1)..keys.len() {
                        link(&mut adj, keys[i], keys[j]);
                    }
                }
            }
        }
        LayerKind::SameRawRecord => {
            // Provenance adjacency: assertions citing the
            // same RawRecord share an ownership edge.
            let mut by_raw: HashMap<&str, Vec<&str>> = HashMap::new();
            for m in candidates {
                by_raw.entry(m.raw_id.as_str()).or_default().push(m.key.as_str());
            }
            for keys in by_raw.values() {
                for i in 0..keys.len() {
                    for j in (i + 1)..keys.len() {
                        link(&mut adj, keys[i], keys[j]);
                    }
                }
            }
        }
        LayerKind::CausalEdges | LayerKind::TaskEdges => {
            // Declared predicate pairs from the registry
            // data; a pair joins only when both endpoints
            // are candidates (the scope intersection has
            // already run — a declared edge buys nothing
            // across it).
            for (a, b) in &def.edges {
                if by_key.contains_key(a.as_str()) && by_key.contains_key(b.as_str()) {
                    link(&mut adj, a, b);
                }
            }
        }
    }
    adj
}

fn bfs(
    starts: &[String],
    adj: &HashMap<String, BTreeSet<String>>,
) -> HashMap<String, usize> {
    let mut dist: HashMap<String, usize> = HashMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    for s in starts {
        if !dist.contains_key(s) {
            dist.insert(s.clone(), 0);
            queue.push_back(s.clone());
        }
    }
    while let Some(cur) = queue.pop_front() {
        let d = dist[&cur];
        if let Some(next) = adj.get(&cur) {
            for n in next {
                if !dist.contains_key(n) {
                    dist.insert(n.clone(), d + 1);
                    queue.push_back(n.clone());
                }
            }
        }
    }
    dist
}

// ── build ───────────────────────────────────────────────────────────────────

/// Build the projection of `req` over the index's current
/// store state. Pure: reads the store, mutates nothing.
pub fn build_projection(
    index: &Index,
    req: &ProjectionRequest,
    registry: &[LayerDef],
) -> Result<Projection, PerspectiveError> {
    // Resolve selected layers against the registry (fail
    // closed on an unnamed layer).
    let mut selected: Vec<&LayerDef> = Vec::new();
    for name in &req.layers {
        match registry.iter().find(|l| &l.name == name) {
            Some(def) => selected.push(def),
            None => return Err(PerspectiveError::UnknownLayer(name.clone())),
        }
    }

    let metas = index.doc_metas();
    let by_key: HashMap<&str, &DocMeta> = metas.iter().map(|m| (m.key.as_str(), m)).collect();
    // Successor validity end (ms) per key.
    let valid_to: HashMap<&str, i64> = metas
        .iter()
        .filter_map(|m| {
            m.successor_key.as_ref().and_then(|sk| {
                by_key.get(sk.as_str()).map(|s| (m.key.as_str(), s.date.to_ms()))
            })
        })
        .collect();

    // Candidate set: scope ∩ state ceiling ∩ temporal
    // position ∩ coordinate valid window. The scope
    // intersection happens BEFORE any hop computation
    // (§A5.5: adjacency buys nothing).
    let candidates: Vec<&DocMeta> = metas
        .iter()
        .filter(|m| req.scopes.contains(&m.scope))
        .filter(|m| req.state_ceiling.admits(m.state))
        .filter(|m| {
            let from = m.date.to_ms();
            let to = valid_to.get(m.key.as_str()).copied();
            if let Some(t) = req.as_of_ms {
                // Validity interval covers t: [from, to).
                if from > t || to.map_or(false, |e| t >= e) {
                    return false;
                }
            }
            if let Some(wf) = req.coordinate.valid_from_ms {
                // Interval overlaps the window's start edge.
                if to.map_or(false, |e| e <= wf) {
                    return false;
                }
            }
            if let Some(wt) = req.coordinate.valid_to_ms {
                if from >= wt {
                    return false;
                }
            }
            true
        })
        .collect();
    let cand_by_key: HashMap<&str, &DocMeta> =
        candidates.iter().map(|m| (m.key.as_str(), *m)).collect();

    // Per-layer adjacency over candidates only, then the
    // combined BFS from the anchors.
    let mut per_layer: Vec<(&LayerDef, HashMap<String, BTreeSet<String>>)> = Vec::new();
    let mut combined: HashMap<String, BTreeSet<String>> = HashMap::new();
    for def in &selected {
        let adj = layer_adjacency(def, &candidates, &cand_by_key);
        for (k, v) in &adj {
            combined.entry(k.clone()).or_default().extend(v.iter().cloned());
        }
        per_layer.push((def, adj));
    }

    let anchored = !req.anchors.is_empty();
    let starts: Vec<String> = if anchored {
        req.anchors
            .iter()
            .filter(|a| cand_by_key.contains_key(a.as_str()))
            .cloned()
            .collect()
    } else {
        candidates.iter().map(|m| m.key.clone()).collect()
    };
    let hops = if anchored {
        bfs(&starts, &combined)
    } else {
        starts.iter().map(|k| (k.clone(), 0usize)).collect()
    };
    let per_layer_hops: Vec<(&str, HashMap<String, usize>)> = if anchored {
        per_layer
            .iter()
            .map(|(def, adj)| (def.name.as_str(), bfs(&starts, adj)))
            .collect()
    } else {
        per_layer
            .iter()
            .map(|(def, _)| {
                (
                    def.name.as_str(),
                    starts.iter().map(|k| (k.clone(), 0usize)).collect(),
                )
            })
            .collect()
    };

    // Entries: reachable within depth, sorted by
    // assertion id (deterministic, §A2.3).
    let mut kept: Vec<&DocMeta> = candidates
        .iter()
        .filter(|m| match hops.get(m.key.as_str()) {
            Some(&h) => !anchored || h <= req.depth,
            None => false,
        })
        .copied()
        .collect();
    kept.sort_by(|a, b| a.assertion_id.cmp(&b.assertion_id));

    let mut entries: Vec<ProjectedEntry> = Vec::new();
    let mut counts_by_state: BTreeMap<String, usize> = BTreeMap::new();
    let mut counts_by_layer: BTreeMap<String, usize> = BTreeMap::new();
    for name in req.layers.iter().collect::<BTreeSet<_>>() {
        counts_by_layer.insert(name.clone(), 0);
    }
    for m in &kept {
        let h = hops[m.key.as_str()];
        let band = if h <= req.hot_hops {
            Band::Hot
        } else if h <= req.warm_hops {
            Band::Warm
        } else {
            Band::Cold
        };
        let mut layers: Vec<String> = Vec::new();
        for (name, lh) in &per_layer_hops {
            if lh.contains_key(m.key.as_str()) {
                layers.push(name.to_string());
                *counts_by_layer.get_mut(*name).expect("layer counted") += 1;
            }
        }
        layers.sort();
        let state_name = match m.state {
            AssertionState::Proven => "proven",
            AssertionState::Claimed => "claimed",
            AssertionState::Unknown => "unknown",
        };
        *counts_by_state.entry(state_name.into()).or_insert(0) += 1;
        entries.push(ProjectedEntry {
            key: m.key.clone(),
            assertion_id: m.assertion_id.clone(),
            raw_id: m.raw_id.clone(),
            scope: m.scope.clone(),
            state: m.state,
            hops: h,
            band,
            layers,
        });
    }

    let assertion_ids: Vec<&str> = entries.iter().map(|e| e.assertion_id.as_str()).collect();
    let raw_ids: Vec<&str> = entries.iter().map(|e| e.raw_id.as_str()).collect();
    let manifest = ProjectionManifest {
        request_hash: sha256_hex(canonical_request(req, &selected).as_bytes()),
        assertion_id_list_hash: sha256_hex(assertion_ids.join("\n").as_bytes()),
        raw_id_list_hash: sha256_hex(raw_ids.join("\n").as_bytes()),
        counts_by_state,
        counts_by_layer,
        gate_trace_sha256: req.gate_trace_sha256.clone(),
    };
    let manifest_hash = sha256_hex(canonical_manifest(&manifest).as_bytes());
    Ok(Projection {
        manifest,
        manifest_hash,
        entries,
    })
}

// ── projected read ──────────────────────────────────────────────────────────

/// The form a hit's payload takes: full text for Hot
/// entries, card form for Warm entries (§A3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Full,
    Card,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedHit {
    pub key: String,
    pub assertion_id: String,
    pub score: f64,
    pub band: Band,
    pub form: Form,
    /// Full text (Hot) or the card (Warm). This is the
    /// only text a downstream consumer — including a
    /// future reranker — can ever be handed by this
    /// crate: text outside the projection does not exist
    /// here.
    pub payload: String,
}

/// Card form: a bounded summary — the first ten words of
/// the statement, marked when truncated. Deterministic.
pub fn card_of(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 10 {
        text.to_string()
    } else {
        format!("{} …", words[..10].join(" "))
    }
}

fn shape_hits(
    index: &Index,
    projection: &Projection,
    hits: Vec<mneme_index::Hit>,
) -> Vec<ProjectedHit> {
    let texts: HashMap<String, String> = index
        .doc_metas()
        .into_iter()
        .map(|m| (m.key, m.text))
        .collect();
    hits.into_iter()
        .filter_map(|h| {
            let entry = projection.entry(&h.key)?;
            let text = texts.get(&h.key)?;
            let (form, payload) = match entry.band {
                Band::Hot => (Form::Full, text.clone()),
                Band::Warm => (Form::Card, card_of(text)),
                // Cold entries are outside the working
                // set; the view never returns them.
                Band::Cold => return None,
            };
            Some(ProjectedHit {
                key: h.key,
                assertion_id: h.assertion_id,
                score: h.score,
                band: entry.band,
                form,
                payload,
            })
        })
        .collect()
}

/// Search inside a projection: candidates are the
/// projection's working set, intersected before fusion
/// (see the crate docs). The projection should be built
/// from the same index state it is searched over.
pub fn search_projected(
    index: &Index,
    projection: &Projection,
    query: &str,
    today: Date,
    limit: usize,
) -> Vec<ProjectedHit> {
    let view = projection.working_keys();
    let hits = index.search_view(query, today, limit, &view);
    shape_hits(index, projection, hits)
}

/// [`search_projected`] with an explicit as-of date.
pub fn search_projected_asof(
    index: &Index,
    projection: &Projection,
    query: &str,
    as_of: Date,
    limit: usize,
) -> Vec<ProjectedHit> {
    let view = projection.working_keys();
    let hits = index.search_asof_view(query, as_of, limit, &view);
    shape_hits(index, projection, hits)
}

/// Promote a projected entry to its full text — the
/// read-time promotion of a Warm hit (§A3.1). Computed
/// from the store at call time; mutates nothing. Cold
/// entries return `None`: they are reachable only by a
/// new projection.
pub fn promote(index: &Index, projection: &Projection, key: &str) -> Option<String> {
    let entry = projection.entry(key)?;
    if entry.band == Band::Cold {
        return None;
    }
    index
        .doc_metas()
        .into_iter()
        .find(|m| m.key == key)
        .map(|m| m.text)
}

// ── reranked projected read (WO-M07) ────────────────────────────────────────

/// The rerank seam's view over a projected hit. This is
/// the type-enforcement the WO-M07 brief requires: the
/// payload a reranker can read through this impl is the
/// payload the projection already shaped (full text for
/// Hot, card form for Warm) — a reranker consuming
/// projected reads can only ever be handed hits that came
/// out of a projection, because `ProjectedHit` is the
/// only text-bearing output this crate produces.
impl mneme_index::rerank::CandidateView for ProjectedHit {
    fn key(&self) -> &str {
        &self.key
    }
    fn text(&self) -> &str {
        &self.payload
    }
    fn fused_score(&self) -> f64 {
        self.score
    }
}

fn rerank_hits(
    hits: Vec<ProjectedHit>,
    query: &str,
    limit: usize,
    reranker: &dyn mneme_index::rerank::Reranker,
) -> Vec<ProjectedHit> {
    if hits.len() <= 1 {
        return hits.into_iter().take(limit).collect();
    }
    let views: Vec<&dyn mneme_index::rerank::CandidateView> =
        hits.iter().map(|h| h as &dyn mneme_index::rerank::CandidateView).collect();
    match mneme_index::rerank::validate_order(&reranker.order(query, &views), hits.len()) {
        // A true permutation: reorder, then cut. Every hit
        // in the output was in the projection's fused list;
        // the stage can promote or demote, never admit.
        Some(order) => order
            .iter()
            .take(limit)
            .map(|&k| hits[k].clone())
            .collect(),
        // A down reranker: the fused order stands.
        None => hits.into_iter().take(limit).collect(),
    }
}

/// [`search_projected`] with the WO-M07 rerank stage:
/// the fused top `top_n` projected hits (a caller knob;
/// the SPEC's band is 20–50) are reordered by `reranker`
/// before the `limit` cut.
pub fn search_projected_reranked(
    index: &Index,
    projection: &Projection,
    query: &str,
    today: Date,
    limit: usize,
    reranker: &dyn mneme_index::rerank::Reranker,
    top_n: usize,
) -> Vec<ProjectedHit> {
    let hits = search_projected(index, projection, query, today, top_n);
    rerank_hits(hits, query, limit, reranker)
}

/// [`search_projected_asof`] with the WO-M07 rerank stage.
pub fn search_projected_asof_reranked(
    index: &Index,
    projection: &Projection,
    query: &str,
    as_of: Date,
    limit: usize,
    reranker: &dyn mneme_index::rerank::Reranker,
    top_n: usize,
) -> Vec<ProjectedHit> {
    let hits = search_projected_asof(index, projection, query, as_of, top_n);
    rerank_hits(hits, query, limit, reranker)
}
