//! mneme-index — MNEME WO-M04: hybrid retrieval v1 (C3 +
//! the C11 read pipeline), over the WO-M02 spine.
//!
//! The store of record is [`mneme_spine::Spine`]: every
//! statement this index files is a raw record plus a
//! provenance-carrying assertion there, and every retirement
//! is a spine supersession (interval closed, successor
//! linked, receipt appended). This crate is the index and
//! the read path over that store — BM25 + dense candidate
//! arms, reciprocal-rank fusion, question modes, temporal
//! filtering with successor-chain resolution. It mutates
//! nothing outside the spine it owns, and it never deletes:
//! supersession is the only transition it can make.
//!
//! Read path (SPEC §1.4, this unit's stages):
//! 1. question mode (deterministic): a resolvable time
//!    phrase → `dated`; history markers → `history`;
//!    otherwise `now`.
//! 2. candidate arms: BM25 lexical + dense cosine.
//! 3. fusion: RRF over the dense arm and the lexical arm,
//!    the lexical arm gated to *trusted* hits (a shared
//!    specific token — the measured configuration; fusing
//!    every lexical hit measurably loses, and lives behind
//!    the [`Fusion::FuseAll`] caller knob).
//! 4. temporal filter: `now`/`dated` resolve every hit
//!    through the successor chain to the version standing
//!    at the reference date; `history` admits all versions.
//! 5. recency + provenance weighting, caller-supplied.
//!
//! Configuration is entirely caller data: [`RetrievalConfig`]
//! has no `Default`, and this crate ships no thresholds of
//! its own. (SPEC §1.4 steps 2 and 8 — safety pre-load and
//! prompt-block assembly — are not in this unit: safety
//! labels are WO-M03's output and block assembly is a
//! surface concern. Step 6, the rerank stage, is WO-M07:
//! it lives behind the [`rerank::Reranker`] seam in the
//! `search_*_reranked` methods, over the fused top-N.)

pub mod date;
pub mod embed;
pub mod encoder;
pub mod rerank;
pub mod text;
pub mod when;

use date::Date;
use mneme_raw::NewRawRecord;
use mneme_spine::{AssertionInput, IngestOutcome, Spine, SpineError};
use ref_graph_store::State;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::Write;
use std::path::Path;

pub use mneme_spine::AssertionState;
pub use when::Pick;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fusion {
    /// Only trusted lexical hits are fused with the dense
    /// arm (the SPEC's measured configuration).
    TrustedLexical,
    /// Every lexical hit is fused (the measured-worse
    /// configuration, kept as a caller knob for ablation).
    FuseAll,
}

/// The ingest-time change decider's thresholds. The decider
/// is deliberately small — the real conflict engine is
/// WO-M05 — but it is a hybrid decider, not a single-arm
/// one: a retirement needs dense evidence AND lexical
/// evidence AND (optionally) a trusted shared token.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeciderConfig {
    pub min_cosine: f64,
    pub min_bm25_ratio: f64,
    pub require_trusted: bool,
}

/// All retrieval policy, supplied by the caller. No
/// `Default` impl exists: a caller who has not stated a
/// policy does not get one invented for them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetrievalConfig {
    pub fusion: Fusion,
    pub rrf_k: f64,
    pub dense_enabled: bool,
    /// Arm kill switch for the lexical arm (the dense arm's
    /// is `dense_enabled`). Both off is a caller error the
    /// pipeline answers with empty results, not a panic.
    pub lexical_enabled: bool,
    pub pick: Pick,
    /// Weight of the recency factor in the final score
    /// (0 disables recency entirely).
    pub recency_weight: f64,
    pub state_proven: f64,
    pub state_claimed: f64,
    pub state_unknown: f64,
    /// A token is "specific" (trusted-lexical evidence) when
    /// its document frequency is at most this fraction of
    /// the corpus (and at least one document).
    pub trusted_max_df_frac: f64,
    pub decider: DeciderConfig,
}

impl RetrievalConfig {
    fn state_weight(&self, s: State) -> f64 {
        match s {
            State::Proven => self.state_proven,
            State::Claimed => self.state_claimed,
            State::Unknown => self.state_unknown,
        }
    }
}

/// How a question is being asked (SPEC §1.4 step 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Now,
    History,
    Dated { as_of: Date, span_end: Date },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub key: String,
    pub assertion_id: String,
    pub score: f64,
    pub mode: Mode,
}

#[derive(Debug)]
pub enum IndexError {
    Spine(SpineError),
    Embed(encoder::EmbedError),
    Invalid(String),
    /// The persisted index state was refused because it
    /// failed an integrity check (format mismatch, hash
    /// mismatch, encoder tag mismatch, dangling spine
    /// reference, or malformed payload). The index is left
    /// untouched; a refused state is never silently
    /// rebuilt or partially applied (WO-M04B).
    StateRefused(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IndexError::Spine(e) => write!(f, "spine: {e}"),
            IndexError::Embed(e) => write!(f, "embed: {e}"),
            IndexError::Invalid(m) => write!(f, "invalid: {m}"),
            IndexError::StateRefused(m) => write!(f, "state refused: {m}"),
        }
    }
}

impl std::error::Error for IndexError {}

impl From<SpineError> for IndexError {
    fn from(e: SpineError) -> Self {
        IndexError::Spine(e)
    }
}

impl From<encoder::EmbedError> for IndexError {
    fn from(e: encoder::EmbedError) -> Self {
        IndexError::Embed(e)
    }
}

struct Doc {
    key: String,
    assertion_id: String,
    raw_id: String,
    scope: String,
    date: Date,
    text: String,
    tokens: Vec<String>,
    content: Vec<String>,
    vector: Vec<f32>,
    state: State,
}

/// On-disk format identifier for the persisted index
/// state envelope (WO-M04B).
pub const STATE_FORMAT: &str = "mneme-index-state/1";

/// File name of the persisted index state within a state
/// directory (WO-M04B).
pub const STATE_FILE: &str = "index-state.json";

/// Result of a call to [`Index::restore_state`].
#[derive(Debug, Clone, PartialEq)]
pub enum RestoreOutcome {
    /// State was successfully restored from disk.
    Restored {
        /// Number of documents restored into the index.
        docs: usize,
    },
    /// No state file was present in the given directory;
    /// nothing was changed.
    NoState,
}

/// Derive the deduplicated content-token list for a
/// document from its full token stream.
///
/// Keeps only tokens for which [`text::is_content`]
/// returns `true`, preserving first-occurrence order and
/// removing duplicates. This is the single source of
/// truth for content derivation, shared by ingest and
/// state restore, so a restored index carries exactly
/// the content tokens the ingest path would have built.
fn derive_content(tokens: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    tokens
        .iter()
        .filter(|t| text::is_content(t))
        .filter(|t| seen.insert((*t).clone()))
        .cloned()
        .collect()
}

/// A read-only snapshot of one indexed statement, for the
/// perspective layer (WO-A02). The projection engine is the
/// only production consumer: surfaces never enumerate the
/// store through this — they receive projections.
#[derive(Debug, Clone, PartialEq)]
pub struct DocMeta {
    pub key: String,
    pub assertion_id: String,
    pub raw_id: String,
    pub scope: String,
    pub state: State,
    pub date: Date,
    pub text: String,
    pub content_tokens: Vec<String>,
    pub successor_key: Option<String>,
}

/// Corpus statistics for one read. In the unprojected path
/// these are the index's own counters; in a projected read
/// (WO-A02) they are recomputed over the projected subset
/// only, so an out-of-projection document cannot perturb
/// idf, document frequencies, or average length — the
/// statistics are part of the fingerprint the negative
/// test forbids.
struct Stats {
    n: usize,
    df: HashMap<String, usize>,
    df_all: HashMap<String, usize>,
    total_tokens: usize,
}

