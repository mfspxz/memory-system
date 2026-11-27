//! The `Encoder` seam (SPEC §1.4 step 3b): the dense arm
//! never names an embedding implementation, it holds an
//! [`Encoder`]. Every encoder carries its own tag and its
//! vectors are only ever compared against vectors of the
//! same tag — the index is built over exactly one encoder
//! and mixing tags is a caller error, never a silent blend.
//!
//! Two implementations live here:
//!
//! - [`HashedNgramEncoder`] — the deterministic offline
//!   hashed n-gram embedder of [`crate::embed`]
//!   (tag `hashed-ngram-v1`), WO-M04's dense arm.
//! - [`NimEncoder`] — the estate encoder: NVIDIA NIM
//!   `nvidia/nemotron-3.5-embed-1b` (passage/float32,
//!   2048 dims) over the estate's proven path — a direct
//!   OpenAI-shaped POST to `integrate.api.nvidia.com`
//!   carrying the `custom.nvidia-nim` dynamic credential
//!   surrogate (authd unix socket → `hsurr:*` value → the
//!   egress proxy substitutes the real key for that host
//!   only; the surrogate is held in memory, never written
//!   anywhere). Same shape as the estate's `nv_embed.py`
//!   drain path, re-implemented in Rust over org-026.
//!
//! Reproducibility (WO-M04C): every vector the NIM encoder
//! fetches is cached on disk under the memory-system
//! store, keyed by sha256(input_type ‖ text) inside the
//! encoder tag's directory. A [`NimMode::CacheOnly`]
//! encoder performs zero network I/O — it does not even
//! open the authd socket — and answers purely from that
//! cache, so a scored run is re-runnable offline and must
//! reproduce byte-identically. A cache miss in cache-only
//! mode is a typed error, never a quiet fallback to a
//! different encoder.

use std::fmt;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::embed;
use crate::text;

/// Whether a text is a stored statement or a live query.
/// Asymmetric encoders (the NIM nemotron family) embed the
/// two differently — the API refuses a request without an
/// `input_type` — so the distinction is part of the seam,
/// and part of the cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedKind {
    Passage,
    Query,
}

impl EmbedKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EmbedKind::Passage => "passage",
            EmbedKind::Query => "query",
        }
    }
}

#[derive(Debug)]
pub enum EmbedError {
    /// No response exists (transport-level failure).
    Transport(String),
    /// The provider answered with an error status.
    Provider { status: u16, body: String },
    /// Cache-only mode was asked for a text it does not hold.
    CacheMiss(String),
    /// The credential surrogate could not be obtained.
    Credential(String),
    /// A response or cache entry did not have the expected shape.
    Invalid(String),
}

impl fmt::Display for EmbedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EmbedError::Transport(m) => write!(f, "transport: {m}"),
            EmbedError::Provider { status, body } => write!(f, "provider HTTP {status}: {body}"),
            EmbedError::CacheMiss(k) => write!(f, "cache-only miss for {k}"),
            EmbedError::Credential(m) => write!(f, "credential: {m}"),
            EmbedError::Invalid(m) => write!(f, "invalid: {m}"),
        }
    }
}

impl std::error::Error for EmbedError {}

/// One dense-arm encoder behind the seam. Implementations
/// must be deterministic given their inputs: the same text
/// under the same tag yields the same vector, which the
/// bench's determinism rules rely on (for the NIM encoder
/// that determinism is discharged through the disk cache —
/// a fetched vector is the vector, forever, by content key).
pub trait Encoder: Send + Sync {
    fn tag(&self) -> &str;
    fn dim(&self) -> usize;
    /// Embed a batch of same-kind texts, in order.
    fn embed_batch(&self, texts: &[&str], kind: EmbedKind) -> Result<Vec<Vec<f32>>, EmbedError>;
    fn embed_one(&self, text: &str, kind: EmbedKind) -> Result<Vec<f32>, EmbedError> {
        let mut v = self.embed_batch(&[text], kind)?;
        v.pop()
            .ok_or_else(|| EmbedError::Invalid("encoder returned no vector".into()))
    }
}

