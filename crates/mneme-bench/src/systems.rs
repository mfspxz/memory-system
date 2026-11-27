//! Systems under test. The harness owns the protocol (bleed-free ingest,
//! query modes); a system owns only its store and its decisions.
//!
//! Two trivial baselines live here as the floor every real unit must beat:
//! `bm25` (lexical, Okapi BM25) and `sim` (dense cosine over deterministic
//! hashed token features — a self-contained stand-in for an embedding model;
//! the estate's real encoder arrives with WO-M04's index, and this baseline
//! exists so the harness's arithmetic is proven before that).
//!
//! Query modes mirror the donor runner:
//! - `question`: the question verbatim, no date handed over. Ranking runs
//!   over everything stated up to the scenario's `today`; no retirement
//!   filtering. This is the floor, and it is what makes stale-first visible.
//! - `oracle`: the question's own `as_of` (or `today`) is handed over.
//!   The pool is statements dated on/before the reference date, minus the
//!   ones THE SYSTEM ITSELF retired with a successor dated on/before it.
//!   Gold labels are never consulted for filtering.

use crate::dataset::Statement;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};

pub fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

pub trait MemorySystem {
    /// Ingest one statement (the runner feeds them strictly one at a time,
    /// in date order). Returns the ids of earlier statements this ingest
    /// retires — the system's own change decisions, scored against gold.
    fn ingest(&mut self, stmt: &Statement) -> Vec<String>;
    /// Ranked statement ids for a query, best first, at most `limit`.
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String>;
}

struct StoredDoc {
    id: String,
    date: String,
    text: String,
    tokens: Vec<String>,
    order: usize,
}

/// Shared store bookkeeping for the baselines: documents plus the system's
/// own retirement map (old id -> (successor id, successor date)).
pub struct Store {
    docs: Vec<StoredDoc>,
    retired_by: BTreeMap<String, (String, String)>,
}

impl Store {
    fn new() -> Self {
        Store { docs: Vec::new(), retired_by: BTreeMap::new() }
    }
    fn push(&mut self, stmt: &Statement) {
        let order = self.docs.len();
        self.docs.push(StoredDoc {
            id: stmt.id.clone(),
            date: stmt.date.clone(),
            text: stmt.text.clone(),
            tokens: tokenize(&stmt.text),
            order,
        });
    }
    fn retire(&mut self, old: &str, new: &Statement) {
        self.retired_by
            .insert(old.to_string(), (new.id.clone(), new.date.clone()));
    }
    /// The candidate pool for a search under the protocol's rules.
    fn pool(&self, reference_date: &str, oracle: bool) -> Vec<&StoredDoc> {
        self.docs
            .iter()
            .filter(|d| d.date.as_str() <= reference_date)
            .filter(|d| {
                if !oracle {
                    return true;
                }
                match self.retired_by.get(&d.id) {
                    Some((_, succ_date)) => succ_date.as_str() > reference_date,
                    None => true,
                }
            })
            .collect()
    }
}

/// Rank docs by a scoring closure; ties break toward the earlier statement
/// (stable, deterministic — required for the partition-S re-run hash).
fn rank(pool: Vec<&StoredDoc>, score: impl Fn(&StoredDoc) -> f64, limit: usize) -> Vec<String> {
    let mut scored: Vec<(f64, usize, &str)> = pool
        .iter()
        .map(|d| (score(d), d.order, d.id.as_str()))
        .filter(|(s, _, _)| *s > 0.0)
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.cmp(&b.1))
    });
    scored.into_iter().take(limit).map(|(_, _, id)| id.to_string()).collect()
}

// ── BM25 baseline ───────────────────────────────────────────────────────────

pub struct Bm25System {
    store: Store,
}

impl Bm25System {
    pub fn new() -> Self {
        Bm25System { store: Store::new() }
    }
    fn idf(&self, term: &str) -> f64 {
        let n = self.store.docs.len() as f64;
        let df = self
            .store
            .docs
            .iter()
            .filter(|d| d.tokens.iter().any(|t| t == term))
            .count() as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }
    fn bm25(&self, query_tokens: &[String], doc: &StoredDoc) -> f64 {
        if self.store.docs.is_empty() {
            return 0.0;
        }
        let (k1, b) = (1.2f64, 0.75f64);
        let avgdl = self.store.docs.iter().map(|d| d.tokens.len() as f64).sum::<f64>()
            / self.store.docs.len() as f64;
        let dl = doc.tokens.len() as f64;
        let mut tf: HashMap<&str, f64> = HashMap::new();
        for t in &doc.tokens {
            *tf.entry(t.as_str()).or_insert(0.0) += 1.0;
        }
        let mut seen: Vec<&str> = Vec::new();
        let mut score = 0.0;
        for qt in query_tokens {
            if seen.contains(&qt.as_str()) {
                continue;
            }
            seen.push(qt.as_str());
            let f = tf.get(qt.as_str()).copied().unwrap_or(0.0);
            if f == 0.0 {
                continue;
            }
            score += self.idf(qt) * (f * (k1 + 1.0)) / (f + k1 * (1.0 - b + b * dl / avgdl));
        }
        score
    }
}

