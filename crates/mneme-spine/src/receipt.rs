//! Receipt envelopes: the `lucidota-receipt/1` shape, implemented
//! exactly as the estate reference defines it —
//! `~/workspace/proof-ledger/rs/src/envelope.rs` + `canon.rs`.
//!
//! The `pl` crate is a library, but depending on it would pull
//! the whole proof-ledger binary graph (clap, ed25519, blake3,
//! chacha20poly1305, criterion…) into every memory consumer, so
//! the envelope construction is re-implemented here from the
//! reference source, byte-for-byte in construction:
//!
//! * canonical JSON = explicitly key-sorted, compact, floats
//!   rejected, integers within i64 (pl `canon::canonical`);
//! * `payload_hash` = sha256 of canonical payload;
//! * `sig` = `"HS256:<hex>"`, HMAC-SHA256 (RFC 2104 over the
//!   audited `sha2` primitive) of the canonical envelope minus
//!   `seal` and minus `sig`;
//! * `seal` = sha256 of the canonical envelope minus `seal`
//!   (covers the sig, binding it into the chain);
//! * `prev_hash` chains each envelope to the previous seal,
//!   or `"GENESIS"` for the first.
//!
//! Keys are injected by the caller (the estate authority key
//! lives in the locked key file under secret freeze; this crate
//! never reads it on its own). Verification is key-injectable
//! the same way the reference's `verify_with` /
//! `verify_chain_with` are.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const ENV_VERSION: &str = "lucidota-receipt/1";
pub const GENESIS: &str = "GENESIS";
pub const STATUSES: [&str; 3] = ["claimed", "established", "authorized"];
pub const SIG_ALG: &str = "HS256";

/// Payload `kind` of a chain-head witness envelope (WO-FIX-2).
/// A witness is an ordinary `lucidota-receipt/1` envelope —
/// same shape, same key, same seal construction — whose
/// payload commits to the height and head seal of a receipt
/// chain at a point in time. Witness envelopes live in their
/// own append-only file (`head-witness.jsonl`) and chain
/// among themselves via `prev_hash`; they are never part of
/// the chain they witness, because a commitment inside the
/// chain would be dropped by the same tail truncation it
/// exists to detect (M17 attack #12).
pub const WITNESS_KIND: &str = "chain_head_witness";

/// Payload `kind` of a raw-reconciliation receipt (WO-FIX-5).
/// A reconcile receipt is an ordinary `lucidota-receipt/1`
/// envelope in the spine's own receipt chain whose payload
/// records one deterministic reconciliation outcome: how
/// many raw records the store holds, how many of them a
/// `raw_stored` receipt commits, and the ids of the rest —
/// the UNRECONCILED records left by the put-before-receipt
/// crash window (M17 attack #13). It lives inside the chain
/// (unlike the head witness) because it is a state-transition
/// record, not a completeness commitment over the chain:
/// the transition it records is the store observing — and
/// naming — its own unreceipted holdings on open.
pub const RECONCILE_KIND: &str = "raw_reconcile";

/// The payload of a raw-reconciliation receipt: the raw
/// layer's size, the number of records committed by a
/// `raw_stored` receipt, and the sorted ids of the held
/// records no receipt commits.
pub fn reconcile_payload(
    raw_records: i64,
    receipted_records: i64,
    unreconciled: &[String],
) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert("kind".into(), Value::String(RECONCILE_KIND.into()));
    payload.insert("raw_records".into(), Value::from(raw_records));
    payload.insert(
        "receipted_records".into(),
        Value::from(receipted_records),
    );
    payload.insert(
        "unreconciled".into(),
        Value::Array(
            unreconciled
                .iter()
                .map(|id| Value::String(id.clone()))
                .collect(),
        ),
    );
    payload
}