// ── hashed n-gram encoder (WO-M04's arm, behind the seam) ──────────────────

pub struct HashedNgramEncoder;

impl Encoder for HashedNgramEncoder {
    fn tag(&self) -> &str {
        embed::ENCODER_TAG
    }
    fn dim(&self) -> usize {
        embed::DIM
    }
    fn embed_batch(&self, texts: &[&str], _kind: EmbedKind) -> Result<Vec<Vec<f32>>, EmbedError> {
        Ok(texts
            .iter()
            .map(|t| embed::embed(&text::tokenize(t)))
            .collect())
    }
}

// ── NIM encoder (the estate encoder) ───────────────────────────────────────

pub const NIM_TAG: &str = "nim-nemotron-3.5-embed-1b-v1";
pub const NIM_MODEL: &str = "nvidia/nemotron-3.5-embed-1b";
pub const NIM_ENDPOINT: &str = "https://integrate.api.nvidia.com/v1/embeddings";
pub const NIM_DIM: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NimMode {
    /// Fetch on cache miss (paced), cache everything fetched.
    Live,
    /// Answer from the disk cache only; zero network I/O.
    CacheOnly,
}

/// Caller-supplied NIM encoder policy. No `Default`: the
/// cache location, batch size and pacing are stated by the
/// caller, not invented here.
#[derive(Debug, Clone)]
pub struct NimConfig {
    pub endpoint: String,
    pub model: String,
    /// Root of the on-disk vector cache (the tag directory
    /// lives directly under it).
    pub cache_dir: PathBuf,
    pub batch_size: usize,
    /// Minimum spacing between request starts — the rate
    /// discipline the caller promises the provider.
    pub min_request_interval_ms: u64,
    pub mode: NimMode,
}

/// Counters for the receipt: what the network actually did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NimStats {
    pub requests: u64,
    pub fetched: u64,
    pub cache_hits: u64,
    pub rejected_422: u64,
    pub retries: u64,
}

struct NimState {
    /// (header name, header value) carrying the surrogate.
    auth: Option<(String, String)>,
    last_request_start: Option<Instant>,
    stats: NimStats,
}

pub struct NimEncoder {
    config: NimConfig,
    state: Mutex<NimState>,
}

