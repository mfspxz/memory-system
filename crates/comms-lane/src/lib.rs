//! comms-lane — the lane layer, and the translation of Zack's
//! lane concept into the comms stack.
//!
//! RNS itself is completely priority-agnostic: no QoS, no lanes.
//! Lanes therefore live here, at the sender, as **caller-supplied
//! data** — a [`LaneClass`] is a name plus numbers (priority,
//! pacing, batching, jitter, aging/promotion, retry), and
//! classification rules are data too. This crate ships **no
//! thresholds and no lane names** (acceptance 6 greps the source
//! to prove it). Zack's March-2026 table — his priorities, his
//! trust thresholds, his deadline rules — ships as a preset
//! config file (`presets/zack-2026-03.json`) that a caller may
//! load; it is data, byte-faithful to his `priority_queue.py`,
//! not code.
//!
//! Both of Zack's lane meanings are carried: priority-of-work
//! (Mar-2026 code: trust + deadline classification) and
//! settlement-speed-of-receipts (Oct-2026 thesis: `claimed` →
//! fast gossip, `established` → slow anchor, `authorized` →
//! governance) — classification inputs include both, and the
//! receipt state is just another rule field.
//!
//! On the wire, each lane class maps to its own destination —
//! `lucidota.<organelle>.lane_<class>` — following Zack's
//! gateway convention. Lane separation is therefore
//! per-destination encrypted and independently announced: a
//! shadow-class destination can be paced and delayed without
//! touching the fast class's link.
//!
//! Store-and-forward (RFC-013's MeshStoreAndForwardQueue):
//! outbound items for unreachable destinations persist in an
//! append-only queue inside the memory system's own store.
//! Nothing is ever deleted: a delivered item is superseded by
//! its delivery record in the same append-only log, exactly as
//! the standing no-delete boundary requires.

use comms_receipt_bridge::{CommsEvent, ReceiptBridge};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Pacing: a token bucket. Capacity and refill are the caller's
/// smoothing numbers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBucket {
    pub capacity: u64,
    pub refill_per_sec: u64,
}

/// Retry behaviour: max attempts, how far an item's priority
/// worsens per failure, and the base backoff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max_retries: u32,
    pub deprioritise_step: i64,
    pub backoff_ms: u64,
}

/// One lane class — pure data. `name` is the caller's word;
/// every behavioural number is supplied, none is compiled in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaneClass {
    pub name: String,
    /// Sort weight; lower serves first.
    pub priority: i64,
    pub max_in_flight: u64,
    /// Pacing — the smoothing knob.
    pub rate: Option<TokenBucket>,
    /// Smoothing: an item becomes eligible this long after
    /// enqueue, so small sends coalesce into batches.
    pub batch_window_ms: Option<u64>,
    /// Smoothing: deterministic per-item delay bound, used for
    /// retry backoff spread and artificial class delay.
    pub jitter_ms: Option<u64>,
    /// Aging: a waiting item is promoted one class step per
    /// interval, so slow traffic never starves forever.
    pub promote_after_ms: Option<u64>,
    pub retry: RetryPolicy,
}

/// Per-message classification inputs — all caller-supplied.
/// Trust is carried in milli-units (0–1000) so configs stay
/// integer-exact.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageMeta {
    pub trust_milli: Option<i64>,
    /// Milliseconds from enqueue until the item's deadline.
    pub deadline_within_ms: Option<u64>,
    /// Receipt settlement state: claimed / established / authorized.
    pub receipt_state: Option<String>,
    /// LOCAL / FEDERATED / MESH — a property of the relationship.
    pub privacy_tier: Option<String>,
    /// A trust-scorer verdict, carried as the caller's word.
    pub verdict: Option<String>,
}

/// One classification rule: first match wins. Every field is a
/// matcher; `None` matches anything.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifyRule {
    pub verdict: Option<String>,
    pub receipt_state: Option<String>,
    pub trust_min_milli: Option<i64>,
    pub trust_max_milli: Option<i64>,
    /// Matches when the item's deadline is within this many ms.
    pub deadline_within_ms: Option<u64>,
    pub lane: String,
}