impl MemorySystem for Bm25System {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        // Trivial decider: retire the best-matching earlier statement when
        // its BM25 score under the new statement's text reaches 0.20 of the
        // new statement's self-score. Threshold calibrated on the donor DEV
        // split (update ratios: median 0.14, max 0.29; non-updates p90 0.16)
        // — the originally chosen 0.5 could never fire at all. A floor, not
        // a design: dev shows the two distributions nearly coincide.
        let mut retired = Vec::new();
        if !self.store.docs.is_empty() {
            let q = tokenize(&stmt.text);
            let self_doc = StoredDoc {
                id: stmt.id.clone(),
                date: stmt.date.clone(),
                text: stmt.text.clone(),
                tokens: q.clone(),
                order: usize::MAX,
            };
            let self_score = self.bm25(&q, &self_doc);
            let mut best: Option<(f64, String)> = None;
            for d in &self.store.docs {
                if d.text == stmt.text {
                    continue;
                }
                let s = self.bm25(&q, d);
                if best.as_ref().map_or(true, |(bs, _)| s > *bs) {
                    best = Some((s, d.id.clone()));
                }
            }
            if let (Some((s, id)), true) = (best, self_score > 0.0) {
                if s >= 0.20 * self_score {
                    self.store.retire(&id, stmt);
                    retired.push(id);
                }
            }
        }
        self.store.push(stmt);
        retired
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let q = tokenize(query);
        let pool = self.store.pool(reference_date, oracle);
        rank(pool, |d| self.bm25(&q, d), limit)
    }
}

// ── hashed-vector similarity baseline ───────────────────────────────────────

const DIM: usize = 2048;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn embed(tokens: &[String]) -> Vec<f32> {
    let mut v = vec![0f32; DIM];
    let mut feats: Vec<String> = tokens.to_vec();
    for w in tokens.windows(2) {
        feats.push(format!("{}\u{1}{}", w[0], w[1]));
    }
    for f in &feats {
        let h = fnv1a(f.as_bytes());
        let bucket = (h % DIM as u64) as usize;
        let sign = if (h >> 32) & 1 == 1 { -1.0 } else { 1.0 };
        v[bucket] += sign;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

pub struct SimSystem {
    store: Store,
    vecs: HashMap<String, Vec<f32>>,
}

impl SimSystem {
    pub fn new() -> Self {
        SimSystem { store: Store::new(), vecs: HashMap::new() }
    }
    fn cosine(&self, a: &[f32], b_id: &str) -> f64 {
        match self.vecs.get(b_id) {
            Some(b) => a.iter().zip(b.iter()).map(|(x, y)| (*x * *y) as f64).sum(),
            None => 0.0,
        }
    }
}

impl MemorySystem for SimSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        // Trivial decider: retire the most similar earlier statement at
        // cosine >= 0.25 when the texts differ. Threshold calibrated on the
        // donor DEV split: true updates' max-cosine runs 0.08–0.32 (median
        // 0.19) vs non-updates' median 0.13 — at 0.25 the decider fires on
        // 4/27 dev updates with 2/55 false fires. Weak by construction; it
        // is the floor the real change pipeline must beat, not a design.
        let v = embed(&tokenize(&stmt.text));
        let mut retired = Vec::new();
        let mut best: Option<(f64, String)> = None;
        for d in &self.store.docs {
            if d.text == stmt.text {
                continue;
            }
            let s = self.cosine(&v, &d.id);
            if best.as_ref().map_or(true, |(bs, _)| s > *bs) {
                best = Some((s, d.id.clone()));
            }
        }
        if let Some((s, id)) = best {
            if s >= 0.25 {
                self.store.retire(&id, stmt);
                retired.push(id);
            }
        }
        self.store.push(stmt);
        self.vecs.insert(stmt.id.clone(), v);
        retired
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let q = embed(&tokenize(query));
        let pool = self.store.pool(reference_date, oracle);
        rank(pool, |d| self.cosine(&q, &d.id), limit)
    }
}

