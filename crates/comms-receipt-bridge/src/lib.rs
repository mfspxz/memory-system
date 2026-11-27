//! comms-receipt-bridge — comms events into the caller's receipt
//! chain, in the estate's one envelope: `lucidota-receipt/1`.
//!
//! There is no second envelope (idea-register rule). Construction
//! is `mneme_spine::receipt` — the same sorted-canonical JSON,
//! payload hash, HS256 sig, seal, and prev_hash chain the rest of
//! the estate verifies with. The bridge owns an append-only
//! `receipts.jsonl` inside a caller-chosen directory (the memory
//! system's own store); on open it verifies the existing chain
//! before appending anything, and fails closed on a break.
//!
//! Receipt states follow the Oct-2026 THESIS mapping, chosen by
//! the caller per event: `claimed` for sends (fast settlement),
//! `established` for deliveries (anchored truth), `authorized`
//! for governance acts (promotions, discards). The bridge does
//! not invent the mapping — it takes the status as data.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub use mneme_spine::receipt::{verify_chain_with, verify_with, GENESIS, STATUSES};

#[derive(Debug)]
pub enum BridgeError {
    Chain(String),
    Io(std::io::Error),
    BadStatus(String),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::Chain(m) => write!(f, "receipt chain: {m}"),
            BridgeError::Io(e) => write!(f, "io: {e}"),
            BridgeError::BadStatus(s) => write!(f, "status must be one of {STATUSES:?}, got {s:?}"),
        }
    }
}
impl std::error::Error for BridgeError {}
impl From<std::io::Error> for BridgeError {
    fn from(e: std::io::Error) -> Self {
        BridgeError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, BridgeError>;

/// The comms event kinds the bridge receipts. Payloads carry the
/// specifics (ids, hashes, lane names — all caller data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommsEvent {
    Sent,
    Delivered,
    TornDown,
    Promoted,
    Requeued,
    Discarded,
    LinkEstablished,
    AnnounceLearned,
}

impl CommsEvent {
    pub fn kind(&self) -> &'static str {
        match self {
            CommsEvent::Sent => "comms_sent",
            CommsEvent::Delivered => "comms_delivered",
            CommsEvent::TornDown => "comms_torn_down",
            CommsEvent::Promoted => "comms_promoted",
            CommsEvent::Requeued => "comms_requeued",
            CommsEvent::Discarded => "comms_discarded",
            CommsEvent::LinkEstablished => "comms_link_established",
            CommsEvent::AnnounceLearned => "comms_announce_learned",
        }
    }
}

pub struct ReceiptBridge {
    path: PathBuf,
    key: Vec<u8>,
    actor: String,
    prev_hash: String,
    count: usize,
}

impl ReceiptBridge {
    /// Open (or create) the chain at `dir/receipts.jsonl`. Any
    /// existing chain is verified first; a broken chain is a hard
    /// error, never a silent restart.
    pub fn open(dir: &Path, key: &[u8], actor: &str) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("receipts.jsonl");
        let mut prev_hash = GENESIS.to_string();
        let mut count = 0usize;
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            let mut envs = Vec::new();
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(line)
                    .map_err(|e| BridgeError::Chain(format!("unparseable receipt line: {e}")))?;
                let obj = v
                    .as_object()
                    .ok_or_else(|| BridgeError::Chain("receipt line is not an object".into()))?
                    .clone();
                envs.push(obj);
            }
            if !envs.is_empty() {
                verify_chain_with(key, &envs).map_err(BridgeError::Chain)?;
                prev_hash = envs[envs.len() - 1]
                    .get("seal")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| BridgeError::Chain("last envelope has no seal".into()))?
                    .to_string();
                count = envs.len();
            }
        }
        Ok(ReceiptBridge {
            path,
            key: key.to_vec(),
            actor: actor.to_string(),
            prev_hash,
            count,
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn head_seal(&self) -> &str {
        &self.prev_hash
    }

    /// Append one envelope for a comms event. `subject_id` names
    /// what the event is about (message id, link id, destination —
    /// caller data); `payload` carries the event specifics and
    /// must be integer-only JSON (the envelope canon rejects
    /// floats). `ts` is the caller's ISO timestamp.
    pub fn emit(
        &mut self,
        event: CommsEvent,
        status: &str,
        subject_id: &str,
        mut payload: Map<String, Value>,
        ts: &str,
    ) -> Result<Map<String, Value>> {
        if !STATUSES.contains(&status) {
            return Err(BridgeError::BadStatus(status.to_string()));
        }
        payload.insert("event".into(), Value::String(event.kind().into()));
        payload.insert("subject".into(), Value::String(subject_id.into()));
        let claim_id = format!("{}:{}", event.kind(), subject_id);
        let env = mneme_spine::receipt::wrap_with(
            &self.key,
            &self.actor,
            &claim_id,
            status,
            payload,
            &self.prev_hash,
            ts,
        )
        .map_err(BridgeError::Chain)?;
        let line = serde_json::to_string(&Value::Object(env.clone()))
            .map_err(|e| BridgeError::Chain(e.to_string()))?;
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(f, "{line}")?;
        self.prev_hash = env
            .get("seal")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        self.count += 1;
        Ok(env)
    }

    /// Verify the on-disk chain end to end.
    pub fn verify_on_disk(&self) -> Result<usize> {
        let text = std::fs::read_to_string(&self.path)?;
        let mut envs = Vec::new();
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(line)
                .map_err(|e| BridgeError::Chain(format!("unparseable receipt line: {e}")))?;
            envs.push(
                v.as_object()
                    .ok_or_else(|| BridgeError::Chain("receipt line is not an object".into()))?
                    .clone(),
            );
        }
        verify_chain_with(&self.key, &envs).map_err(BridgeError::Chain)?;
        Ok(envs.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_appends_and_verifies_across_reopen() {
        let dir = std::env::temp_dir().join(format!("comms-bridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = b"test-key";
        let mut b = ReceiptBridge::open(&dir, key, "comms-lane").unwrap();
        let mut p = Map::new();
        p.insert("lane".into(), Value::String("fast".into()));
        b.emit(CommsEvent::Sent, "claimed", "msg-1", p, "2026-11-23T00:00:00Z")
            .unwrap();
        let mut p2 = Map::new();
        p2.insert("lane".into(), Value::String("fast".into()));
        b.emit(CommsEvent::Delivered, "established", "msg-1", p2, "2026-11-23T00:00:01Z")
            .unwrap();
        assert_eq!(b.count(), 2);
        drop(b);
        let b2 = ReceiptBridge::open(&dir, key, "comms-lane").unwrap();
        assert_eq!(b2.count(), 2);
        assert_eq!(b2.verify_on_disk().unwrap(), 2);
        // Wrong key fails closed.
        assert!(ReceiptBridge::open(&dir, b"other-key", "comms-lane").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