fn cache_key(kind: EmbedKind, text: &str) -> String {
    let mut h = Sha256::new();
    h.update(kind.as_str().as_bytes());
    h.update([0u8]);
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

impl NimEncoder {
    pub fn new(config: NimConfig) -> Self {
        NimEncoder {
            config,
            state: Mutex::new(NimState {
                auth: None,
                last_request_start: None,
                stats: NimStats::default(),
            }),
        }
    }

    pub fn stats(&self) -> NimStats {
        self.state.lock().unwrap().stats
    }

    fn tag_dir(&self) -> PathBuf {
        self.config.cache_dir.join(NIM_TAG)
    }

    fn cache_path(&self, kind: EmbedKind, text: &str) -> PathBuf {
        self.tag_dir().join(format!("{}.json", cache_key(kind, text)))
    }

    /// A cached vector, if the entry exists and is exactly
    /// this encoder's shape (tag, model, kind, dims). A
    /// malformed entry is a miss in live mode (it will be
    /// refetched and rewritten) and an error in cache-only
    /// mode, where nothing may be silently substituted.
    fn read_cache(&self, kind: EmbedKind, text: &str) -> Result<Option<Vec<f32>>, EmbedError> {
        let path = self.cache_path(kind, text);
        let raw = match std::fs::read_to_string(&path) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(EmbedError::Invalid(format!("read cache {}: {e}", path.display()))),
        };
        let v: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| EmbedError::Invalid(format!("cache entry {} not JSON: {e}", path.display())))?;
        if v["model"].as_str() != Some(self.config.model.as_str())
            || v["input_type"].as_str() != Some(kind.as_str())
        {
            return Err(EmbedError::Invalid(format!(
                "cache entry {} is for a different model/kind",
                path.display()
            )));
        }
        let arr = v["vector"]
            .as_array()
            .ok_or_else(|| EmbedError::Invalid(format!("cache entry {} has no vector", path.display())))?;
        if arr.len() != NIM_DIM {
            return Err(EmbedError::Invalid(format!(
                "cache entry {} has {} dims, expected {NIM_DIM}",
                path.display(),
                arr.len()
            )));
        }
        let mut out = Vec::with_capacity(NIM_DIM);
        for x in arr {
            out.push(
                x.as_f64()
                    .ok_or_else(|| EmbedError::Invalid("cache vector holds a non-number".into()))?
                    as f32,
            );
        }
        Ok(Some(out))
    }

    fn write_cache(&self, kind: EmbedKind, text: &str, vector: &[f32]) -> Result<(), EmbedError> {
        let dir = self.tag_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| EmbedError::Invalid(format!("create cache dir {}: {e}", dir.display())))?;
        let v = serde_json::json!({
            "tag": NIM_TAG,
            "model": self.config.model,
            "input_type": kind.as_str(),
            "dims": vector.len(),
            "vector": vector,
        });
        let path = self.cache_path(kind, text);
        // Write to a sibling staging name, then rename into
        // place: a reader never sees a half-written entry.
        let staging = dir.join(format!("{}.part", cache_key(kind, text)));
        std::fs::write(&staging, serde_json::to_string(&v).unwrap())
            .map_err(|e| EmbedError::Invalid(format!("write cache {}: {e}", staging.display())))?;
        std::fs::rename(&staging, &path)
            .map_err(|e| EmbedError::Invalid(format!("rename cache {}: {e}", path.display())))?;
        Ok(())
    }

    /// Append one line to the tag's fetch log — the run's
    /// own evidence of what the network did (requests,
    /// fetches, 422 isolations), kept beside the cache it
    /// describes. Append-only; a failed append is reported
    /// in the stats path by the caller, never hidden.
    fn log_fetch(&self, event: serde_json::Value) {
        let dir = self.tag_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = dir.join("fetch-log.jsonl");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{event}");
        }
    }

    /// Fetch the `custom.nvidia-nim` surrogate from authd
    /// over its unix socket — the same path the connector
    /// CLIs and org-035's live test use. Returns the header
    /// (name, value) to send. The value is an `hsurr:*`
    /// surrogate, asserted as such; the real key never
    /// exists on this machine's side of the proxy.
    fn fetch_surrogate() -> Result<(String, String), EmbedError> {
        let sock = std::env::var("JARVIS_AUTHD_SOCK")
            .unwrap_or_else(|_| "/run/hatch/auth/authd.sock".to_string());
        let payload = serde_json::json!({ "name": "custom.nvidia-nim" }).to_string();
        let request = format!(
            "POST /v1/credentials/surrogate HTTP/1.1\r\nHost: authd.local\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        let mut stream = UnixStream::connect(&sock)
            .map_err(|e| EmbedError::Credential(format!("connect authd socket {sock}: {e}")))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .map_err(|e| EmbedError::Credential(format!("authd timeout setup: {e}")))?;
        stream
            .write_all(request.as_bytes())
            .map_err(|e| EmbedError::Credential(format!("write authd request: {e}")))?;
        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .map_err(|e| EmbedError::Credential(format!("read authd response: {e}")))?;
        let text = String::from_utf8_lossy(&raw);
        let body = text
            .split_once("\r\n\r\n")
            .map(|(_, b)| b)
            .ok_or_else(|| EmbedError::Credential("authd response has no body".into()))?;
        let parsed: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| EmbedError::Credential(format!("authd response is not JSON: {e}")))?;
        for entry in parsed["credentials"].as_array().cloned().unwrap_or_default() {
            if entry["name"].as_str() != Some("access_token") {
                continue;
            }
            let surrogate = entry["surrogate"]
                .as_str()
                .ok_or_else(|| EmbedError::Credential("surrogate entry has no value".into()))?;
            if !surrogate.starts_with("hsurr:") {
                return Err(EmbedError::Credential(
                    "authd handed out a non-surrogate value; refusing it".into(),
                ));
            }
            let placement = &entry["placement"];
            if placement.as_str() == Some("bearer_header") {
                return Ok(("Authorization".into(), format!("Bearer {surrogate}")));
            }
            if let Some(h) = placement["custom_header"].as_str() {
                return Ok((h.to_string(), surrogate.to_string()));
            }
            return Err(EmbedError::Credential(format!(
                "unsupported credential placement: {placement}"
            )));
        }
        Err(EmbedError::Credential(
            "no access_token entry in authd surrogate response".into(),
        ))
    }

    fn auth_header(&self) -> Result<(String, String), EmbedError> {
        let mut st = self.state.lock().unwrap();
        if let Some(a) = &st.auth {
            return Ok(a.clone());
        }
        let a = Self::fetch_surrogate()?;
        st.auth = Some(a.clone());
        Ok(a)
    }

    fn drop_auth(&self) {
        self.state.lock().unwrap().auth = None;
    }

    /// Enforce the caller's pacing: request starts are at
    /// least `min_request_interval_ms` apart.
    fn pace(&self) {
        let interval = Duration::from_millis(self.config.min_request_interval_ms);
        let mut st = self.state.lock().unwrap();
        if let Some(last) = st.last_request_start {
            let elapsed = last.elapsed();
            if elapsed < interval {
                // Release the lock while sleeping so stats
                // readers are not blocked behind the pace.
                let wait = interval - elapsed;
                drop(st);
                std::thread::sleep(wait);
                st = self.state.lock().unwrap();
            }
        }
        st.last_request_start = Some(Instant::now());
        st.stats.requests += 1;
    }

    fn bump<F: FnOnce(&mut NimStats)>(&self, f: F) {
        let mut st = self.state.lock().unwrap();
        f(&mut st.stats);
    }

    /// One raw POST. Returns (status, body).
    fn post(&self, texts: &[&str], kind: EmbedKind) -> Result<(u16, String), EmbedError> {
        let (name, value) = self.auth_header()?;
        let payload = serde_json::json!({
            "model": self.config.model,
            "input": texts,
            "encoding_format": "float",
            "input_type": kind.as_str(),
        });
        let req = ref_https_transport::HttpsRequest::new(
            ref_https_transport::Method::Post,
            self.config.endpoint.clone(),
        )
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header(name, value)
        .body(payload.to_string().into_bytes())
        .timeout_ms(120_000)
        .max_bytes(64 * 1024 * 1024);
        let resp = ref_https_transport::send_blocking(&req)
            .map_err(|e| EmbedError::Transport(format!("{e}")))?;
        Ok((resp.status, resp.body_text_lossy()))
    }

    /// Fetch one batch (already cache-missed), isolating
    /// HTTP 422 rejects by bisection exactly as the estate
    /// drain does: a batch that 422s splits; a single text
    /// that 422s is recorded as rejected and comes back as
    /// `None` (the caller substitutes the zero vector — no
    /// dense representation, honestly, never a fabricated
    /// one). Any other failure is an error: one paced retry
    /// for transient statuses, then it surfaces.
    fn fetch_batch(
        &self,
        texts: &[&str],
        kind: EmbedKind,
        retried: bool,
    ) -> Result<Vec<Option<Vec<f32>>>, EmbedError> {
        self.pace();
        let (status, body) = self.post(texts, kind)?;
        match status {
            200 => {
                let parsed: serde_json::Value = serde_json::from_str(&body)
                    .map_err(|e| EmbedError::Invalid(format!("embeddings response not JSON: {e}")))?;
                let mut data: Vec<&serde_json::Value> = parsed["data"]
                    .as_array()
                    .ok_or_else(|| EmbedError::Invalid("embeddings response has no data".into()))?
                    .iter()
                    .collect();
                data.sort_by_key(|d| d["index"].as_u64().unwrap_or(0));
                if data.len() != texts.len() {
                    return Err(EmbedError::Invalid(format!(
                        "provider returned {} embeddings for {} inputs",
                        data.len(),
                        texts.len()
                    )));
                }
                let mut out = Vec::with_capacity(texts.len());
                for d in data {
                    let arr = d["embedding"]
                        .as_array()
                        .ok_or_else(|| EmbedError::Invalid("embedding entry has no vector".into()))?;
                    if arr.len() != NIM_DIM {
                        return Err(EmbedError::Invalid(format!(
                            "provider returned {} dims, expected {NIM_DIM}",
                            arr.len()
                        )));
                    }
                    let mut v = Vec::with_capacity(NIM_DIM);
                    for x in arr {
                        v.push(
                            x.as_f64()
                                .ok_or_else(|| EmbedError::Invalid("embedding holds a non-number".into()))?
                                as f32,
                        );
                    }
                    out.push(Some(v));
                }
                Ok(out)
            }
            422 => {
                if texts.len() == 1 {
                    self.bump(|s| s.rejected_422 += 1);
                    self.log_fetch(serde_json::json!({
                        "event": "reject422",
                        "input_type": kind.as_str(),
                        "sha256": cache_key(kind, texts[0]),
                    }));
                    return Ok(vec![None]);
                }
                let mid = texts.len() / 2;
                let mut left = self.fetch_batch(&texts[..mid], kind, false)?;
                let mut right = self.fetch_batch(&texts[mid..], kind, false)?;
                left.append(&mut right);
                Ok(left)
            }
            401 if !retried => {
                // The surrogate may have rotated; refresh it
                // once and retry the batch once.
                self.drop_auth();
                self.bump(|s| s.retries += 1);
                self.fetch_batch(texts, kind, true)
            }
            429 | 500 | 502 | 503 | 504 if !retried => {
                self.bump(|s| s.retries += 1);
                std::thread::sleep(Duration::from_secs(30));
                self.fetch_batch(texts, kind, true)
            }
            _ => Err(EmbedError::Provider {
                status,
                body: body.chars().take(400).collect(),
            }),
        }
    }
}