// ── WO-M04 hybrid (mneme-index over the spine) ─────────────────────────────
//
// The real unit under test: hybrid retrieval (BM25 + dense →
// trusted-lexical RRF) over mneme-spine, with question modes and
// successor-chain temporal resolution. Each scenario gets a fresh
// spine in a fresh directory. The constants below are the system's
// caller-supplied policy (mneme-index ships none); they are
// calibrated ONLY on the donor dev split, never on a frozen set —
// the same discipline the baselines' thresholds carry.

use mneme_index::{DeciderConfig, Fusion, Index, Pick, RetrievalConfig};
use std::sync::atomic::{AtomicU64, Ordering};

static HYBRID_SEQ: AtomicU64 = AtomicU64::new(0);
const HYBRID_KEY: [u8; 32] = [0x4d; 32];

/// The NIM-encoder variant's config (MSX-150): identical to
/// `hybrid_config()` except the ingest-time decider, which is
/// calibrated for the NIM cosine distribution on the donor dev
/// split only. The frozen hashed-arm decider in `hybrid_config()`
/// is untouched, and no frozen set is ever tuned on.
///
/// Sweep overrides for the calibration run itself are caller
/// knobs: MNEME_NIM_DECIDER_COS / MNEME_NIM_DECIDER_RATIO replace
/// the recorded defaults for a single run (the MSX-150 sweep
/// harness sets them per point; the values chosen are then
/// recorded here and in the MSX-150 report).
fn hybrid_nim_config() -> RetrievalConfig {
    let mut cfg = hybrid_config();
    cfg.decider = DeciderConfig {
        min_cosine: 0.12,
        min_bm25_ratio: 0.15,
        require_trusted: true,
    };
    if let Ok(v) = std::env::var("MNEME_NIM_DECIDER_COS") {
        if let Ok(c) = v.parse::<f64>() {
            cfg.decider.min_cosine = c;
        }
    }
    if let Ok(v) = std::env::var("MNEME_NIM_DECIDER_RATIO") {
        if let Ok(r) = v.parse::<f64>() {
            cfg.decider.min_bm25_ratio = r;
        }
    }
    cfg
}

fn hybrid_config() -> RetrievalConfig {
    RetrievalConfig {
        fusion: Fusion::TrustedLexical,
        rrf_k: 60.0,
        dense_enabled: true,
        lexical_enabled: true,
        pick: Pick::Mid,
        recency_weight: 0.15,
        state_proven: 1.0,
        state_claimed: 1.0,
        state_unknown: 1.0,
        trusted_max_df_frac: 0.34,
        decider: DeciderConfig {
            // Calibrated on the donor DEV split only (question
            // mode, 45 answerable / 27 gold pairs), six-point
            // sweep over (cosine, ratio): (.18,.12) top-1 35.6
            // stale 33.3 wrong 5 · (.12,.08) 40.0 / 16.7 / 15 ·
            // (.12,.15) 42.2 / 20.8 / 4 · (.15,.15) 37.8 /
            // 29.2 / 3 · (.12,.20) 37.8 / 33.3 / 1 · (.12,.12)
            // 40.0 / 20.8 / 10. (.12,.15) is the knee: highest
            // dev top-1, stale below both dev baselines, wrong
            // retirements in single digits. Frozen before the
            // first Blind-Estate v1 run; never tuned on it.
            min_cosine: 0.12,
            min_bm25_ratio: 0.15,
            require_trusted: true,
        },
    }
}

pub struct HybridSystem {
    index: Index,
}

/// One unique scratch-spine directory per system instance
/// (pid + sequence + nanosecond stamp), so no stale dir
/// can ever be reopened. Scratch spines live under the
/// memory system's own tmp area and are LEFT IN PLACE:
/// production code in this workspace carries no delete
/// capability — the workspace guard bans the whole delete
/// class, temp cleanup included.
fn fresh_spine_dir() -> std::path::PathBuf {
    let n = HYBRID_SEQ.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".tmp")
        .join("bench-runs")
        .join(format!("hybrid-{}-{n}-{stamp}", std::process::id()))
}

impl HybridSystem {
    fn with_config(config: RetrievalConfig) -> Self {
        let dir = fresh_spine_dir();
        let index = Index::open(&dir, "mneme-bench-hybrid", &HYBRID_KEY, config)
            .expect("hybrid: open index over fresh spine dir");
        HybridSystem { index }
    }

    fn with_encoder(
        config: RetrievalConfig,
        encoder: std::sync::Arc<dyn mneme_index::encoder::Encoder>,
    ) -> Self {
        let dir = fresh_spine_dir();
        let index = Index::open_with_encoder(&dir, "mneme-bench-hybrid", &HYBRID_KEY, config, encoder)
            .expect("hybrid: open index over fresh spine dir");
        HybridSystem { index }
    }
}