/// Read the unreconciled id set out of one reconcile
/// envelope's payload.
pub fn reconcile_unreconciled(payload: &Map<String, Value>) -> Result<BTreeSet<String>, String> {
    if payload.get("kind").and_then(|k| k.as_str()) != Some(RECONCILE_KIND) {
        return Err(format!(
            "reconcile: payload kind must be {:?}",
            RECONCILE_KIND
        ));
    }
    let ids = payload
        .get("unreconciled")
        .and_then(|v| v.as_array())
        .ok_or("reconcile: unreconciled must be an array")?;
    let mut out = BTreeSet::new();
    for id in ids {
        let id = id
            .as_str()
            .ok_or("reconcile: unreconciled ids must be strings")?;
        out.insert(id.to_string());
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// Canonical JSON (pl canon v1 construction).
// ---------------------------------------------------------------------

fn sorted_entries(m: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<(&String, &Value)> = m.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

fn canonical_value(v: &Value) -> Result<Value, String> {
    match v {
        Value::Object(m) => {
            let mut sorted = Map::new();
            for (k, val) in sorted_entries(m) {
                sorted.insert(k.clone(), canonical_value(val)?);
            }
            Ok(Value::Object(sorted))
        }
        Value::Array(a) => {
            let mut out = Vec::with_capacity(a.len());
            for x in a {
                out.push(canonical_value(x)?);
            }
            Ok(Value::Array(out))
        }
        Value::Number(n) => {
            if n.is_f64() {
                Err("canonical: floats are not permitted in PL records".into())
            } else if n.as_i64().is_none() {
                Err("canonical: integer outside i64 interop range".into())
            } else {
                Ok(v.clone())
            }
        }
        _ => Ok(v.clone()),
    }
}

/// Canonical bytes for a top-level object (pl `canon::canonical`).
pub fn canonical(v: &Value) -> Result<String, String> {
    match v {
        Value::Object(m) => {
            let mut sorted: Map<String, Value> = Map::new();
            for (k, val) in sorted_entries(m) {
                sorted.insert(k.clone(), canonical_value(val)?);
            }
            serde_json::to_string(&Value::Object(sorted)).map_err(|e| e.to_string())
        }
        _ => Err("canonical: top-level must be an object".into()),
    }
}

/// sha256 hex of the canonical bytes (pl `canon::hash_record`).
pub fn hash_record(v: &Value) -> Result<String, String> {
    let c = canonical(v)?;
    Ok(hex::encode(Sha256::digest(c.as_bytes())))
}

// ---------------------------------------------------------------------
// Strict envelope parsing (MSX-130).
//
// serde_json's default object semantics are last-wins: a
// line carrying the same key twice — a duplicate-key
// splice — collapses to a single pair before the verifier
// ever sees it, so a non-canonical input verifies while
// its re-serialization drops the bogus pair and differs
// from the accepted bytes. The receipt-chain parser
// therefore rejects duplicate keys at every object level
// instead of inheriting last-wins.
// ---------------------------------------------------------------------

struct StrictValue(Value);

struct StrictValueVisitor;

impl<'de> serde::de::Visitor<'de> for StrictValueVisitor {
    type Value = StrictValue;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value whose objects carry no duplicate keys")
    }

    fn visit_bool<E>(self, v: bool) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::Bool(v)))
    }

    fn visit_i64<E>(self, v: i64) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::from(v)))
    }

    fn visit_u64<E>(self, v: u64) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::from(v)))
    }

    fn visit_f64<E>(self, v: f64) -> Result<StrictValue, E>
    where
        E: serde::de::Error,
    {
        serde_json::Number::from_f64(v)
            .map(|n| StrictValue(Value::Number(n)))
            .ok_or_else(|| E::custom("strict parse: non-finite float"))
    }

    fn visit_str<E>(self, v: &str) -> Result<StrictValue, E>
    where
        E: serde::de::Error,
    {
        Ok(StrictValue(Value::String(v.to_owned())))
    }

    fn visit_string<E>(self, v: String) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::String(v)))
    }

    fn visit_none<E>(self) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::Null))
    }

    fn visit_unit<E>(self) -> Result<StrictValue, E> {
        Ok(StrictValue(Value::Null))
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<StrictValue, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        let mut out = Vec::new();
        while let Some(x) = seq.next_element::<StrictValue>()? {
            out.push(x.0);
        }
        Ok(StrictValue(Value::Array(out)))
    }

    fn visit_map<A>(self, mut access: A) -> Result<StrictValue, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        let mut map = Map::new();
        while let Some(key) = access.next_key::<String>()? {
            if map.contains_key(&key) {
                return Err(serde::de::Error::custom(format!(
                    "strict parse: duplicate object key {key:?} — rejected"
                )));
            }
            let value = access.next_value::<StrictValue>()?;
            map.insert(key, value.0);
        }
        Ok(StrictValue(Value::Object(map)))
    }
}