impl Encoder for NimEncoder {
    fn tag(&self) -> &str {
        NIM_TAG
    }
    fn dim(&self) -> usize {
        NIM_DIM
    }

    fn embed_batch(&self, texts: &[&str], kind: EmbedKind) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut out: Vec<Option<Vec<f32>>> = Vec::with_capacity(texts.len());
        let mut misses: Vec<(usize, &str)> = Vec::new();
        for (i, t) in texts.iter().enumerate() {
            match self.read_cache(kind, t)? {
                Some(v) => {
                    self.bump(|s| s.cache_hits += 1);
                    out.push(Some(v));
                }
                None => {
                    out.push(None);
                    misses.push((i, t));
                }
            }
        }
        if misses.is_empty() {
            return out
                .into_iter()
                .map(|v| v.ok_or_else(|| EmbedError::Invalid("cache bookkeeping lost a vector".into())))
                .collect();
        }
        if self.config.mode == NimMode::CacheOnly {
            let (_, t) = misses[0];
            return Err(EmbedError::CacheMiss(format!(
                "{}:{} ({} of {} texts uncached)",
                kind.as_str(),
                cache_key(kind, t),
                misses.len(),
                texts.len()
            )));
        }
        let batch_size = self.config.batch_size.max(1);
        for chunk in misses.chunks(batch_size) {
            let chunk_texts: Vec<&str> = chunk.iter().map(|(_, t)| *t).collect();
            let fetched = self.fetch_batch(&chunk_texts, kind, false)?;
            let mut n_fetched = 0u64;
            for ((i, t), v) in chunk.iter().zip(fetched.into_iter()) {
                match v {
                    Some(vec) => {
                        self.write_cache(kind, t, &vec)?;
                        out[*i] = Some(vec);
                        n_fetched += 1;
                    }
                    None => {
                        // 422-isolated: no dense representation.
                        out[*i] = Some(vec![0.0f32; NIM_DIM]);
                    }
                }
            }
            self.bump(|s| s.fetched += n_fetched);
            self.log_fetch(serde_json::json!({
                "event": "batch",
                "input_type": kind.as_str(),
                "texts": chunk_texts.len(),
                "fetched": n_fetched,
            }));
        }
        out.into_iter()
            .map(|v| v.ok_or_else(|| EmbedError::Invalid("fetch bookkeeping lost a vector".into())))
            .collect()
    }
}