impl MemorySystem for HybridSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(&stmt.date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        self.index.ingest(&stmt.id, date, &stmt.text).unwrap_or_default()
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(reference_date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let hits = if oracle {
            self.index.search_asof(query, date, limit)
        } else {
            self.index.search(query, date, limit)
        };
        hits.into_iter().map(|h| h.key).collect()
    }
}

// ── WO-A02 queen pass-through (hybrid + Stage-0 projection) ────────────────
//
// The same hybrid system read through mneme-perspective
// under an owner pass-through projection: full scope set
// (every statement here files under scope "user"), every
// seed layer, no anchors (the pass-through shape — the
// whole granted set, banded Hot), no state ceiling.
// Amendment §A5.2's queen acceptance: this system's
// Blind-Estate v1 row must be IDENTICAL to `hybrid`'s —
// Stage 0 costs receipts and latency, not accuracy. The
// projection is built once, lazily, at the first search
// (the protocol ingests everything before it asks).

pub struct HybridQueenSystem {
    inner: HybridSystem,
    projection: std::cell::RefCell<Option<mneme_perspective::Projection>>,
}

impl HybridQueenSystem {
    fn queen_request() -> mneme_perspective::ProjectionRequest {
        use mneme_perspective::{StateCeiling, ViewCoordinate};
        mneme_perspective::ProjectionRequest {
            reader: "queen".into(),
            task: "blind-estate-v1".into(),
            scopes: ["user".to_string()].into_iter().collect(),
            layers: mneme_perspective::seed_layers()
                .iter()
                .map(|l| l.name.clone())
                .collect(),
            anchors: Vec::new(),
            depth: 0,
            as_of_ms: None,
            state_ceiling: StateCeiling::Unknown,
            hot_hops: 2,
            warm_hops: 4,
            gate_trace_sha256: None,
            coordinate: ViewCoordinate {
                domain: "memory".into(),
                role: "owner".into(),
                valid_from_ms: None,
                valid_to_ms: None,
            },
        }
    }
}

impl MemorySystem for HybridQueenSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        self.inner.ingest(stmt)
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(reference_date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        if self.projection.borrow().is_none() {
            let proj = mneme_perspective::build_projection(
                &self.inner.index,
                &Self::queen_request(),
                &mneme_perspective::seed_layers(),
            )
            .expect("queen: build pass-through projection");
            *self.projection.borrow_mut() = Some(proj);
        }
        let guard = self.projection.borrow();
        let proj = guard.as_ref().expect("queen: projection built");
        let hits = if oracle {
            mneme_perspective::search_projected_asof(&self.inner.index, proj, query, date, limit)
        } else {
            mneme_perspective::search_projected(&self.inner.index, proj, query, date, limit)
        };
        hits.into_iter().map(|h| h.key).collect()
    }
}

// ── WO-M07 hybrid-rerank (queen projection + rerank stage) ──────────────────
//
// OPT-IN, DEFAULT OFF — the pre-registered gate FAILED
// on Blind-Estate v1 (WO-M07 receipt): top-1 rose
// 61.1 → 64.1 but inside the McNemar CI (p = 0.42),
// top-3 FELL 78.4 → 74.9, and stale-first ROSE
// 6.0 → 14.3 (p = 0.016 — every discordant flip went
// the wrong way). This system is registered so the
// measurement is reproducible and a future real
// cross-encoder can be scored through the same seam;
// it is not the default read path, and `hybrid` /
// `hybrid-queen` remain the pipeline of record.
//
// The WO-M04 hybrid read through the same owner pass-
// through projection as `hybrid-queen`, with the §1.4
// step-6 rerank stage engaged: the fused top 50 projected
// hits are reordered by mneme-index's deterministic
// cross-encoder PROXY (interaction features, offline —
// the bench forbids live model calls; it is a proxy, not
// a cross-encoder model) before the harness's limit cut.
// The reranker consumes ProjectedHits only: there is no
// path by which it could be handed unprojected text.
//
// The proxy weights below are caller policy for the
// bench, calibrated on the donor DEV split only and
// frozen before the first Blind-Estate v1 run — the same
// discipline as hybrid_config()'s decider constants (the
// sweep table is in the WO-M07 receipt).

use mneme_index::rerank::{ProxyConfig, ProxyReranker};

const RERANK_TOP_N: usize = 50;