impl ClassifyRule {
    fn matches(&self, meta: &MessageMeta) -> bool {
        if let Some(v) = &self.verdict {
            if meta.verdict.as_ref() != Some(v) {
                return false;
            }
        }
        if let Some(r) = &self.receipt_state {
            if meta.receipt_state.as_ref() != Some(r) {
                return false;
            }
        }
        if let Some(min) = self.trust_min_milli {
            if meta.trust_milli.map(|t| t < min).unwrap_or(true) {
                return false;
            }
        }
        if let Some(max) = self.trust_max_milli {
            if meta.trust_milli.map(|t| t > max).unwrap_or(true) {
                return false;
            }
        }
        if let Some(d) = self.deadline_within_ms {
            if meta.deadline_within_ms.map(|x| x > d).unwrap_or(true) {
                return false;
            }
        }
        true
    }
}

/// The full lane configuration: classes + rules + fallback.
/// Loaded from JSON (a preset file or the caller's own), never
/// compiled in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaneConfig {
    pub classes: Vec<LaneClass>,
    pub rules: Vec<ClassifyRule>,
    pub fallback_lane: String,
}

impl LaneConfig {
    pub fn from_json(text: &str) -> std::result::Result<Self, String> {
        let cfg: LaneConfig =
            serde_json::from_str(text).map_err(|e| format!("lane config: {e}"))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.classes.is_empty() {
            return Err("lane config: no classes".into());
        }
        let names: Vec<&str> = self.classes.iter().map(|c| c.name.as_str()).collect();
        if !names.contains(&self.fallback_lane.as_str()) {
            return Err(format!(
                "lane config: fallback {:?} is not a class",
                self.fallback_lane
            ));
        }
        for r in &self.rules {
            if !names.contains(&r.lane.as_str()) {
                return Err(format!("lane config: rule names unknown class {:?}", r.lane));
            }
        }
        Ok(())
    }

    pub fn class(&self, name: &str) -> Option<&LaneClass> {
        self.classes.iter().find(|c| c.name == name)
    }

    /// Classes ordered best-first (lowest priority value first).
    pub fn classes_by_priority(&self) -> Vec<&LaneClass> {
        let mut v: Vec<&LaneClass> = self.classes.iter().collect();
        v.sort_by_key(|c| c.priority);
        v
    }

    /// Classify one message: first matching rule, else fallback.
    pub fn classify(&self, meta: &MessageMeta) -> String {
        for r in &self.rules {
            if r.matches(meta) {
                return r.lane.clone();
            }
        }
        self.fallback_lane.clone()
    }
}

/// The destination name for one organelle's lane class, in
/// Zack's gateway convention: app `lucidota`, aspects
/// `<organelle>` and `lane_<class>`.
pub fn lane_destination_name(organelle: &str, class_name: &str) -> String {
    let slug: String = class_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("lucidota.{organelle}.lane_{slug}")
}

/// Deterministic per-item jitter: a hash-derived value in
/// `0..=bound`, so retries de-synchronise without a clock or an
/// RNG — and tests are reproducible.
fn jitter_for(id: &str, bound: u64) -> u64 {
    if bound == 0 {
        return 0;
    }
    let h = Sha256::digest(id.as_bytes());
    let v = u64::from_be_bytes(h[..8].try_into().unwrap());
    v % (bound + 1)
}

/// One queued item. Ids are content hashes (sha256), never a
/// process-salted hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedItem {
    pub id: String,
    pub organelle: String,
    pub destination_name: String,
    pub lane: String,
    /// Payload, hex-encoded.
    pub payload_hex: String,
    pub meta: MessageMeta,
    pub enqueued_ms: u64,
    /// Monotonic enqueue sequence: the stable FIFO tiebreak
    /// inside a lane, immune to release/requeue reordering.
    #[serde(default)]
    pub seq: u64,
    pub retries: u32,
    pub priority_offset: i64,
    pub eligible_after_ms: u64,
    pub promoted_steps: u32,
}