pub struct Index {
    spine: Spine,
    config: RetrievalConfig,
    /// The dense arm's encoder (the [`encoder::Encoder`]
    /// seam). Every vector this index holds was produced
    /// by this encoder under its tag; an index is built
    /// over exactly one encoder.
    encoder: std::sync::Arc<dyn encoder::Encoder>,
    /// The most recent query-embed failure on the read
    /// path (which returns hits, not a Result): the dense
    /// arm degrades to empty for that search and the error
    /// is recorded here for the caller to surface — a
    /// measurement harness must fail loudly, not score a
    /// silently dense-less run.
    embed_error: std::sync::Mutex<Option<String>>,
    docs: Vec<Doc>,
    by_key: HashMap<String, usize>,
    /// Retired doc index → successor doc index.
    succ: HashMap<usize, usize>,
    /// Document frequency over content tokens (specificity).
    df: HashMap<String, usize>,
    /// Document frequency over all tokens (BM25 idf).
    df_all: HashMap<String, usize>,
    total_tokens: usize,
}

const K1: f64 = 1.2;
const B: f64 = 0.75;

impl Index {
    /// Open an index over a spine rooted at `dir` (created
    /// if needed). The index's document state starts
    /// empty: it is built by [`Index::ingest`] calls, or
    /// restored from a [`Index::save_state`] snapshot via
    /// [`Index::restore_state`] (WO-M04B — before that, a
    /// reopened index stayed empty even over a full
    /// spine; census D3). The spine underneath is the
    /// durable store of record.
    pub fn open(dir: &Path, actor: &str, key: &[u8], config: RetrievalConfig) -> Result<Self, IndexError> {
        Self::open_with_encoder(
            dir,
            actor,
            key,
            config,
            std::sync::Arc::new(encoder::HashedNgramEncoder),
        )
    }

    /// Open an index whose dense arm runs on `encoder`
    /// (the seam of SPEC §1.4 step 3b). The encoder's tag
    /// is the index's dense identity: vectors are only
    /// ever produced and compared within it.
    pub fn open_with_encoder(
        dir: &Path,
        actor: &str,
        key: &[u8],
        config: RetrievalConfig,
        encoder: std::sync::Arc<dyn encoder::Encoder>,
    ) -> Result<Self, IndexError> {
        Ok(Index {
            spine: Spine::open(dir, actor, key)?,
            config,
            encoder,
            embed_error: std::sync::Mutex::new(None),
            docs: Vec::new(),
            by_key: HashMap::new(),
            succ: HashMap::new(),
            df: HashMap::new(),
            df_all: HashMap::new(),
            total_tokens: 0,
        })
    }

    pub fn doc_count(&self) -> usize {
        self.docs.len()
    }

    /// The tag of the encoder this index's dense arm runs on.
    pub fn encoder_tag(&self) -> &str {
        self.encoder.tag()
    }

    /// Take the read path's recorded query-embed failure,
    /// if one occurred since the last take. Measurement
    /// callers check this after every search and treat a
    /// recorded failure as a failed run.
    pub fn take_embed_error(&self) -> Option<String> {
        self.embed_error.lock().unwrap().take()
    }

    /// Read-only snapshots of every indexed statement, in
    /// ingest order (WO-A02 projection input).
    pub fn doc_metas(&self) -> Vec<DocMeta> {
        self.docs
            .iter()
            .enumerate()
            .map(|(i, d)| DocMeta {
                key: d.key.clone(),
                assertion_id: d.assertion_id.clone(),
                raw_id: d.raw_id.clone(),
                scope: d.scope.clone(),
                state: d.state,
                date: d.date,
                text: d.text.clone(),
                content_tokens: d.content.clone(),
                successor_key: self.succ.get(&i).map(|&s| self.docs[s].key.clone()),
            })
            .collect()
    }

    /// The index's own corpus statistics (the unprojected
    /// read's statistics).
    fn own_stats(&self) -> Stats {
        Stats {
            n: self.docs.len(),
            df: self.df.clone(),
            df_all: self.df_all.clone(),
            total_tokens: self.total_tokens,
        }
    }

    /// Corpus statistics recomputed over a subset of docs
    /// (a projection): exactly the statistics a store
    /// containing only those docs would carry.
    fn view_stats(&self, view: &HashSet<usize>) -> Stats {
        let mut stats = Stats {
            n: view.len(),
            df: HashMap::new(),
            df_all: HashMap::new(),
            total_tokens: 0,
        };
        for &i in view {
            let doc = &self.docs[i];
            for t in &doc.content {
                *stats.df.entry(t.clone()).or_insert(0) += 1;
            }
            let mut seen = HashSet::new();
            for t in &doc.tokens {
                if seen.insert(t.clone()) {
                    *stats.df_all.entry(t.clone()).or_insert(0) += 1;
                }
            }
            stats.total_tokens += doc.tokens.len();
        }
        stats
    }

    /// The successor key a key was retired into, if any.
    pub fn successor_of(&self, key: &str) -> Option<String> {
        let idx = *self.by_key.get(key)?;
        self.succ.get(&idx).map(|&s| self.docs[s].key.clone())
    }

    /// Record a supersession the store of record has
    /// already executed: the doc under `old_key` is
    /// retired into the doc under `new_key`, whether or
    /// not this index's ingest-time decider derived the
    /// same retirement (WO-FIX-6, demo §13 defect 3.2 —
    /// the decider re-derives near-verbatim pairs from
    /// lexical similarity but misses low-overlap ones, and
    /// before this seam no channel carried a spine-executed
    /// supersession into the read model, so recall kept
    /// serving the retired fact). The spine stays the
    /// store of record; this aligns the resolution map —
    /// the structure recall actually resolves through —
    /// with it. Recording is idempotent, and the link is
    /// part of the persisted state (WO-M04B), so it
    /// survives save/restore exactly like a decider-derived
    /// link.
    ///
    /// Returns `false`, changing nothing, when either key
    /// is unknown, when the keys are the same doc, or when
    /// the link would close a cycle in the successor map.
    pub fn record_supersession(&mut self, old_key: &str, new_key: &str) -> bool {
        let (Some(&old_idx), Some(&new_idx)) =
            (self.by_key.get(old_key), self.by_key.get(new_key))
        else {
            return false;
        };
        if old_idx == new_idx {
            return false;
        }
        // Refuse to close a cycle: if the chain starting at
        // the successor already reaches the predecessor,
        // linking predecessor -> successor would loop the
        // resolution walk. (Decider-derived links cannot
        // cycle — they always point into a just-ingested
        // doc with no outgoing link — so the map is acyclic
        // as long as recorded links keep it so.)
        let mut cur = new_idx;
        while let Some(&next) = self.succ.get(&cur) {
            if next == old_idx {
                return false;
            }
            cur = next;
        }
        self.succ.insert(old_idx, new_idx);
        true
    }

    // ── persistent state (WO-M04B) ──────────────────────────────────────────
    //
    // The index's document state used to be session state
    // only: a reopened index started empty even though the
    // spine underneath is durable (census D3). It now
    // persists to a caller-supplied directory as a
    // hash-sealed envelope and restores fail-closed: a
    // tampered, foreign, or encoder-mismatched state file
    // is refused with a typed error, never silently
    // rebuilt. The spine remains the store of record —
    // restore cross-checks every document against it.