fn proxy_config() -> ProxyConfig {
    // The proxy as designed (the WO-M07 receipt records
    // the full dev sweep): eight configurations were
    // calibrated on the donor dev split only — feature
    // ablations and fused-prior strengths 0 / 0.5 / 1.5 /
    // 3 / 5. None beat the unreranked hybrid on dev
    // (top-1 42.2 at best = parity; top-3 and stale-first
    // worse at every feature-active setting; parity only
    // in the limit where the fused prior swamps the
    // features entirely). The constants below are the
    // designed balance, frozen before the Blind-Estate v1
    // run so the frozen set measures the design, not a
    // dev-tuned retreat to the fused order. The sweep's
    // env-var seam was removed when the config froze:
    // this function is now the system's only shape.
    ProxyConfig {
        w_phrase: 1.0,
        w_coverage: 1.5,
        w_dice: 0.5,
        w_bigram: 0.75,
        w_temporal: 1.0,
        w_conflict: 1.0,
        w_negation: 0.75,
        w_fused: 0.5,
    }
}

pub struct HybridRerankSystem {
    inner: HybridSystem,
    projection: std::cell::RefCell<Option<mneme_perspective::Projection>>,
    reranker: ProxyReranker,
}

impl MemorySystem for HybridRerankSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        self.inner.ingest(stmt)
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(reference_date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        if self.projection.borrow().is_none() {
            let proj = mneme_perspective::build_projection(
                &self.inner.index,
                &HybridQueenSystem::queen_request(),
                &mneme_perspective::seed_layers(),
            )
            .expect("rerank: build pass-through projection");
            *self.projection.borrow_mut() = Some(proj);
        }
        let guard = self.projection.borrow();
        let proj = guard.as_ref().expect("rerank: projection built");
        let hits = if oracle {
            mneme_perspective::search_projected_asof_reranked(
                &self.inner.index,
                proj,
                query,
                date,
                limit,
                &self.reranker,
                RERANK_TOP_N,
            )
        } else {
            mneme_perspective::search_projected_reranked(
                &self.inner.index,
                proj,
                query,
                date,
                limit,
                &self.reranker,
                RERANK_TOP_N,
            )
        };
        hits.into_iter().map(|h| h.key).collect()
    }
}

// ── WO-M04C hybrid-nim (the estate encoder behind the seam) ────────────────
//
// The WO-M04 hybrid pipeline, byte-for-byte the same
// frozen `hybrid_config()`, with exactly one substitution:
// the dense arm's encoder. Instead of the deterministic
// hashed n-gram embedder (tag `hashed-ngram-v1`), the
// index runs on mneme-index's `NimEncoder` — NVIDIA NIM
// `nvidia/nemotron-3.5-embed-1b` (tag
// `nim-nemotron-3.5-embed-1b-v1`) — behind the same
// `Encoder` seam. Nothing else changes: same fusion, same
// decider constants (calibrated on the donor dev split
// for the hashed arm and deliberately NOT recalibrated
// here — the frozen config is the control), same modes.
//
// The encoder's vectors live in its on-disk cache under
// the memory-system store (`store/embedding-cache/`),
// populated in batches by the `warm_nim_cache` example
// (the bench protocol ingests one statement at a time,
// which would make per-call fetching hundreds of
// single-text requests — worse API citizenship for
// identical vectors). In the default mode the encoder is
// Live (a cache miss fetches, paced); with
// `MNEME_NIM_CACHE_ONLY=1` it is CacheOnly and performs
// zero network I/O — the reproducibility run.
//
// This system is strict where `hybrid` is lenient: an
// ingest error or a recorded query-embed failure aborts
// the run. A measurement that silently scored a
// dense-less run would be worse than no measurement.

pub struct HybridNimSystem {
    inner: HybridSystem,
}

fn nim_encoder() -> std::sync::Arc<mneme_index::encoder::NimEncoder> {
    use mneme_index::encoder::{NimConfig, NimEncoder, NimMode, NIM_ENDPOINT, NIM_MODEL};
    let cache_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("store")
        .join("embedding-cache");
    let mode = if std::env::var_os("MNEME_NIM_CACHE_ONLY").is_some() {
        NimMode::CacheOnly
    } else {
        NimMode::Live
    };
    std::sync::Arc::new(NimEncoder::new(NimConfig {
        endpoint: NIM_ENDPOINT.to_string(),
        model: NIM_MODEL.to_string(),
        cache_dir,
        batch_size: 32,
        // ≤ 8.6 requests/minute: under the caller's
        // ≤10 RPM promise, itself well under the estate's
        // ~36 RPM aggregate cap shared with the drain lane.
        min_request_interval_ms: 7_000,
        mode,
    }))
}

impl MemorySystem for HybridNimSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(&stmt.date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let retired = self
            .inner
            .index
            .ingest(&stmt.id, date, &stmt.text)
            .expect("hybrid-nim: ingest must not fail during a scored run");
        if let Some(e) = self.inner.index.take_embed_error() {
            panic!("hybrid-nim: embed failure during ingest: {e}");
        }
        retired
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        let hits = self.inner.search(query, reference_date, oracle, limit);
        if let Some(e) = self.inner.index.take_embed_error() {
            panic!("hybrid-nim: query embed failure during a scored run: {e}");
        }
        hits
    }
}