impl QueuedItem {
    pub fn payload(&self) -> Vec<u8> {
        hex::decode(&self.payload_hex).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaneEvent {
    Promoted { id: String, lane: String, steps: u32 },
    Requeued { id: String, retries: u32 },
    Discarded { id: String },
}

/// The scheduler: per-class queues with pacing, batching,
/// jitter, aging, and retry — all driven by the config's numbers
/// and a caller-supplied clock.
pub struct Scheduler {
    config: LaneConfig,
    queued: Vec<QueuedItem>,
    in_flight: HashMap<String, QueuedItem>,
    discarded: Vec<QueuedItem>,
    buckets: HashMap<String, (f64, u64)>, // (tokens, last_refill_ms)
    events: Vec<LaneEvent>,
    next_seq: u64,
}

impl Scheduler {
    pub fn new(config: LaneConfig) -> Self {
        Scheduler {
            config,
            queued: Vec::new(),
            in_flight: HashMap::new(),
            discarded: Vec::new(),
            buckets: HashMap::new(),
            events: Vec::new(),
            next_seq: 0,
        }
    }

    pub fn config(&self) -> &LaneConfig {
        &self.config
    }

    /// Classify + enqueue. Returns the item (its lane is the
    /// classification result).
    pub fn enqueue(
        &mut self,
        organelle: &str,
        payload: &[u8],
        meta: MessageMeta,
        now_ms: u64,
    ) -> QueuedItem {
        let lane = self.config.classify(&meta);
        let class = self.config.class(&lane).expect("validated class").clone();
        let mut hasher = Sha256::new();
        hasher.update(organelle.as_bytes());
        hasher.update(payload);
        hasher.update(now_ms.to_be_bytes());
        hasher.update((self.queued.len() + self.in_flight.len()).to_be_bytes());
        let id = hex::encode(hasher.finalize());
        let mut eligible = now_ms;
        if let Some(w) = class.batch_window_ms {
            eligible = eligible.saturating_add(w);
        }
        if let Some(j) = class.jitter_ms {
            eligible = eligible.saturating_add(jitter_for(&id, j));
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        let item = QueuedItem {
            id,
            organelle: organelle.to_string(),
            destination_name: lane_destination_name(organelle, &lane),
            lane,
            payload_hex: hex::encode(payload),
            meta,
            enqueued_ms: now_ms,
            seq,
            retries: 0,
            priority_offset: 0,
            eligible_after_ms: eligible,
            promoted_steps: 0,
        };
        self.queued.push(item.clone());
        item
    }

    /// Reinsert a loaded item (store-and-forward replay).
    pub fn restore(&mut self, item: QueuedItem) {
        if item.seq >= self.next_seq {
            self.next_seq = item.seq + 1;
        }
        if !self.queued.iter().any(|q| q.id == item.id)
            && !self.in_flight.contains_key(&item.id)
            && !self.discarded.iter().any(|d| d.id == item.id)
        {
            self.queued.push(item);
        }
    }

    pub fn restore_discarded(&mut self, item: QueuedItem) {
        if !self.discarded.iter().any(|d| d.id == item.id) {
            self.discarded.push(item);
        }
    }

    /// The class an item is effectively served as, after aging:
    /// one step up the priority order per full promote interval
    /// waited. Returns (effective priority, effective lane name).
    fn effective(&self, item: &QueuedItem, now_ms: u64) -> (i64, String) {
        let class = self.config.class(&item.lane).expect("validated class");
        let base = class.priority + item.priority_offset;
        if let Some(promote_after) = class.promote_after_ms {
            if promote_after > 0 {
                // Computed from elapsed time directly — never
                // from the promoted_steps bookkeeping, which the
                // dispatch loop updates for event purposes before
                // ordering is decided.
                let waited = now_ms.saturating_sub(item.enqueued_ms);
                let steps = (waited / promote_after) as u32;
                if steps > 0 {
                    let ordered = self.config.classes_by_priority();
                    let pos = ordered
                        .iter()
                        .position(|c| c.name == item.lane)
                        .unwrap_or(ordered.len() - 1);
                    let new_pos = pos.saturating_sub(steps as usize);
                    let target = ordered[new_pos];
                    if target.name != item.lane {
                        return (target.priority + item.priority_offset, target.name.clone());
                    }
                }
            }
        }
        (base, item.lane.clone())
    }

    fn refill_bucket(&mut self, class: &LaneClass, now_ms: u64) {
        if let Some(rate) = &class.rate {
            let entry = self
                .buckets
                .entry(class.name.clone())
                .or_insert((rate.capacity as f64, now_ms));
            let dt = now_ms.saturating_sub(entry.1) as f64 / 1000.0;
            entry.0 = (entry.0 + dt * rate.refill_per_sec as f64).min(rate.capacity as f64);
            entry.1 = now_ms;
        }
    }

    /// Dispatch the next batch: eligible items in
    /// (effective priority, enqueue time) order, honouring each
    /// class's in-flight cap and pacing bucket. Dispatched items
    /// move to in-flight until `complete` or `fail`.
    pub fn dispatch(&mut self, now_ms: u64) -> Vec<QueuedItem> {
        // Aging first: record promotions.
        let mut promotions = Vec::new();
        for item in self.queued.iter_mut() {
            let class = self.config.class(&item.lane).expect("validated class").clone();
            if let Some(promote_after) = class.promote_after_ms {
                if promote_after > 0 {
                    let waited = now_ms.saturating_sub(item.enqueued_ms);
                    let steps = (waited / promote_after) as u32;
                    if steps > item.promoted_steps {
                        item.promoted_steps = steps;
                        promotions.push(LaneEvent::Promoted {
                            id: item.id.clone(),
                            lane: item.lane.clone(),
                            steps,
                        });
                    }
                }
            }
        }
        self.events.extend(promotions);

        for class in self.config.classes.clone() {
            self.refill_bucket(&class, now_ms);
        }

        let mut candidates: Vec<(i64, u64, u64, usize)> = Vec::new();
        for (idx, item) in self.queued.iter().enumerate() {
            if item.eligible_after_ms > now_ms {
                continue;
            }
            let (eff, _) = self.effective(item, now_ms);
            candidates.push((eff, item.enqueued_ms, item.seq, idx));
        }
        candidates.sort();

        // Taken items carry their candidate rank so the returned
        // batch is in serve order (effective priority, then FIFO),
        // not in storage order.
        let mut taken: Vec<(usize, usize)> = Vec::new();
        let mut in_flight_counts: HashMap<String, u64> = HashMap::new();
        for item in self.in_flight.values() {
            *in_flight_counts.entry(item.lane.clone()).or_insert(0) += 1;
        }
        for (rank, (_, _, _, idx)) in candidates.iter().enumerate() {
            let idx = *idx;
            let item = &self.queued[idx];
            let class = self.config.class(&item.lane).expect("validated class").clone();
            let count = in_flight_counts.get(&item.lane).copied().unwrap_or(0);
            if count >= class.max_in_flight {
                continue;
            }
            if class.rate.is_some() {
                let tokens = self.buckets.get(&class.name).map(|b| b.0).unwrap_or(0.0);
                if tokens < 1.0 {
                    continue;
                }
                self.buckets.get_mut(&class.name).unwrap().0 -= 1.0;
            }
            *in_flight_counts.entry(item.lane.clone()).or_insert(0) += 1;
            taken.push((rank, idx));
        }

        let mut by_idx: Vec<(usize, usize)> = taken.clone();
        by_idx.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        let mut removed: Vec<(usize, QueuedItem)> = Vec::new();
        for (rank, idx) in by_idx {
            let item = self.queued.remove(idx);
            self.in_flight.insert(item.id.clone(), item.clone());
            removed.push((rank, item));
        }
        removed.sort_by_key(|(rank, _)| *rank);
        removed.into_iter().map(|(_, item)| item).collect()
    }

    /// Return a dispatched item to its queue untouched (the
    /// caller took more than it can send this round). No retry
    /// penalty, no event: nothing happened to the item.
    pub fn release(&mut self, id: &str) -> Option<QueuedItem> {
        let item = self.in_flight.remove(id)?;
        self.queued.push(item.clone());
        Some(item)
    }

    /// Mark a dispatched item delivered. Gone from the queues —
    /// in the store-and-forward layer its delivery is recorded
    /// as a superseding log entry, never a deletion.
    pub fn complete(&mut self, id: &str) -> Option<QueuedItem> {
        self.in_flight.remove(id)
    }

    /// Fail a dispatched item: requeue deprioritised with
    /// backoff + jitter, or — past the retry policy's max —
    /// move it to the retained discarded list.
    pub fn fail(&mut self, id: &str, now_ms: u64) -> Option<QueuedItem> {
        let mut item = self.in_flight.remove(id)?;
        let class = self.config.class(&item.lane).expect("validated class").clone();
        item.retries += 1;
        if item.retries > class.retry.max_retries {
            self.discarded.push(item.clone());
            self.events.push(LaneEvent::Discarded { id: item.id.clone() });
            return Some(item);
        }
        item.priority_offset = item
            .priority_offset
            .saturating_add(class.retry.deprioritise_step);
        let mut eligible = now_ms.saturating_add(class.retry.backoff_ms);
        if let Some(j) = class.jitter_ms {
            eligible = eligible.saturating_add(jitter_for(&item.id, j));
        }
        item.eligible_after_ms = eligible;
        self.events.push(LaneEvent::Requeued {
            id: item.id.clone(),
            retries: item.retries,
        });
        self.queued.push(item.clone());
        Some(item)
    }

    pub fn queued_len(&self) -> usize {
        self.queued.len()
    }

    pub fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }

    pub fn discarded(&self) -> &[QueuedItem] {
        &self.discarded
    }

    pub fn take_events(&mut self) -> Vec<LaneEvent> {
        std::mem::take(&mut self.events)
    }
}

#[derive(Debug)]
pub enum LaneError {
    Io(std::io::Error),
    BadLog(String),
    Bridge(comms_receipt_bridge::BridgeError),
}

impl std::fmt::Display for LaneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaneError::Io(e) => write!(f, "io: {e}"),
            LaneError::BadLog(m) => write!(f, "queue log: {m}"),
            LaneError::Bridge(e) => write!(f, "receipt bridge: {e}"),
        }
    }
}
impl std::error::Error for LaneError {}
impl From<std::io::Error> for LaneError {
    fn from(e: std::io::Error) -> Self {
        LaneError::Io(e)
    }
}
impl From<comms_receipt_bridge::BridgeError> for LaneError {
    fn from(e: comms_receipt_bridge::BridgeError) -> Self {
        LaneError::Bridge(e)
    }
}