    /// Persist the current index state to `dir` as a
    /// hash-sealed JSON envelope ([`STATE_FILE`]).
    ///
    /// The payload captures every document (in doc order)
    /// plus the retired-doc successor map, keyed by
    /// document key. The envelope records the format
    /// identifier, the encoder tag, and a SHA-256 digest
    /// of the serialized payload so that
    /// [`Index::restore_state`] can fail closed on
    /// tampering or corruption.
    pub fn save_state(&self, dir: &Path) -> Result<(), IndexError> {
        let mut docs_json: Vec<serde_json::Value> = Vec::with_capacity(self.docs.len());
        for doc in &self.docs {
            let state_str = match doc.state {
                State::Proven => "proven",
                State::Claimed => "claimed",
                State::Unknown => "unknown",
            };
            let vector_json: Vec<serde_json::Value> = doc
                .vector
                .iter()
                .map(|v| serde_json::Value::from(*v))
                .collect();
            docs_json.push(serde_json::json!({
                "key": doc.key,
                "assertion_id": doc.assertion_id,
                "raw_id": doc.raw_id,
                "scope": doc.scope,
                "date": doc.date.to_string(),
                "text": doc.text,
                "state": state_str,
                "vector": vector_json,
            }));
        }

        let mut succ_pairs: Vec<(String, String)> = Vec::with_capacity(self.succ.len());
        for (from_idx, to_idx) in &self.succ {
            let from_key = self
                .docs
                .get(*from_idx)
                .map(|d| d.key.clone())
                .ok_or_else(|| {
                    IndexError::Invalid(format!(
                        "succ source index {from_idx} out of range while saving state"
                    ))
                })?;
            let to_key = self
                .docs
                .get(*to_idx)
                .map(|d| d.key.clone())
                .ok_or_else(|| {
                    IndexError::Invalid(format!(
                        "succ target index {to_idx} out of range while saving state"
                    ))
                })?;
            succ_pairs.push((from_key, to_key));
        }
        succ_pairs.sort_by(|a, b| a.0.cmp(&b.0));
        let succ_json: Vec<serde_json::Value> = succ_pairs
            .into_iter()
            .map(|(from_key, to_key)| serde_json::json!([from_key, to_key]))
            .collect();

        let payload = serde_json::json!({
            "docs": docs_json,
            "succ": succ_json,
        });

        let payload_str = serde_json::to_string(&payload)
            .map_err(|e| IndexError::Invalid(format!("failed to serialize state payload: {e}")))?;

        let mut hasher = Sha256::new();
        hasher.update(payload_str.as_bytes());
        let sha = format!("{:x}", hasher.finalize());

        // The payload travels as a STRING, not a nested
        // object: the seal covers the exact payload bytes,
        // and float text does not survive a parse +
        // re-serialize cycle byte-identically (serde_json's
        // default float parser can land one ulp off on
        // 17-digit decimals, changing the shortest form).
        // Embedding the string makes verification a pure
        // byte comparison — no float is ever re-serialized
        // on the verify path.
        let envelope = serde_json::json!({
            "format": STATE_FORMAT,
            "encoder_tag": self.encoder.tag(),
            "sha256": sha,
            "payload": payload_str,
        });

        std::fs::create_dir_all(dir).map_err(|e| {
            IndexError::Invalid(format!(
                "failed to create state directory {}: {e}",
                dir.display()
            ))
        })?;

        let path = dir.join(STATE_FILE);
        let envelope_str = serde_json::to_string(&envelope).map_err(|e| {
            IndexError::Invalid(format!("failed to serialize state envelope: {e}"))
        })?;

        let mut file = std::fs::File::create(&path).map_err(|e| {
            IndexError::Invalid(format!("failed to create state file {}: {e}", path.display()))
        })?;
        file.write_all(envelope_str.as_bytes()).map_err(|e| {
            IndexError::Invalid(format!("failed to write state file {}: {e}", path.display()))
        })?;
        file.sync_data().map_err(|e| {
            IndexError::Invalid(format!("failed to sync state file {}: {e}", path.display()))
        })?;

        Ok(())
    }