// ── WO-M04B hybrid-reopen (persistent index state) ─────────────────────────
//
// The WO-M04 hybrid with exactly one addition: index-state
// persistence across a process boundary. Ingest is the
// plain hybrid ingest. At the FIRST search, the system
// runs the reopen ceremony:
//
//   a. save the index state into the spine dir, recording
//      the doc count and the state file's sha256; drop
//      the in-process index entirely;
//   b. spawn a helper process (this same binary's
//      `reopen-helper` subcommand — a fresh OS process)
//      which opens an index over the same spine, restores
//      the state, and re-saves it; the re-saved file must
//      be byte-identical (same sha256) and the doc count
//      must match — a state file another process cannot
//      read back faithfully is a failed proof, and the
//      bench panics rather than score a degraded run;
//   c. open a fresh Index over the same spine dir in this
//      process, restore the state into it, and answer
//      every search from the restored index.
//
// The scored run therefore measures a restored index,
// never the one that ingested. Scratch dirs are left in
// place, like every bench spine.

pub struct HybridReopenSystem {
    dir: std::path::PathBuf,
    config: RetrievalConfig,
    index: std::cell::RefCell<Option<Index>>,
    reopened: std::cell::Cell<bool>,
}

impl HybridReopenSystem {
    fn new() -> Self {
        let dir = fresh_spine_dir();
        let config = hybrid_config();
        let index = Index::open(&dir, "mneme-bench-hybrid", &HYBRID_KEY, config)
            .expect("hybrid-reopen: open index over fresh spine dir");
        HybridReopenSystem {
            dir,
            config,
            index: std::cell::RefCell::new(Some(index)),
            reopened: std::cell::Cell::new(false),
        }
    }

    /// The reopen ceremony (steps a–c in the section
    /// comment above). Runs exactly once, at the first
    /// search.
    fn reopen(&self) {
        // (a) Save state; record the fingerprint; drop the
        // index that ingested.
        let index = self
            .index
            .borrow_mut()
            .take()
            .expect("hybrid-reopen: index already taken");
        index
            .save_state(&self.dir)
            .expect("hybrid-reopen: save_state failed");
        let docs_before = index.doc_count();
        let state_bytes = std::fs::read(self.dir.join(mneme_index::STATE_FILE))
            .expect("hybrid-reopen: read state file");
        let state_sha256 = {
            let mut hasher = Sha256::new();
            hasher.update(&state_bytes);
            format!("{:x}", hasher.finalize())
        };
        drop(index);

        // (b) A fresh process restores + re-saves; its
        // report must match the fingerprint exactly.
        let dir_str = self
            .dir
            .to_str()
            .expect("hybrid-reopen: spine dir is not valid UTF-8")
            .to_string();
        let output = std::process::Command::new(
            std::env::current_exe().expect("hybrid-reopen: current_exe failed"),
        )
        .args(["reopen-helper", "--spine", &dir_str, "--state", &dir_str])
        .output()
        .expect("hybrid-reopen: spawn reopen-helper");
        assert!(
            output.status.success(),
            "hybrid-reopen: reopen-helper exited {:?}; stderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut helper_docs: Option<usize> = None;
        let mut helper_sha: Option<String> = None;
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("docs=") {
                helper_docs = Some(
                    rest.trim()
                        .parse::<usize>()
                        .expect("hybrid-reopen: malformed docs= line from helper"),
                );
            } else if let Some(rest) = line.strip_prefix("state_sha256=") {
                helper_sha = Some(rest.trim().to_string());
            }
        }
        let helper_docs = helper_docs.expect("hybrid-reopen: helper did not report docs=");
        let helper_sha = helper_sha.expect("hybrid-reopen: helper did not report state_sha256=");
        assert_eq!(
            helper_docs, docs_before,
            "hybrid-reopen: helper doc count mismatch"
        );
        assert_eq!(
            helper_sha, state_sha256,
            "hybrid-reopen: helper re-save is not byte-identical — restore was not faithful"
        );

        // (c) A fresh index in this process restores the
        // state and serves every search from here on.
        let mut fresh = Index::open(&self.dir, "mneme-bench-hybrid", &HYBRID_KEY, self.config)
            .expect("hybrid-reopen: reopen index over the same spine dir");
        match fresh
            .restore_state(&self.dir)
            .expect("hybrid-reopen: restore_state failed")
        {
            mneme_index::RestoreOutcome::Restored { docs } => {
                assert_eq!(docs, docs_before, "hybrid-reopen: restored doc count mismatch");
            }
            mneme_index::RestoreOutcome::NoState => {
                panic!("hybrid-reopen: restore_state returned NoState after save_state");
            }
        }
        *self.index.borrow_mut() = Some(fresh);
        self.reopened.set(true);
    }
}