pub type Result<T> = std::result::Result<T, LaneError>;

/// Store-and-forward: a [`Scheduler`] persisted as an
/// append-only log (`queue.jsonl`) in the memory system's own
/// store, with every transition receipted through the
/// [`ReceiptBridge`] when one is attached. Replay on open
/// rebuilds the queues; delivered and discarded items stay in
/// the log forever, superseded by their outcome records.
pub struct StoreAndForward {
    scheduler: Scheduler,
    path: PathBuf,
    bridge: Option<ReceiptBridge>,
}

#[derive(Serialize, Deserialize)]
struct LogLine {
    op: String,
    #[serde(default)]
    item: Option<QueuedItem>,
    #[serde(default)]
    id: Option<String>,
}

impl StoreAndForward {
    /// Open (or create) the queue in `dir`, replaying the log.
    pub fn open(dir: &Path, config: LaneConfig, bridge: Option<ReceiptBridge>) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("queue.jsonl");
        let mut sf = StoreAndForward {
            scheduler: Scheduler::new(config),
            path,
            bridge,
        };
        if sf.path.exists() {
            let text = std::fs::read_to_string(&sf.path)?;
            let mut queued: HashMap<String, QueuedItem> = HashMap::new();
            let mut order: Vec<String> = Vec::new();
            let mut delivered: Vec<String> = Vec::new();
            let mut discarded: Vec<String> = Vec::new();
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                let entry: LogLine = serde_json::from_str(line)
                    .map_err(|e| LaneError::BadLog(format!("unparseable line: {e}")))?;
                match entry.op.as_str() {
                    "queued" | "requeued" => {
                        if let Some(item) = entry.item {
                            if !queued.contains_key(&item.id) {
                                order.push(item.id.clone());
                            }
                            queued.insert(item.id.clone(), item);
                        }
                    }
                    "delivered" => {
                        if let Some(id) = entry.id {
                            delivered.push(id);
                        }
                    }
                    "discarded" => {
                        if let Some(id) = entry.id {
                            discarded.push(id);
                        }
                    }
                    _ => {}
                }
            }
            for id in &order {
                if delivered.contains(id) {
                    continue;
                }
                if let Some(item) = queued.get(id).cloned() {
                    if discarded.contains(id) {
                        sf.scheduler.restore_discarded(item);
                    } else {
                        sf.scheduler.restore(item);
                    }
                }
            }
        }
        Ok(sf)
    }

    fn append(&self, op: &str, item: Option<&QueuedItem>, id: Option<&str>) -> Result<()> {
        use std::io::Write;
        let line = LogLine {
            op: op.to_string(),
            item: item.cloned(),
            id: id.map(|s| s.to_string()),
        };
        let text = serde_json::to_string(&line).map_err(|e| LaneError::BadLog(e.to_string()))?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(f, "{text}")?;
        Ok(())
    }

    fn receipt(
        &mut self,
        event: CommsEvent,
        status: &str,
        item: &QueuedItem,
        ts: &str,
    ) -> Result<()> {
        if let Some(bridge) = self.bridge.as_mut() {
            let mut payload = Map::new();
            payload.insert("lane".into(), Value::String(item.lane.clone()));
            payload.insert(
                "destination".into(),
                Value::String(item.destination_name.clone()),
            );
            payload.insert(
                "payload_sha256".into(),
                Value::String(hex::encode(Sha256::digest(item.payload()))),
            );
            bridge.emit(event, status, &item.id, payload, ts)?;
        }
        Ok(())
    }

    pub fn enqueue(
        &mut self,
        organelle: &str,
        payload: &[u8],
        meta: MessageMeta,
        now_ms: u64,
        ts: &str,
    ) -> Result<QueuedItem> {
        let item = self.scheduler.enqueue(organelle, payload, meta, now_ms);
        self.append("queued", Some(&item), None)?;
        // A send settles first as a claim (thesis mapping).
        self.receipt(CommsEvent::Sent, "claimed", &item, ts)?;
        Ok(item)
    }

    pub fn dispatch(&mut self, now_ms: u64) -> Vec<QueuedItem> {
        self.scheduler.dispatch(now_ms)
    }

    /// Record delivery: supersede the queued entry with a
    /// delivery record in the log + an `established` receipt.
    pub fn complete(&mut self, id: &str, ts: &str) -> Result<Option<QueuedItem>> {
        let item = self.scheduler.complete(id);
        if let Some(item) = &item {
            self.append("delivered", None, Some(id))?;
            self.receipt(CommsEvent::Delivered, "established", item, ts)?;
        }
        Ok(item)
    }

    pub fn fail(&mut self, id: &str, now_ms: u64, ts: &str) -> Result<Option<QueuedItem>> {
        let before = self.scheduler.discarded().len();
        let item = self.scheduler.fail(id, now_ms);
        if let Some(item) = &item {
            if self.scheduler.discarded().len() > before {
                self.append("discarded", None, Some(id))?;
                self.receipt(CommsEvent::Discarded, "authorized", item, ts)?;
            } else {
                self.append("requeued", Some(item), None)?;
                self.receipt(CommsEvent::Requeued, "claimed", item, ts)?;
            }
        }
        Ok(item)
    }

    pub fn scheduler(&self) -> &Scheduler {
        &self.scheduler
    }

    pub fn bridge_count(&self) -> Option<usize> {
        self.bridge.as_ref().map(|b| b.count())
    }
}