    /// Restore index state previously written by
    /// [`Index::save_state`] from `dir`.
    ///
    /// Fails closed: any integrity problem (format
    /// mismatch, hash mismatch, encoder tag mismatch,
    /// malformed payload, or a reference to an assertion
    /// or raw record the spine does not hold) yields
    /// [`IndexError::StateRefused`] and leaves the index
    /// untouched. All validation and reconstruction
    /// happens in locals; `self` is mutated only after
    /// every check has passed. Restoring into a non-empty
    /// index is a caller error ([`IndexError::Invalid`]);
    /// a directory with no state file yields
    /// [`RestoreOutcome::NoState`].
    pub fn restore_state(&mut self, dir: &Path) -> Result<RestoreOutcome, IndexError> {
        if !self.docs.is_empty() {
            return Err(IndexError::Invalid(
                "restore_state on a non-empty index is not allowed".to_string(),
            ));
        }

        let path = dir.join(STATE_FILE);
        if !path.exists() {
            return Ok(RestoreOutcome::NoState);
        }

        let contents = std::fs::read_to_string(&path).map_err(|e| {
            IndexError::Invalid(format!("failed to read state file {}: {e}", path.display()))
        })?;

        let envelope: serde_json::Value = serde_json::from_str(&contents)
            .map_err(|e| IndexError::StateRefused(format!("state envelope is not valid JSON: {e}")))?;

        let format = envelope
            .get("format")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                IndexError::StateRefused("state envelope missing format field".to_string())
            })?;
        if format != STATE_FORMAT {
            return Err(IndexError::StateRefused(format!(
                "unexpected state format {format:?}, expected {STATE_FORMAT:?}"
            )));
        }

        // The payload is a string in the envelope (see
        // save_state): the seal is verified over its exact
        // bytes before any parsing, so float text is never
        // re-serialized on the verify path.
        let payload_str = envelope
            .get("payload")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                IndexError::StateRefused("state envelope payload is not a string".to_string())
            })?;

        let recorded_sha = envelope
            .get("sha256")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                IndexError::StateRefused("state envelope missing sha256 field".to_string())
            })?;

        let mut hasher = Sha256::new();
        hasher.update(payload_str.as_bytes());
        let computed_sha = format!("{:x}", hasher.finalize());
        if computed_sha != recorded_sha {
            return Err(IndexError::StateRefused(format!(
                "index state hash mismatch: recorded {recorded_sha}, computed {computed_sha}"
            )));
        }

        let payload: serde_json::Value = serde_json::from_str(payload_str).map_err(|e| {
            IndexError::StateRefused(format!("state payload is not valid JSON: {e}"))
        })?;
        let payload = &payload;

        let encoder_tag = envelope
            .get("encoder_tag")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                IndexError::StateRefused("state envelope missing encoder_tag field".to_string())
            })?;
        if encoder_tag != self.encoder.tag() {
            return Err(IndexError::StateRefused(format!(
                "encoder tag mismatch: state was written with {encoder_tag:?}, current encoder is {:?}",
                self.encoder.tag()
            )));
        }

        let docs_json = payload
            .get("docs")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                IndexError::StateRefused("state payload docs field is not an array".to_string())
            })?;

        let expected_dim = self.encoder.dim();

        let mut new_docs: Vec<Doc> = Vec::with_capacity(docs_json.len());
        let mut new_by_key: HashMap<String, usize> = HashMap::with_capacity(docs_json.len());
        let mut new_df: HashMap<String, usize> = HashMap::new();
        let mut new_df_all: HashMap<String, usize> = HashMap::new();
        let mut new_total_tokens: usize = 0;

        for (idx, entry) in docs_json.iter().enumerate() {
            let obj = entry.as_object().ok_or_else(|| {
                IndexError::StateRefused(format!("docs[{idx}] is not a JSON object"))
            })?;

            let get_str = |field: &str| -> Result<String, IndexError> {
                obj.get(field)
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| {
                        IndexError::StateRefused(format!(
                            "docs[{idx}] missing or non-string field {field:?}"
                        ))
                    })
            };

            let key = get_str("key")?;
            let assertion_id = get_str("assertion_id")?;
            let raw_id = get_str("raw_id")?;
            let scope = get_str("scope")?;
            let date_str = get_str("date")?;
            let text = get_str("text")?;
            let state_str = get_str("state")?;

            let date = Date::parse(&date_str).ok_or_else(|| {
                IndexError::StateRefused(format!(
                    "docs[{idx}] has unparseable date {date_str:?}"
                ))
            })?;

            let state = match state_str.as_str() {
                "proven" => State::Proven,
                "claimed" => State::Claimed,
                "unknown" => State::Unknown,
                other => {
                    return Err(IndexError::StateRefused(format!(
                        "docs[{idx}] has unknown state {other:?}"
                    )))
                }
            };

            let vector_arr = obj
                .get("vector")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    IndexError::StateRefused(format!("docs[{idx}] vector is not an array"))
                })?;
            let mut vector: Vec<f32> = Vec::with_capacity(vector_arr.len());
            for (vi, v) in vector_arr.iter().enumerate() {
                let f = v.as_f64().ok_or_else(|| {
                    IndexError::StateRefused(format!(
                        "docs[{idx}] vector[{vi}] is not a number"
                    ))
                })?;
                vector.push(f as f32);
            }
            if vector.len() != expected_dim {
                return Err(IndexError::StateRefused(format!(
                    "docs[{idx}] vector has dimension {}, expected {expected_dim}",
                    vector.len()
                )));
            }

            // The spine is the store of record: state
            // naming an assertion or raw record it does
            // not hold is refused, never applied.
            match self.spine.get_assertion(&assertion_id)? {
                Some(_) => {}
                None => {
                    return Err(IndexError::StateRefused(format!(
                        "docs[{idx}] references assertion {assertion_id:?} not present in spine"
                    )))
                }
            }
            if self.spine.get_raw(&raw_id).is_none() {
                return Err(IndexError::StateRefused(format!(
                    "docs[{idx}] references raw record {raw_id:?} not present in spine"
                )));
            }

            let tokens = text::tokenize(&text);
            let content = derive_content(&tokens);

            for t in &content {
                *new_df.entry(t.clone()).or_insert(0) += 1;
            }
            {
                let mut seen = HashSet::new();
                for t in &tokens {
                    if seen.insert(t.clone()) {
                        *new_df_all.entry(t.clone()).or_insert(0) += 1;
                    }
                }
            }
            new_total_tokens += tokens.len();

            if new_by_key.insert(key.clone(), idx).is_some() {
                return Err(IndexError::StateRefused(format!(
                    "docs[{idx}] duplicates document key {key:?}"
                )));
            }

            new_docs.push(Doc {
                key,
                assertion_id,
                raw_id,
                scope,
                date,
                text,
                tokens,
                content,
                vector,
                state,
            });
        }

        let succ_json = payload
            .get("succ")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                IndexError::StateRefused("state payload succ field is not an array".to_string())
            })?;

        let mut new_succ: HashMap<usize, usize> = HashMap::with_capacity(succ_json.len());
        for (si, pair) in succ_json.iter().enumerate() {
            let arr = pair.as_array().ok_or_else(|| {
                IndexError::StateRefused(format!("succ[{si}] is not an array"))
            })?;
            if arr.len() != 2 {
                return Err(IndexError::StateRefused(format!(
                    "succ[{si}] does not have exactly two elements"
                )));
            }
            let from_key = arr[0].as_str().ok_or_else(|| {
                IndexError::StateRefused(format!("succ[{si}][0] is not a string"))
            })?;
            let to_key = arr[1].as_str().ok_or_else(|| {
                IndexError::StateRefused(format!("succ[{si}][1] is not a string"))
            })?;
            let from_idx = *new_by_key.get(from_key).ok_or_else(|| {
                IndexError::StateRefused(format!(
                    "succ[{si}] references unknown source key {from_key:?}"
                ))
            })?;
            let to_idx = *new_by_key.get(to_key).ok_or_else(|| {
                IndexError::StateRefused(format!(
                    "succ[{si}] references unknown target key {to_key:?}"
                ))
            })?;
            new_succ.insert(from_idx, to_idx);
        }

        let restored_count = new_docs.len();

        self.docs = new_docs;
        self.by_key = new_by_key;
        self.succ = new_succ;
        self.df = new_df;
        self.df_all = new_df_all;
        self.total_tokens = new_total_tokens;

        Ok(RestoreOutcome::Restored {
            docs: restored_count,
        })
    }

    // ── ingest ──────────────────────────────────────────────────────────────

    /// Ingest one statement under `key`, dated `date`.
    /// Returns the keys this statement retired (its change
    /// decisions). The statement lands in the spine as a raw
    /// record + assertion; a retirement lands as a spine
    /// supersession whose successor is this statement's
    /// assertion.
    pub fn ingest(&mut self, key: &str, date: Date, text: &str) -> Result<Vec<String>, IndexError> {
        self.ingest_with_state(key, date, text, State::Claimed)
    }

    pub fn ingest_with_state(
        &mut self,
        key: &str,
        date: Date,
        text: &str,
        state: State,
    ) -> Result<Vec<String>, IndexError> {
        self.ingest_full(key, date, text, state, "user")
    }

    /// Ingest one statement under an explicit scope. The
    /// scope is carried on the raw record and the doc; the
    /// projection layer (WO-A02) intersects on it at read
    /// time. Existing callers file under `"user"`.
    pub fn ingest_full(
        &mut self,
        key: &str,
        date: Date,
        text: &str,
        state: State,
        scope: &str,
    ) -> Result<Vec<String>, IndexError> {
        if self.by_key.contains_key(key) {
            return Err(IndexError::Invalid(format!("duplicate key {key}")));
        }
        let tokens = text::tokenize(text);
        let vector = self.encoder.embed_one(text, encoder::EmbedKind::Passage)?;
        if vector.len() != self.encoder.dim() {
            return Err(IndexError::Invalid(format!(
                "encoder {} returned {} dims, its tag promises {}",
                self.encoder.tag(),
                vector.len(),
                self.encoder.dim()
            )));
        }

        // Decide BEFORE inserting: the decider sees the
        // corpus as it stood when the statement arrived.
        let retire = self.decide(&tokens, &vector, text, date);

        let rec = match self.spine.ingest(
            NewRawRecord {
                source_kind: mneme_spine::SourceKind::Chat,
                speaker: "user".into(),
                session_id: "mneme-index".into(),
                ts_observed_ms: date.to_ms(),
                ts_valid_ms: None,
                text: text.as_bytes().to_vec(),
                provenance_ref: format!("mneme-index:{key}"),
                scope: scope.into(),
            },
            &date.to_string(),
        )? {
            IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => r,
        };
        let input = AssertionInput {
            subject: format!("stmt:{key}"),
            predicate: "states".into(),
            object: ref_graph_store::Term::literal(serde_json::json!(text)),
            state,
            raw_id: rec.id.clone(),
            span: "full".into(),
            valid_from_ms: Some(date.to_ms()),
        };
        let new_idx = self.docs.len();
        let (assertion_id, retired_keys) = match retire {
            Some(old_idx) => {
                let old = &self.docs[old_idx];
                let close_ms = if date.to_ms() > old.date.to_ms() {
                    date.to_ms()
                } else {
                    old.date.to_ms() + 1
                };
                let sup = self.spine.supersede(&old.assertion_id.clone(), &input, close_ms, &date.to_string())?;
                self.succ.insert(old_idx, new_idx);
                (sup.successor.id, vec![old.key.clone()])
            }
            None => {
                let a = self.spine.file_assertion(&input, &date.to_string())?;
                (a.id, Vec::new())
            }
        };

        let content: Vec<String> = derive_content(&tokens);
        for t in &content {
            *self.df.entry(t.clone()).or_insert(0) += 1;
        }
        // BM25 document frequency counts every token, not
        // only content tokens (the baseline's idf is over
        // full token sets).
        {
            let mut seen = HashSet::new();
            for t in &tokens {
                if seen.insert(t.clone()) {
                    *self.df_all.entry(t.clone()).or_insert(0) += 1;
                }
            }
        }
        self.total_tokens += tokens.len();
        self.by_key.insert(key.to_string(), new_idx);
        self.docs.push(Doc {
            key: key.to_string(),
            assertion_id,
            raw_id: rec.id.clone(),
            scope: scope.to_string(),
            date,
            text: text.to_string(),
            tokens,
            content,
            vector,
            state,
        });
        Ok(retired_keys)
    }

    /// Ingest one statement as an additional assertion
    /// citing the SAME raw record as an existing doc —
    /// the read-model shape of mneme-write's extraction
    /// (one RawRecord, several assertions citing its
    /// spans; WO-M06 files exactly this into the spine of
    /// record). Until now the read model could not
    /// represent it: every mirrored assertion minted its
    /// own raw record, losing the shared-provenance
    /// relation the Ownership layer (Amendment §A2.2)
    /// projects over (MSX-120).
    ///
    /// The statement's text must appear verbatim in the
    /// cited record's bytes; the citation is the span it
    /// occupies there — byte-exact or the filing is
    /// refused. No change decision runs: sibling
    /// assertions of one record are not rivals, and the
    /// decider retiring one for the other would corrupt
    /// the extraction's own structure.
    pub fn ingest_citing(
        &mut self,
        key: &str,
        date: Date,
        text: &str,
        state: State,
        scope: &str,
        cite_key: &str,
    ) -> Result<Vec<String>, IndexError> {
        if self.by_key.contains_key(key) {
            return Err(IndexError::Invalid(format!("duplicate key {key}")));
        }
        let cited_raw = self
            .by_key
            .get(cite_key)
            .map(|&i| self.docs[i].raw_id.clone())
            .ok_or_else(|| {
                IndexError::Invalid(format!("cite target {cite_key} not held"))
            })?;
        let rec = self.spine.get_raw(&cited_raw).ok_or_else(|| {
            IndexError::Invalid(format!("cited raw record {cited_raw} not held"))
        })?;
        let hay = String::from_utf8_lossy(&rec.text).into_owned();
        let start = hay.find(text).ok_or_else(|| {
            IndexError::Invalid(format!(
                "statement text is not a span of the cited record {cited_raw}"
            ))
        })?;
        let span = format!("{}..{}", start, start + text.len());
        let tokens = text::tokenize(text);
        let vector = self.encoder.embed_one(text, encoder::EmbedKind::Passage)?;
        if vector.len() != self.encoder.dim() {
            return Err(IndexError::Invalid(format!(
                "encoder {} returned {} dims, its tag promises {}",
                self.encoder.tag(),
                vector.len(),
                self.encoder.dim()
            )));
        }
        let input = AssertionInput {
            subject: format!("stmt:{key}"),
            predicate: "states".into(),
            object: ref_graph_store::Term::literal(serde_json::json!(text)),
            state,
            raw_id: cited_raw.clone(),
            span,
            valid_from_ms: Some(date.to_ms()),
        };
        let a = self.spine.file_assertion(&input, &date.to_string())?;
        let content: Vec<String> = derive_content(&tokens);
        for t in &content {
            *self.df.entry(t.clone()).or_insert(0) += 1;
        }
        {
            let mut seen = HashSet::new();
            for t in &tokens {
                if seen.insert(t.clone()) {
                    *self.df_all.entry(t.clone()).or_insert(0) += 1;
                }
            }
        }
        self.total_tokens += tokens.len();
        let new_idx = self.docs.len();
        self.by_key.insert(key.to_string(), new_idx);
        self.docs.push(Doc {
            key: key.to_string(),
            assertion_id: a.id,
            raw_id: cited_raw,
            scope: scope.to_string(),
            date,
            text: text.to_string(),
            tokens,
            content,
            vector,
            state,
        });
        Ok(Vec::new())
    }

    /// The hybrid decider: the best standing candidate by
    /// combined evidence, retired only when dense AND
    /// lexical evidence both clear their bars and (if
    /// required) a specific token is shared.
    fn decide(&self, tokens: &[String], vector: &[f32], text: &str, date: Date) -> Option<usize> {
        if self.docs.is_empty() {
            return None;
        }
        let stats = self.own_stats();
        let self_score = self.bm25(&stats, tokens, tokens);
        let query_content: HashSet<&str> = tokens.iter().map(|t| t.as_str()).filter(|t| text::is_content(t)).collect();
        let mut best: Option<(f64, usize)> = None;
        for (idx, doc) in self.docs.iter().enumerate() {
            if self.succ.contains_key(&idx) || doc.date > date || doc.text == text {
                continue;
            }
            let cos = embed::cosine(vector, &doc.vector);
            if cos < self.config.decider.min_cosine {
                continue;
            }
            let ratio = if self_score > 0.0 {
                self.bm25(&stats, tokens, &doc.tokens) / self_score
            } else {
                0.0
            };
            if ratio < self.config.decider.min_bm25_ratio {
                continue;
            }
            if self.config.decider.require_trusted
                && !self.shares_specific(&stats, &query_content, &doc.content)
            {
                continue;
            }
            let combined = cos + ratio;
            if best.map_or(true, |(bs, _)| combined > bs) {
                best = Some((combined, idx));
            }
        }
        best.map(|(_, idx)| idx)
    }

    fn trusted_cap(&self, stats: &Stats) -> usize {
        let n = stats.n.max(1) as f64;
        ((self.config.trusted_max_df_frac * n).ceil() as usize).max(1)
    }

    fn is_specific(&self, stats: &Stats, token: &str) -> bool {
        text::is_content(token) && stats.df.get(token).copied().unwrap_or(0) <= self.trusted_cap(stats)
    }

    fn shares_specific(&self, stats: &Stats, query_content: &HashSet<&str>, doc_content: &[String]) -> bool {
        doc_content
            .iter()
            .any(|t| query_content.contains(t.as_str()) && self.is_specific(stats, t))
    }

    // ── scoring arms ────────────────────────────────────────────────────────

    fn idf(&self, stats: &Stats, term: &str) -> f64 {
        let n = stats.n as f64;
        let df = stats.df_all.get(term).copied().unwrap_or(0) as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    /// Okapi BM25, the baseline's exact arithmetic (k1 1.2,
    /// b 0.75), over the given corpus statistics.
    fn bm25(&self, stats: &Stats, query_tokens: &[String], doc_tokens: &[String]) -> f64 {
        if stats.n == 0 || doc_tokens.is_empty() {
            return 0.0;
        }
        let avgdl = stats.total_tokens as f64 / stats.n as f64;
        if avgdl == 0.0 {
            return 0.0;
        }
        let dl = doc_tokens.len() as f64;
        let mut tf: HashMap<&str, f64> = HashMap::new();
        for t in doc_tokens {
            *tf.entry(t.as_str()).or_insert(0.0) += 1.0;
        }
        let mut seen: HashSet<&str> = HashSet::new();
        let mut score = 0.0;
        for qt in query_tokens {
            if !seen.insert(qt.as_str()) {
                continue;
            }
            let f = tf.get(qt.as_str()).copied().unwrap_or(0.0);
            if f == 0.0 {
                continue;
            }
            score += self.idf(stats, qt) * (f * (K1 + 1.0)) / (f + K1 * (1.0 - B + B * dl / avgdl));
        }
        score
    }

    // ── read path ───────────────────────────────────────────────────────────

    /// Classify a question (SPEC §1.4 step 1): a resolvable
    /// time phrase makes it `dated` (a phrase reaching today
    /// means `now`); history markers make it `history`; the
    /// default is `now`.
    pub fn mode_of(&self, query: &str, today: Date) -> Mode {
        if let Some(span) = when::resolve(query, today, false) {
            return match span.point(today, self.config.pick) {
                Some(as_of) => Mode::Dated {
                    as_of,
                    span_end: span.end,
                },
                None => Mode::Now,
            };
        }
        if is_history(query) {
            return Mode::History;
        }
        Mode::Now
    }

    /// The full read pipeline for a natural question.
    pub fn search(&self, query: &str, today: Date, limit: usize) -> Vec<Hit> {
        let mode = self.mode_of(query, today);
        self.run(query, today, mode, limit, None)
    }

    /// Search as of an explicit date (the bench's oracle
    /// mode hands the date over; no phrase parsing, no mode
    /// classification — the caller's date is the question).
    pub fn search_asof(&self, query: &str, as_of: Date, limit: usize) -> Vec<Hit> {
        self.run(
            query,
            as_of,
            Mode::Dated {
                as_of,
                span_end: as_of,
            },
            limit,
            None,
        )
    }

    /// The read pipeline inside a projection (WO-A02,
    /// Amendment §A3.2): the candidate pool is intersected
    /// with `view` (statement keys) BEFORE either arm ranks
    /// anything, and every corpus statistic is computed
    /// over the view alone — filter-then-rank, so rank can
    /// never leak the existence of an unprojected fact.
    pub fn search_view(
        &self,
        query: &str,
        today: Date,
        limit: usize,
        view: &HashSet<String>,
    ) -> Vec<Hit> {
        let mode = self.mode_of(query, today);
        let idxs: HashSet<usize> = view.iter().filter_map(|k| self.by_key.get(k).copied()).collect();
        self.run(query, today, mode, limit, Some(&idxs))
    }

    /// [`Index::search_view`] with an explicit as-of date.
    pub fn search_asof_view(
        &self,
        query: &str,
        as_of: Date,
        limit: usize,
        view: &HashSet<String>,
    ) -> Vec<Hit> {
        let idxs: HashSet<usize> = view.iter().filter_map(|k| self.by_key.get(k).copied()).collect();
        self.run(
            query,
            as_of,
            Mode::Dated {
                as_of,
                span_end: as_of,
            },
            limit,
            Some(&idxs),
        )
    }

    // ── reranked reads (WO-M07) ─────────────────────────────────────────────
    //
    // The same pipeline with the §1.4 step-6 rerank stage
    // engaged: `reranker` reorders the fused top `top_n`
    // (a caller knob; the SPEC's band is 20–50) before the
    // final `limit` cut. On a view read the candidates are
    // view-restricted by construction — the stage runs
    // inside `run_stage`, downstream of the view filter.

    /// [`Index::search`] with the rerank stage engaged.
    pub fn search_reranked(
        &self,
        query: &str,
        today: Date,
        limit: usize,
        reranker: &dyn rerank::Reranker,
        top_n: usize,
    ) -> Vec<Hit> {
        let mode = self.mode_of(query, today);
        self.run_stage(query, today, mode, limit, None, Some((reranker, top_n)))
    }

    /// [`Index::search_asof`] with the rerank stage engaged.
    pub fn search_asof_reranked(
        &self,
        query: &str,
        as_of: Date,
        limit: usize,
        reranker: &dyn rerank::Reranker,
        top_n: usize,
    ) -> Vec<Hit> {
        self.run_stage(
            query,
            as_of,
            Mode::Dated {
                as_of,
                span_end: as_of,
            },
            limit,
            None,
            Some((reranker, top_n)),
        )
    }

    /// [`Index::search_view`] with the rerank stage engaged.
    pub fn search_view_reranked(
        &self,
        query: &str,
        today: Date,
        limit: usize,
        view: &HashSet<String>,
        reranker: &dyn rerank::Reranker,
        top_n: usize,
    ) -> Vec<Hit> {
        let mode = self.mode_of(query, today);
        let idxs: HashSet<usize> = view.iter().filter_map(|k| self.by_key.get(k).copied()).collect();
        self.run_stage(query, today, mode, limit, Some(&idxs), Some((reranker, top_n)))
    }

    /// [`Index::search_asof_view`] with the rerank stage engaged.
    pub fn search_asof_view_reranked(
        &self,
        query: &str,
        as_of: Date,
        limit: usize,
        view: &HashSet<String>,
        reranker: &dyn rerank::Reranker,
        top_n: usize,
    ) -> Vec<Hit> {
        let idxs: HashSet<usize> = view.iter().filter_map(|k| self.by_key.get(k).copied()).collect();
        self.run_stage(
            query,
            as_of,
            Mode::Dated {
                as_of,
                span_end: as_of,
            },
            limit,
            Some(&idxs),
            Some((reranker, top_n)),
        )
    }

    fn run(
        &self,
        query: &str,
        today: Date,
        mode: Mode,
        limit: usize,
        view: Option<&HashSet<usize>>,
    ) -> Vec<Hit> {
        self.run_stage(query, today, mode, limit, view, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_stage(
        &self,
        query: &str,
        today: Date,
        mode: Mode,
        limit: usize,
        view: Option<&HashSet<usize>>,
        rerank: Option<(&dyn rerank::Reranker, usize)>,
    ) -> Vec<Hit> {
        if self.docs.is_empty() || limit == 0 {
            return Vec::new();
        }
        let stats = match view {
            Some(v) => self.view_stats(v),
            None => self.own_stats(),
        };
        let pool_end = match mode {
            Mode::Dated { span_end, .. } => span_end,
            _ => today,
        };
        let pool: Vec<usize> = (0..self.docs.len())
            .filter(|&i| self.docs[i].date <= pool_end)
            .filter(|&i| view.map_or(true, |v| v.contains(&i)))
            .collect();
        if pool.is_empty() {
            return Vec::new();
        }
        let qtokens = text::tokenize(query);
        let query_content: HashSet<&str> =
            qtokens.iter().map(|t| t.as_str()).filter(|t| text::is_content(t)).collect();

        // Arm rankings over the pool (rank 1 = best; only
        // positive scores participate, as in the baselines).
        let mut dense_rank: HashMap<usize, usize> = HashMap::new();
        if self.config.dense_enabled {
            let qv = match self.encoder.embed_one(query, encoder::EmbedKind::Query) {
                Ok(v) => Some(v),
                Err(e) => {
                    *self.embed_error.lock().unwrap() = Some(e.to_string());
                    None
                }
            };
            let mut scored: Vec<(f64, usize)> = match &qv {
                Some(qv) => pool
                    .iter()
                    .map(|&i| (embed::cosine(qv, &self.docs[i].vector), i))
                    .filter(|(s, _)| *s > 0.0)
                    .collect(),
                None => Vec::new(),
            };
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
            for (r, (_, i)) in scored.into_iter().enumerate() {
                dense_rank.insert(i, r + 1);
            }
        }
        let mut bm25_rank: HashMap<usize, usize> = HashMap::new();
        if self.config.lexical_enabled {
            let mut scored: Vec<(f64, usize)> = pool
                .iter()
                .map(|&i| (self.bm25(&stats, &qtokens, &self.docs[i].tokens), i))
                .filter(|(s, _)| *s > 0.0)
                .collect();
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
            for (r, (_, i)) in scored.into_iter().enumerate() {
                bm25_rank.insert(i, r + 1);
            }
        }
        // The lexical arm that enters fusion: trusted hits
        // only, or every hit (caller knob). Ranks are the
        // arm's own ranks among the admitted hits.
        let lexical_rank: HashMap<usize, usize> = {
            let admitted: Vec<usize> = {
                let mut v: Vec<(usize, usize)> = bm25_rank.iter().map(|(&i, &r)| (r, i)).collect();
                v.sort();
                v.into_iter()
                    .map(|(_, i)| i)
                    .filter(|&i| match self.config.fusion {
                        Fusion::FuseAll => true,
                        Fusion::TrustedLexical => {
                            self.shares_specific(&stats, &query_content, &self.docs[i].content)
                        }
                    })
                    .collect()
            };
            admitted
                .into_iter()
                .enumerate()
                .map(|(r, i)| (i, r + 1))
                .collect()
        };

        // RRF fusion.
        let k = self.config.rrf_k;
        let mut fused: Vec<(f64, usize)> = pool
            .iter()
            .filter_map(|&i| {
                let mut s = 0.0;
                if let Some(r) = dense_rank.get(&i) {
                    s += 1.0 / (k + *r as f64);
                }
                if let Some(r) = lexical_rank.get(&i) {
                    s += 1.0 / (k + *r as f64);
                }
                if s > 0.0 {
                    Some((s, i))
                } else {
                    None
                }
            })
            .collect();
        fused.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));

        // Temporal resolution: map each candidate to the
        // version standing at the reference date (now /
        // dated), or leave versions alone (history). First
        // occurrence of a resolved doc wins its position.
        let as_of = match mode {
            Mode::Dated { as_of, .. } => Some(as_of),
            Mode::Now => Some(today),
            Mode::History => None,
        };
        let mut resolved: Vec<(f64, usize)> = Vec::new();
        let mut emitted: HashSet<usize> = HashSet::new();
        for (score, i) in fused {
            let j = match as_of {
                Some(t) => self.resolve_asof(i, t),
                None => i,
            };
            if self.docs[j].date > pool_end {
                continue;
            }
            // A successor outside the projection is never
            // emitted: temporal resolution stays inside the
            // view it was granted.
            if let Some(v) = view {
                if !v.contains(&j) {
                    continue;
                }
            }
            if emitted.insert(j) {
                resolved.push((score, j));
            }
        }

        // Recency + provenance weighting.
        let (min_d, max_d) = {
            let mut lo = i64::MAX;
            let mut hi = i64::MIN;
            for &i in &pool {
                lo = lo.min(self.docs[i].date.days());
                hi = hi.max(self.docs[i].date.days());
            }
            (lo, hi)
        };
        let mut weighted: Vec<(f64, usize, usize)> = resolved
            .into_iter()
            .enumerate()
            .map(|(pos, (score, i))| {
                let doc = &self.docs[i];
                let mut factor = self.config.state_weight(doc.state);
                if !matches!(mode, Mode::History) && self.config.recency_weight != 0.0 {
                    let norm = if max_d > min_d {
                        (doc.date.days() - min_d) as f64 / (max_d - min_d) as f64
                    } else {
                        0.0
                    };
                    factor *= 1.0 + self.config.recency_weight * norm;
                }
                (score * factor, i, pos)
            })
            .collect();
        weighted.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.2.cmp(&b.2))
        });

        // Rerank stage (SPEC §1.4 step 6, WO-M07): the
        // caller-supplied reranker reorders the fused
        // top-N. Candidates are built here, from documents
        // the pool (and view, when present) already
        // admitted — the reranker is handed nothing the
        // fused pipeline did not produce. A reranker whose
        // answer is not a true permutation is down: the
        // fused order stands. Hits keep their fused scores;
        // the stage changes order, not scores.
        if let Some((reranker, top_n)) = rerank {
            let n = top_n.min(weighted.len());
            if n > 1 {
                let cands: Vec<rerank::FusedCandidate> = weighted[..n]
                    .iter()
                    .map(|(score, i, _)| {
                        let doc = &self.docs[*i];
                        rerank::FusedCandidate::new(
                            doc.key.clone(),
                            doc.assertion_id.clone(),
                            doc.text.clone(),
                            *score,
                        )
                    })
                    .collect();
                let views: Vec<&dyn rerank::CandidateView> =
                    cands.iter().map(|c| c as &dyn rerank::CandidateView).collect();
                if let Some(order) = rerank::validate_order(&reranker.order(query, &views), n) {
                    let mut re: Vec<(f64, usize, usize)> =
                        order.iter().map(|&k| weighted[k]).collect();
                    re.extend_from_slice(&weighted[n..]);
                    weighted = re;
                }
            }
        }
        weighted
            .into_iter()
            .take(limit)
            .map(|(score, i, _)| Hit {
                key: self.docs[i].key.clone(),
                assertion_id: self.docs[i].assertion_id.clone(),
                score,
                mode,
            })
            .collect()
    }

    /// The version of doc `idx` standing at `as_of`: follow
    /// successor links while the successor was already
    /// stated by then.
    fn resolve_asof(&self, idx: usize, as_of: Date) -> usize {
        let mut cur = idx;
        while let Some(&s) = self.succ.get(&cur) {
            if self.docs[s].date <= as_of {
                cur = s;
            } else {
                break;
            }
        }
        cur
    }
}