impl MemorySystem for HybridReopenSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(&stmt.date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let mut guard = self.index.borrow_mut();
        let index = guard.as_mut().expect("hybrid-reopen: index unavailable");
        index.ingest(&stmt.id, date, &stmt.text).unwrap_or_default()
    }

    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        if !self.reopened.get() {
            self.reopen();
        }
        let date = match mneme_index::date::Date::parse(reference_date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let guard = self.index.borrow();
        let index = guard.as_ref().expect("hybrid-reopen: index unavailable");
        let hits = if oracle {
            index.search_asof(query, date, limit)
        } else {
            index.search(query, date, limit)
        };
        hits.into_iter().map(|h| h.key).collect()
    }
}

/// The `reopen-helper` subcommand's work, run in a
/// freshly spawned process: open an index over
/// `spine_dir`, restore the state from `state_dir`,
/// re-save it under `state_dir/resave`, and report the
/// doc count and the re-saved file's sha256. A
/// byte-identical re-save proves the restore was
/// faithful — the restored in-memory state serializes to
/// exactly the bytes the original index wrote.
pub fn reopen_helper(
    spine_dir: &std::path::Path,
    state_dir: &std::path::Path,
) -> Result<String, String> {
    let mut index = Index::open(spine_dir, "mneme-bench-reopen-helper", &HYBRID_KEY, hybrid_config())
        .map_err(|e| format!("reopen-helper: open failed: {e}"))?;
    let docs = match index
        .restore_state(state_dir)
        .map_err(|e| format!("reopen-helper: restore failed: {e}"))?
    {
        mneme_index::RestoreOutcome::Restored { docs } => docs,
        mneme_index::RestoreOutcome::NoState => {
            return Err("reopen-helper: restore returned NoState".to_string());
        }
    };
    let resave_dir = state_dir.join("resave");
    index
        .save_state(&resave_dir)
        .map_err(|e| format!("reopen-helper: re-save failed: {e}"))?;
    let resave_bytes = std::fs::read(resave_dir.join(mneme_index::STATE_FILE))
        .map_err(|e| format!("reopen-helper: read re-saved state: {e}"))?;
    let mut hasher = Sha256::new();
    hasher.update(&resave_bytes);
    let state_sha256 = format!("{:x}", hasher.finalize());
    Ok(format!("docs={docs}\nstate_sha256={state_sha256}"))
}

// ── MSX-115: hybrid + WO-M14 consolidation between ingest and search ──────
//
// The same hybrid system, with one WO-M14 consolidation
// pass run over the scenario's spine after ingest and
// before the first question: save the index state, drop
// the index, open the spine directly, run
// mneme-consolidate's pass (verifier and lessons registry
// absent — their positions simply do not advance; the
// caller knob slot_change_threshold = 2), then reopen the
// index and restore the saved state so every search is
// served by the restored read model over the consolidated
// spine. The pass report is printed to stderr per
// scenario (CONSOL-PASS lines) — the measurement's raw
// evidence of what consolidation actually did.

pub struct HybridConsolSystem {
    dir: std::path::PathBuf,
    config: RetrievalConfig,
    index: std::cell::RefCell<Option<Index>>,
    consolidated: std::cell::Cell<bool>,
}

impl HybridConsolSystem {
    fn new() -> Self {
        let dir = fresh_spine_dir();
        let config = hybrid_config();
        let index = Index::open(&dir, "mneme-bench-hybrid", &HYBRID_KEY, config)
            .expect("hybrid-consol: open index over fresh spine dir");
        HybridConsolSystem {
            dir,
            config,
            index: std::cell::RefCell::new(Some(index)),
            consolidated: std::cell::Cell::new(false),
        }
    }