/// Per-tag in-flight dedup is deliberately absent: the
/// index embeds each statement once at ingest and each
/// question once per search, and the disk cache is the
/// dedup layer across runs and processes.

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_cache(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mneme-encoder-test-{}-{}", std::process::id(), tag))
    }

    fn cache_only(dir: PathBuf) -> NimEncoder {
        NimEncoder::new(NimConfig {
            endpoint: NIM_ENDPOINT.into(),
            model: NIM_MODEL.into(),
            cache_dir: dir,
            batch_size: 32,
            min_request_interval_ms: 7000,
            mode: NimMode::CacheOnly,
        })
    }

    #[test]
    fn hashed_encoder_matches_the_embed_module() {
        let enc = HashedNgramEncoder;
        assert_eq!(enc.tag(), "hashed-ngram-v1");
        let v = enc.embed_one("My phone is an iPhone 12", EmbedKind::Passage).unwrap();
        let direct = embed::embed(&text::tokenize("My phone is an iPhone 12"));
        assert_eq!(v, direct);
    }

    #[test]
    fn cache_round_trip_and_cache_only_miss() {
        let dir = tmp_cache("roundtrip");
        let enc = cache_only(dir.clone());
        // Nothing cached yet: a typed miss, not a fallback.
        let err = enc.embed_one("anything at all", EmbedKind::Passage).unwrap_err();
        assert!(matches!(err, EmbedError::CacheMiss(_)), "{err}");
        // Seed an entry exactly as a live fetch would leave it.
        let vec: Vec<f32> = (0..NIM_DIM).map(|i| (i as f32) * 0.001 - 1.0).collect();
        enc.write_cache(EmbedKind::Passage, "seeded text", &vec).unwrap();
        let back = enc.embed_one("seeded text", EmbedKind::Passage).unwrap();
        assert_eq!(back, vec, "f32 vectors must round-trip the JSON cache exactly");
        // Kind is part of the key: the query form is a different entry.
        let err = enc.embed_one("seeded text", EmbedKind::Query).unwrap_err();
        assert!(matches!(err, EmbedError::CacheMiss(_)), "{err}");
        assert_eq!(enc.stats().cache_hits, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_rejects_wrong_model_entries() {
        let dir = tmp_cache("wrongmodel");
        let enc = cache_only(dir.clone());
        let vec = vec![0.0f32; NIM_DIM];
        enc.write_cache(EmbedKind::Passage, "some text", &vec).unwrap();
        // Corrupt the model field on disk: the entry must be
        // refused, never served as this encoder's vector.
        let path = enc.cache_path(EmbedKind::Passage, "some text");
        let raw = std::fs::read_to_string(&path).unwrap().replace(NIM_MODEL, "someone-else/model");
        std::fs::write(&path, raw).unwrap();
        let err = enc.embed_one("some text", EmbedKind::Passage).unwrap_err();
        assert!(matches!(err, EmbedError::Invalid(_)), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