impl<'de> serde::Deserialize<'de> for StrictValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictValueVisitor)
    }
}

fn strict_object(v: Value) -> Result<Map<String, Value>, String> {
    match v {
        Value::Object(m) => Ok(m),
        _ => Err("envelope: top-level must be an object".into()),
    }
}

/// Parse one receipt-envelope line, rejecting duplicate
/// object keys at any depth (MSX-130). This is the only
/// parse the receipt chain (receipts + head witnesses) is
/// loaded through.
pub fn parse_envelope(line: &str) -> Result<Map<String, Value>, String> {
    let v = serde_json::from_str::<StrictValue>(line)
        .map_err(|e| e.to_string())?
        .0;
    strict_object(v)
}

/// Byte-slice form of [`parse_envelope`].
pub fn parse_envelope_bytes(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    let v = serde_json::from_slice::<StrictValue>(bytes)
        .map_err(|e| e.to_string())?
        .0;
    strict_object(v)
}

// ---------------------------------------------------------------------
// HMAC-SHA256 (RFC 2104 over sha2 — the reference construction).
// ---------------------------------------------------------------------

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut kb = [0u8; BLOCK];
    if key.len() > BLOCK {
        let h = Sha256::digest(key);
        kb[..32].copy_from_slice(&h);
    } else {
        kb[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= kb[i];
        opad[i] ^= kb[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let out = outer.finalize();
    let mut r = [0u8; 32];
    r.copy_from_slice(&out);
    r
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut d = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        d |= x ^ y;
    }
    d == 0
}

fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("not hex".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

pub fn sign_bytes(key: &[u8], canonical_nosig: &str) -> String {
    format!("{}:{}", SIG_ALG, hex::encode(hmac_sha256(key, canonical_nosig.as_bytes())))
}

pub fn verify_sig_str(key: &[u8], sig: &str, canonical_nosig: &str) -> Result<(), String> {
    let (alg, hexsig) = sig
        .split_once(':')
        .ok_or_else(|| "envelope: malformed sig (want \"ALG:hex\")".to_string())?;
    if alg != SIG_ALG {
        return Err(format!(
            "envelope: unsupported sig alg {:?} (only {:?})",
            alg, SIG_ALG
        ));
    }
    let got = unhex(hexsig).map_err(|_| "envelope: sig is not hex".to_string())?;
    let want_hex = sign_bytes(key, canonical_nosig);
    let want = unhex(want_hex.split_once(':').unwrap().1).unwrap();
    if !ct_eq(&got, &want) {
        return Err("envelope: sig mismatch — envelope NOT sealed by the authority key".into());
    }
    Ok(())
}

fn sig_input(env: &Map<String, Value>) -> Result<String, String> {
    let mut nosig = env.clone();
    nosig.remove("seal");
    nosig.remove("sig");
    canonical(&Value::Object(nosig))
}

fn valid_prev_hash(s: &str) -> bool {
    s == GENESIS || (s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

fn has_visible_identity(s: &str) -> bool {
    s.chars().any(|c| !c.is_whitespace() && !('\u{1C}'..='\u{1F}').contains(&c))
}

/// Seal a payload into an envelope (reference `wrap_with`).
pub fn wrap_with(
    key: &[u8],
    actor: &str,
    claim_id: &str,
    status: &str,
    payload: Map<String, Value>,
    prev_hash: &str,
    ts: &str,
) -> Result<Map<String, Value>, String> {
    if !has_visible_identity(actor) {
        return Err("envelope: actor without visible identity — rejected at ingest".into());
    }
    if !has_visible_identity(claim_id) {
        return Err("envelope: claim_id without visible identity — rejected at ingest".into());
    }
    if !STATUSES.contains(&status) {
        return Err(format!(
            "envelope: status must be one of {:?}, got {:?}",
            STATUSES, status
        ));
    }
    if !valid_prev_hash(prev_hash) {
        return Err("envelope: prev_hash must be GENESIS or a 64-hex-char seal".into());
    }
    let payload_hash = hash_record(&Value::Object(payload.clone()))?;
    let mut env = Map::new();
    env.insert("env".into(), Value::String(ENV_VERSION.into()));
    env.insert("ts".into(), Value::String(ts.into()));
    env.insert("actor".into(), Value::String(actor.into()));
    env.insert("claim_id".into(), Value::String(claim_id.into()));
    env.insert("status".into(), Value::String(status.into()));
    env.insert("payload".into(), Value::Object(payload));
    env.insert("payload_hash".into(), Value::String(payload_hash));
    env.insert("prev_hash".into(), Value::String(prev_hash.into()));
    let sig = sign_bytes(key, &sig_input(&env)?);
    env.insert("sig".into(), Value::String(sig));
    let seal = hash_record(&Value::Object(env.clone()))?;
    env.insert("seal".into(), Value::String(seal));
    Ok(env)
}

/// Verify one envelope (reference `verify_with`).
pub fn verify_with(key: &[u8], env: &Map<String, Value>) -> Result<(), String> {
    let get = |k: &str| env.get(k).ok_or_else(|| format!("envelope: missing field {:?}", k));
    let get_str = |k: &str| {
        get(k)?
            .as_str()
            .ok_or_else(|| format!("envelope: field {:?} must be a string", k))
    };
    if get("env")?.as_str() != Some(ENV_VERSION) {
        return Err(format!("envelope: unsupported env version {:?}", get("env")?));
    }
    let status = get("status")?
        .as_str()
        .ok_or("envelope: status must be a string")?;
    if !STATUSES.contains(&status) {
        return Err(format!("envelope: bad status {:?}", status));
    }
    let _ = get_str("ts")?;
    let actor = get_str("actor")?;
    let claim_id = get_str("claim_id")?;
    let _prev_hash = get_str("prev_hash")?;
    if !has_visible_identity(actor) {
        return Err("envelope: actor without visible identity — rejected".into());
    }
    if !has_visible_identity(claim_id) {
        return Err("envelope: claim_id without visible identity — rejected".into());
    }
    let sig = env
        .get("sig")
        .and_then(|v| v.as_str())
        .ok_or("envelope: missing sig — envelope not sealed by the authority key")?;
    verify_sig_str(key, sig, &sig_input(env)?)?;
    let payload = get("payload")?
        .as_object()
        .ok_or("envelope: payload must be an object")?
        .clone();
    let expect_hash = hash_record(&Value::Object(payload))?;
    let got_hash = get("payload_hash")?
        .as_str()
        .ok_or("envelope: payload_hash must be a string")?;
    if expect_hash != got_hash {
        return Err("envelope: payload_hash mismatch — payload tampered".into());
    }
    let mut no_seal = env.clone();
    no_seal.remove("seal");
    let expect_seal = hash_record(&Value::Object(no_seal))?;
    let got_seal = get("seal")?
        .as_str()
        .ok_or("envelope: seal must be a string")?;
    if expect_seal != got_seal {
        return Err("envelope: seal mismatch — envelope tampered".into());
    }
    Ok(())
}

/// The payload of a chain-head witness envelope: a
/// commitment to `chain_height` envelopes whose head (last)
/// seal is `head_seal`, in the chain file `chain_file`.
pub fn witness_payload(chain_height: i64, head_seal: &str, chain_file: &str) -> Map<String, Value> {
    let mut payload = Map::new();
    payload.insert("kind".into(), Value::String(WITNESS_KIND.into()));
    payload.insert("chain_height".into(), Value::from(chain_height));
    payload.insert("head_seal".into(), Value::String(head_seal.into()));
    payload.insert("chain_file".into(), Value::String(chain_file.into()));
    payload
}

/// Read the (height, head seal) commitment out of one
/// witness envelope's payload.
fn witness_commitment(env: &Map<String, Value>) -> Result<(i64, String), String> {
    let payload = env
        .get("payload")
        .and_then(|p| p.as_object())
        .ok_or("witness: payload must be an object")?;
    if payload.get("kind").and_then(|k| k.as_str()) != Some(WITNESS_KIND) {
        return Err(format!(
            "witness: payload kind must be {:?}",
            WITNESS_KIND
        ));
    }
    let height = payload
        .get("chain_height")
        .and_then(|h| h.as_i64())
        .ok_or("witness: chain_height must be an integer")?;
    if height < 1 {
        return Err(format!("witness: chain_height {height} is not positive"));
    }
    let head_seal = payload
        .get("head_seal")
        .and_then(|s| s.as_str())
        .ok_or("witness: head_seal must be a string")?
        .to_string();
    if !(head_seal.len() == 64 && head_seal.chars().all(|c| c.is_ascii_hexdigit())) {
        return Err("witness: head_seal must be a 64-hex-char seal".into());
    }
    Ok((height, head_seal))
}

/// Verify a witness chain (the envelopes of
/// `head-witness.jsonl`, in order) and return the latest
/// commitment: the greatest witnessed height and its head
/// seal. Every envelope must verify and link
/// (`verify_chain_with`), every payload must be a witness
/// commitment, and heights must never decrease along the
/// chain. `Ok(None)` for an empty witness chain — nothing
/// has been witnessed yet.
pub fn witnessed_head(
    key: &[u8],
    witnesses: &[Map<String, Value>],
) -> Result<Option<(i64, String)>, String> {
    if witnesses.is_empty() {
        return Ok(None);
    }
    verify_chain_with(key, witnesses).map_err(|m| format!("witness chain: {m}"))?;
    let mut latest: Option<(i64, String)> = None;
    for (i, w) in witnesses.iter().enumerate() {
        let (height, head_seal) =
            witness_commitment(w).map_err(|m| format!("witness envelope {i}: {m}"))?;
        if let Some((prev_height, _)) = &latest {
            if height < *prev_height {
                return Err(format!(
                    "witness envelope {i}: chain_height {height} decreases below {prev_height}"
                ));
            }
        }
        latest = Some((height, head_seal));
    }
    Ok(latest)
}

/// Verify a receipt chain against its head witnesses. The
/// chain itself must verify (`verify_chain_with`); then, if
/// any witness exists, the chain must reach at least the
/// witnessed height and the envelope at that height must
/// carry the witnessed head seal. A chain SHORTER than the
/// witnessed height is a tail truncation — the named failure
/// of M17 attack #12: the hash chain alone proves any of its
/// prefixes, so completeness is exactly what the external
/// head commitment adds. A chain LONGER than the witnessed
/// height is the benign crash window (a receipt landed, its
/// witness did not) and verifies — the excess envelopes are
/// chain-verified, and the writer re-witnesses the head on
/// its next open.
pub fn verify_against_witness(
    key: &[u8],
    envs: &[Map<String, Value>],
    witnesses: &[Map<String, Value>],
) -> Result<(), String> {
    verify_chain_with(key, envs)?;
    let Some((height, head_seal)) = witnessed_head(key, witnesses)? else {
        return Ok(());
    };
    let have = envs.len() as i64;
    if have < height {
        return Err(format!(
            "chain tail truncation: the head witness commits to height {height} \
             (head seal {head_seal}) but the chain holds only {have} envelope(s) — \
             {} receipt(s) missing from the tail",
            height - have
        ));
    }
    let at_height = envs[(height - 1) as usize]
        .get("seal")
        .and_then(|s| s.as_str())
        .ok_or("envelope at witnessed height: missing seal")?;
    if at_height != head_seal {
        return Err(format!(
            "chain head mismatch at witnessed height {height}: the envelope there \
             seals to {at_height}, the witness commits to {head_seal} — the chain \
             tail does not match the witnessed head"
        ));
    }
    Ok(())
}

/// Verify a sequence: each envelope valid and prev_hash linked
/// (reference `verify_chain_with`).
pub fn verify_chain_with(key: &[u8], envs: &[Map<String, Value>]) -> Result<(), String> {
    let mut prev = GENESIS.to_string();
    for (i, e) in envs.iter().enumerate() {
        verify_with(key, e).map_err(|m| format!("envelope {}: {}", i, m))?;
        let ph = e
            .get("prev_hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("envelope {}: missing prev_hash", i))?;
        if ph != prev {
            return Err(format!(
                "envelope {}: chain break — prev_hash {:?} != {:?}",
                i, ph, prev
            ));
        }
        prev = e
            .get("seal")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("envelope {}: missing seal", i))?
            .to_string();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEST_KEY: [u8; 32] = [0x5a; 32];

    fn payload() -> Map<String, Value> {
        json!({"kind": "raw_stored", "record_id": "abc"})
            .as_object()
            .unwrap()
            .clone()
    }

    #[test]
    fn wrap_verify_chain_roundtrip() {
        let e1 = wrap_with(&TEST_KEY, "mneme-spine", "abc", "claimed", payload(), GENESIS, "t1")
            .unwrap();
        let s1 = e1["seal"].as_str().unwrap().to_string();
        let e2 = wrap_with(&TEST_KEY, "mneme-spine", "abc", "established", payload(), &s1, "t2")
            .unwrap();
        verify_chain_with(&TEST_KEY, &[e1, e2]).unwrap();
    }

    fn chain_of(n: usize) -> Vec<Map<String, Value>> {
        let mut out = Vec::new();
        let mut prev = GENESIS.to_string();
        for i in 0..n {
            let e = wrap_with(
                &TEST_KEY,
                "mneme-spine",
                "abc",
                "claimed",
                payload(),
                &prev,
                &format!("t{i}"),
            )
            .unwrap();
            prev = e["seal"].as_str().unwrap().to_string();
            out.push(e);
        }
        out
    }

    fn witness_of(envs: &[Map<String, Value>], prev_witness: &str) -> Map<String, Value> {
        let head = envs.last().unwrap()["seal"].as_str().unwrap().to_string();
        wrap_with(
            &TEST_KEY,
            "mneme-spine",
            &head,
            "established",
            witness_payload(envs.len() as i64, &head, "receipts.jsonl"),
            prev_witness,
            "tw",
        )
        .unwrap()
    }

    #[test]
    fn witness_roundtrip_and_tail_truncation_named() {
        let envs = chain_of(3);
        let w = witness_of(&envs, GENESIS);
        // Untampered chain against its witness: passes.
        verify_against_witness(&TEST_KEY, &envs, &[w.clone()]).unwrap();
        assert_eq!(
            witnessed_head(&TEST_KEY, &[w.clone()]).unwrap(),
            Some((3, envs[2]["seal"].as_str().unwrap().to_string()))
        );
        // No witnesses yet: the chain alone verifies (the
        // caller decides whether unwitnessed is acceptable).
        verify_against_witness(&TEST_KEY, &envs, &[]).unwrap();
        // Tail truncation: drop the last receipt, keep the
        // witness — the prefix still verifies as a chain,
        // and the witness check names the failure.
        let truncated = &envs[..2];
        verify_chain_with(&TEST_KEY, truncated).unwrap();
        let err = verify_against_witness(&TEST_KEY, truncated, &[w.clone()]).unwrap_err();
        assert!(err.contains("tail truncation"), "error must name truncation: {err}");
        assert!(err.contains("height 3"), "error must cite the witnessed height: {err}");
        // Mid-chain drop: the chain linkage itself breaks.
        let middle_dropped = vec![envs[0].clone(), envs[2].clone()];
        assert!(verify_against_witness(&TEST_KEY, &middle_dropped, &[w]).is_err());
    }

    #[test]
    fn witness_head_mismatch_and_forged_witness_rejected() {
        let envs = chain_of(3);
        // A different chain (different timestamps, so
        // different seals) of a different length. Note
        // chain_of(2) would be a byte-identical PREFIX of
        // chain_of(3) — its witness would legitimately
        // match at height 2, so it cannot stage a mismatch.
        let mut other = Vec::new();
        let mut prev = GENESIS.to_string();
        for i in 0..2 {
            let e = wrap_with(
                &TEST_KEY,
                "mneme-spine",
                "xyz",
                "claimed",
                payload(),
                &prev,
                &format!("u{i}"),
            )
            .unwrap();
            prev = e["seal"].as_str().unwrap().to_string();
            other.push(e);
        }
        // A witness (validly chained) committing to a head
        // the chain does not have at that height.
        let w = witness_of(&other, GENESIS);
        let err = verify_against_witness(&TEST_KEY, &envs, &[w]).unwrap_err();
        assert!(err.contains("head mismatch"), "unexpected error: {err}");
        // A witness envelope edited after sealing fails its
        // own chain verification.
        let mut w = witness_of(&envs, GENESIS);
        w.get_mut("payload")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("chain_height".into(), serde_json::json!(99));
        assert!(verify_against_witness(&TEST_KEY, &envs, &[w]).is_err());
        // A witness signed under a foreign key is refused.
        let w = witness_of(&envs, GENESIS);
        assert!(verify_against_witness(&[0xa5; 32], &envs, &[w]).is_err());
    }

    #[test]
    fn reconcile_payload_roundtrip_in_chain() {
        let unreconciled = vec!["a".repeat(64), "b".repeat(64)];
        let p = reconcile_payload(3, 1, &unreconciled);
        let e = wrap_with(
            &TEST_KEY,
            "mneme-spine",
            &unreconciled[0],
            "established",
            p,
            GENESIS,
            "t1",
        )
        .unwrap();
        verify_chain_with(&TEST_KEY, &[e.clone()]).unwrap();
        let got = reconcile_unreconciled(e["payload"].as_object().unwrap()).unwrap();
        assert_eq!(got, unreconciled.iter().cloned().collect::<BTreeSet<_>>());
        // A non-reconcile payload is refused by the reader.
        assert!(reconcile_unreconciled(&payload()).is_err());
    }

    #[test]
    fn duplicate_key_splice_rejected_at_parse() {
        let e = wrap_with(&TEST_KEY, "mneme-spine", "abc", "claimed", payload(), GENESIS, "t1")
            .unwrap();
        let line = serde_json::to_string(&Value::Object(e.clone())).unwrap();
        // The MSX-130 splice: a bogus first "env" pair in
        // front of the real one. serde_json's last-wins
        // collapse makes the OLD parse accept this line
        // and verify it — while re-serialization drops
        // the bogus pair, so the accepted bytes differ.
        let spliced = line.replacen(
            "\"env\":\"lucidota-receipt/1\"",
            "\"env\":\"lucidota-receipt/138d\",\"env\":\"lucidota-receipt/1\"",
            1,
        );
        assert_ne!(spliced, line);
        let old: Value = serde_json::from_str(&spliced).unwrap();
        verify_with(&TEST_KEY, old.as_object().unwrap()).unwrap();
        // The strict parse refuses the splice outright.
        let err = parse_envelope(&spliced).unwrap_err();
        assert!(err.contains("duplicate object key"), "unexpected error: {err}");
        assert!(parse_envelope_bytes(spliced.as_bytes()).is_err());
        // A duplicate key nested inside the payload is
        // rejected at depth, not just at the top level.
        let nested = line.replacen(
            "\"kind\":\"raw_stored\"",
            "\"kind\":\"bogus\",\"kind\":\"raw_stored\"",
            1,
        );
        assert_ne!(nested, line);
        assert!(parse_envelope(&nested).is_err());
    }

    #[test]
    fn legit_envelope_parses_verifies_and_roundtrips() {
        let envs = chain_of(3);
        let mut parsed = Vec::new();
        for e in &envs {
            let line = serde_json::to_string(&Value::Object(e.clone())).unwrap();
            let obj = parse_envelope(&line).unwrap();
            // Accepted input re-serializes to identical
            // bytes (the MSX-130 acceptance clause).
            assert_eq!(serde_json::to_string(&Value::Object(obj.clone())).unwrap(), line);
            parsed.push(obj);
        }
        verify_chain_with(&TEST_KEY, &parsed).unwrap();
    }

    #[test]
    fn tamper_and_wrong_key_rejected() {
        let mut e = wrap_with(&TEST_KEY, "mneme-spine", "abc", "claimed", payload(), GENESIS, "t1")
            .unwrap();
        assert!(verify_with(&[0xa5; 32], &e).is_err());
        e.get_mut("payload")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("record_id".into(), json!("evil"));
        assert!(verify_with(&TEST_KEY, &e).is_err());
    }
}