    /// The consolidation ceremony. Runs exactly once, at
    /// the first search (the protocol ingests everything
    /// before it asks).
    fn consolidate(&self, reference_date: &str) {
        let date = mneme_index::date::Date::parse(reference_date)
            .expect("hybrid-consol: reference date parses");
        let now_ms = date.to_ms();
        // (a) Save state, drop the ingesting index.
        let index = self
            .index
            .borrow_mut()
            .take()
            .expect("hybrid-consol: index already taken");
        index
            .save_state(&self.dir)
            .expect("hybrid-consol: save_state failed");
        let docs_before = index.doc_count();
        drop(index);

        // (b) One consolidation pass over the spine.
        let mut spine = mneme_spine::Spine::open(&self.dir, "mneme-bench-hybrid", &HYBRID_KEY)
            .expect("hybrid-consol: open spine");
        let mut consolidator = mneme_consolidate::Consolidator::open(
            &self.dir.join("consolidator"),
            "mneme-bench-consol",
            &HYBRID_KEY,
            mneme_consolidate::ConsolidateConfig { slot_change_threshold: 2 },
        )
        .expect("hybrid-consol: open consolidator");
        let report = consolidator
            .run_pass(&mut spine, None, None, now_ms, reference_date)
            .expect("hybrid-consol: consolidation pass failed");
        eprintln!(
            "CONSOL-PASS dir={} docs={} contestation_links={} duplicate_links={} lesson_candidates={} recheck_requests={} skipped={}",
            self.dir.display(),
            docs_before,
            report.contestation_links,
            report.duplicate_links,
            report.lesson_candidates,
            report.recheck_requests,
            report.skipped.len()
        );
        drop(consolidator);
        drop(spine);

        // (c) A fresh index restores the saved state over
        // the consolidated spine and serves every search.
        let mut fresh = Index::open(&self.dir, "mneme-bench-hybrid", &HYBRID_KEY, self.config)
            .expect("hybrid-consol: reopen index over the consolidated spine");
        match fresh
            .restore_state(&self.dir)
            .expect("hybrid-consol: restore_state failed")
        {
            mneme_index::RestoreOutcome::Restored { docs } => {
                assert_eq!(docs, docs_before, "hybrid-consol: restored doc count mismatch");
            }
            mneme_index::RestoreOutcome::NoState => {
                panic!("hybrid-consol: restore_state returned NoState after save_state");
            }
        }
        *self.index.borrow_mut() = Some(fresh);
        self.consolidated.set(true);
    }
}

impl MemorySystem for HybridConsolSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        let date = match mneme_index::date::Date::parse(&stmt.date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let mut guard = self.index.borrow_mut();
        let index = guard.as_mut().expect("hybrid-consol: index unavailable");
        index.ingest(&stmt.id, date, &stmt.text).unwrap_or_default()
    }

    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        if !self.consolidated.get() {
            self.consolidate(reference_date);
        }
        let date = match mneme_index::date::Date::parse(reference_date) {
            Some(d) => d,
            None => return Vec::new(),
        };
        let guard = self.index.borrow();
        let index = guard.as_ref().expect("hybrid-consol: index unavailable");
        let hits = if oracle {
            index.search_asof(query, date, limit)
        } else {
            index.search(query, date, limit)
        };
        hits.into_iter().map(|h| h.key).collect()
    }
}

pub fn make_system(name: &str) -> Result<Box<dyn MemorySystem>, String> {
    match name {
        "bm25" => Ok(Box::new(Bm25System::new())),
        "sim" => Ok(Box::new(SimSystem::new())),
        "hybrid" => Ok(Box::new(HybridSystem::with_config(hybrid_config()))),
        "hybrid-reopen" => Ok(Box::new(HybridReopenSystem::new())),
        "hybrid-consol" => Ok(Box::new(HybridConsolSystem::new())),
        "hybrid-nim" => Ok(Box::new(HybridNimSystem {
            inner: HybridSystem::with_encoder(hybrid_nim_config(), nim_encoder()),
        })),
        "hybrid-queen" => Ok(Box::new(HybridQueenSystem {
            inner: HybridSystem::with_config(hybrid_config()),
            projection: std::cell::RefCell::new(None),
        })),
        "hybrid-rerank" => Ok(Box::new(HybridRerankSystem {
            inner: HybridSystem::with_config(hybrid_config()),
            projection: std::cell::RefCell::new(None),
            reranker: ProxyReranker::new(proxy_config()),
        })),
        "hybrid-lex" => Ok(Box::new(HybridSystem::with_config(RetrievalConfig {
            dense_enabled: false,
            ..hybrid_config()
        }))),
        "hybrid-sem" => Ok(Box::new(HybridSystem::with_config(RetrievalConfig {
            lexical_enabled: false,
            ..hybrid_config()
        }))),
        "hybrid-fuseall" => Ok(Box::new(HybridSystem::with_config(RetrievalConfig {
            fusion: Fusion::FuseAll,
            ..hybrid_config()
        }))),
        other => Err(format!(
            "unknown system '{other}' (have: bm25, sim, hybrid, hybrid-reopen, hybrid-consol, hybrid-nim, hybrid-queen, hybrid-rerank, hybrid-lex, hybrid-sem, hybrid-fuseall)"
        )),
    }
}