/// Deterministic history markers (SPEC §1.4 step 1):
/// past-tense auxiliaries, "ever", "how many", and the
/// unresolvable-but-past phrases the donor's `when` refuses
/// ("back then", "a while ago") — refused as *dates*, but
/// they still mark the question as a history question.
fn is_history(query: &str) -> bool {
    let toks = text::tokenize(query);
    let has = |w: &str| toks.iter().any(|t| t == w);
    let phrase = |p: &[&str]| toks.windows(p.len()).any(|w| w == p);
    has("ever")
        || has("did")
        || has("was")
        || has("were")
        || has("had")
        || has("previously")
        || has("originally")
        || phrase(&["how", "many"])
        || phrase(&["used", "to"])
        || phrase(&["back", "then"])
        || phrase(&["a", "while", "ago"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const KEY: [u8; 32] = [0x2a; 32];

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mneme-index-test-{}-{}", std::process::id(), tag));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn config() -> RetrievalConfig {
        RetrievalConfig {
            fusion: Fusion::TrustedLexical,
            rrf_k: 60.0,
            dense_enabled: true,
            lexical_enabled: true,
            pick: Pick::Mid,
            recency_weight: 0.0,
            state_proven: 1.0,
            state_claimed: 1.0,
            state_unknown: 1.0,
            trusted_max_df_frac: 0.34,
            decider: DeciderConfig {
                min_cosine: 0.05,
                min_bm25_ratio: 0.05,
                require_trusted: true,
            },
        }
    }

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn supersede_then_now_and_past() {
        let dir = tmpdir("sup");
        let mut ix = Index::open(&dir, "test", &KEY, config()).unwrap();
        ix.ingest("s1", d("2026-01-05"), "My phone is an iPhone 12 and the battery still lasts all day")
            .unwrap();
        ix.ingest("s2", d("2026-03-14"), "Took the bus to the market on Saturday and bought tulips")
            .unwrap();
        let retired = ix
            .ingest("s3", d("2026-06-10"), "Got a Pixel 9 today, finally replaced the old iPhone")
            .unwrap();
        assert_eq!(retired, vec!["s1".to_string()]);
        assert_eq!(ix.successor_of("s1"), Some("s3".to_string()));

        // Now: the successor answers; the stale fact is not
        // in the result at all (it resolves to its head).
        let hits = ix.search("What phone do I have?", d("2026-11-01"), 10);
        assert_eq!(hits[0].key, "s3");
        assert!(hits.iter().all(|h| h.key != "s1"));

        // Dated: back in March the iPhone stood.
        let hits = ix.search("What phone did I have back in March?", d("2026-11-01"), 10);
        assert_eq!(hits[0].mode, Mode::Dated { as_of: d("2026-03-15"), span_end: d("2026-03-31") });
        assert_eq!(hits[0].key, "s1");

        // History: both versions are admissible.
        let hits = ix.search("What phones have I ever owned?", d("2026-11-01"), 10);
        let keys: Vec<&str> = hits.iter().map(|h| h.key.as_str()).collect();
        assert!(keys.contains(&"s1") && keys.contains(&"s3"), "{keys:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encoder_kill_lexical_only_still_answers() {
        let dir = tmpdir("kill");
        let mut cfg = config();
        cfg.dense_enabled = false;
        let mut ix = Index::open(&dir, "test", &KEY, cfg).unwrap();
        ix.ingest("a", d("2026-01-05"), "Zack is allergic to shellfish").unwrap();
        ix.ingest("b", d("2026-02-05"), "The rent for the studio is due monthly").unwrap();
        let hits = ix.search("What is Zack allergic to?", d("2026-11-01"), 10);
        assert_eq!(hits[0].key, "a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trusted_gate_excludes_ubiquitous_token_hits() {
        let dir = tmpdir("trust");
        let mut cfg = config();
        cfg.dense_enabled = false; // isolate the lexical arm
        // Isolate the gate from the decider: these templated
        // sentences are update-shaped, and this test is about
        // fusion admission, not retirement.
        cfg.decider.min_cosine = 2.0;
        let mut ix = Index::open(&dir, "test", &KEY, cfg).unwrap();
        // "phone" is in every doc (df = n, never specific);
        // "zebra" is in one.
        ix.ingest("a", d("2026-01-01"), "The phone case with the zebra stripe arrived").unwrap();
        ix.ingest("b", d("2026-01-02"), "The phone battery lasts all day").unwrap();
        ix.ingest("c", d("2026-01-03"), "The phone screen is cracked").unwrap();
        ix.ingest("d", d("2026-01-04"), "The phone charger is in the drawer").unwrap();
        let hits = ix.search("phone zebra", d("2026-11-01"), 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].key, "a");
        // Under FuseAll the ubiquitous-token hits enter.
        let dir2 = tmpdir("trust2");
        let mut cfg2 = config();
        cfg2.dense_enabled = false;
        cfg2.decider.min_cosine = 2.0;
        cfg2.fusion = Fusion::FuseAll;
        let mut ix2 = Index::open(&dir2, "test", &KEY, cfg2).unwrap();
        ix2.ingest("a", d("2026-01-01"), "The phone case with the zebra stripe arrived").unwrap();
        ix2.ingest("b", d("2026-01-02"), "The phone battery lasts all day").unwrap();
        ix2.ingest("c", d("2026-01-03"), "The phone screen is cracked").unwrap();
        ix2.ingest("d", d("2026-01-04"), "The phone charger is in the drawer").unwrap();
        let hits2 = ix2.search("phone zebra", d("2026-11-01"), 10);
        assert!(hits2.len() > 1);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn decider_refuses_unrelated_and_duplicate_key() {
        let dir = tmpdir("decide");
        let mut ix = Index::open(&dir, "test", &KEY, config()).unwrap();
        ix.ingest("a", d("2026-01-01"), "My rent is 900 dollars a month for the studio").unwrap();
        let retired = ix
            .ingest("b", d("2026-02-01"), "I bought tulips and bread at the market on Saturday")
            .unwrap();
        assert!(retired.is_empty());
        assert!(ix.ingest("a", d("2026-03-01"), "anything").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_weighting_orders_proven_above_unknown() {
        let dir = tmpdir("state");
        let mut cfg = config();
        cfg.state_proven = 2.0;
        cfg.state_unknown = 0.5;
        let mut ix = Index::open(&dir, "test", &KEY, cfg).unwrap();
        ix.ingest_with_state("u", d("2026-01-01"), "Zack is allergic to peanuts", State::Unknown)
            .unwrap();
        ix.ingest_with_state("p", d("2026-01-02"), "Zack is allergic to shellfish", State::Proven)
            .unwrap();
        let hits = ix.search("What is Zack allergic to?", d("2026-11-01"), 10);
        assert_eq!(hits[0].key, "p");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── WO-M07 rerank stage wiring ──────────────────────────────────────────

    struct ReverseReranker;
    impl rerank::Reranker for ReverseReranker {
        fn order(&self, _q: &str, cands: &[&dyn rerank::CandidateView]) -> Vec<usize> {
            (0..cands.len()).rev().collect()
        }
    }

    struct BrokenReranker;
    impl rerank::Reranker for BrokenReranker {
        fn order(&self, _q: &str, cands: &[&dyn rerank::CandidateView]) -> Vec<usize> {
            vec![0; cands.len()]
        }
    }

    struct CountingReranker(std::cell::Cell<usize>);
    impl rerank::Reranker for CountingReranker {
        fn order(&self, _q: &str, cands: &[&dyn rerank::CandidateView]) -> Vec<usize> {
            self.0.set(cands.len());
            (0..cands.len()).collect()
        }
    }

    fn rerank_fixture(tag: &str) -> Index {
        let dir = tmpdir(tag);
        let mut cfg = config();
        cfg.decider.min_cosine = 2.0; // no retirements: pure ranking fixture
        let mut ix = Index::open(&dir, "test", &KEY, cfg).unwrap();
        ix.ingest("a", d("2026-01-01"), "Zack is allergic to shellfish").unwrap();
        ix.ingest("b", d("2026-02-01"), "Zack is allergic to peanuts").unwrap();
        ix.ingest("c", d("2026-03-01"), "The rent for the studio is due monthly").unwrap();
        ix
    }

    #[test]
    fn rerank_stage_reorders_the_fused_list() {
        let ix = rerank_fixture("rr-order");
        let plain: Vec<String> = ix
            .search("What is Zack allergic to?", d("2026-11-01"), 10)
            .iter()
            .map(|h| h.key.clone())
            .collect();
        let flipped: Vec<String> = ix
            .search_reranked("What is Zack allergic to?", d("2026-11-01"), 10, &ReverseReranker, 50)
            .iter()
            .map(|h| h.key.clone())
            .collect();
        let mut expect = plain.clone();
        expect.reverse();
        assert_eq!(flipped, expect);
    }

    #[test]
    fn broken_reranker_degrades_to_fused_order() {
        let ix = rerank_fixture("rr-broken");
        let plain: Vec<String> = ix
            .search("What is Zack allergic to?", d("2026-11-01"), 10)
            .iter()
            .map(|h| h.key.clone())
            .collect();
        let degraded: Vec<String> = ix
            .search_reranked("What is Zack allergic to?", d("2026-11-01"), 10, &BrokenReranker, 50)
            .iter()
            .map(|h| h.key.clone())
            .collect();
        assert_eq!(degraded, plain, "a non-permutation answer must leave the fused order standing");
    }

    #[test]
    fn rerank_stage_sees_exactly_top_n() {
        let ix = rerank_fixture("rr-topn");
        let plain = ix.search("What is Zack allergic to?", d("2026-11-01"), 10);
        assert!(plain.len() >= 3, "fixture must yield at least 3 fused hits, got {}", plain.len());
        let counter = CountingReranker(std::cell::Cell::new(0));
        let hits = ix.search_reranked("What is Zack allergic to?", d("2026-11-01"), 10, &counter, 2);
        assert_eq!(counter.0.get(), 2, "the reranker receives the fused top-N, no more");
        assert_eq!(hits.len(), plain.len(), "the tail beyond top-N still reaches the result");
    }
}
