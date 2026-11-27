//! MSX-141 interop harness: cross-system `lucidota-receipt/1`
//! verification between the memory-system spine and the Exchange
//! verifier (`~/workspace/exchange/envelope.js`, the JS port of the
//! proof-ledger reference envelope).
//!
//! Modes:
//!   mint  <out.json>   — open a throwaway spine store under a fixed
//!                        test authority key, ingest one raw record,
//!                        file one assertion, and write the store's
//!                        receipt chain + the key hex to <out.json>.
//!   verify <in.json>   — read {key_hex, envelopes} from <in.json> and
//!                        verify the chain with the spine's own
//!                        verifier (`receipt::verify_chain_with`).
//!
//! The test key is a fixed, published-in-this-file test vector — it
//! seals nothing real; both sides must agree on it for the interop
//! check to mean anything, and it is never used for a live store.

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::receipt;
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;
use serde_json::{json, Map, Value};
use std::process::ExitCode;

pub fn test_key() -> [u8; 32] {
    // sha256("msx-141-interop-test-key") — computed inline so the
    // vector is self-describing; NOT a live authority key.
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"msx-141-interop-test-key");
    h.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("odd hex".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn mint(out_path: &str) -> Result<(), String> {
    let key = test_key();
    let dir = std::env::temp_dir().join(format!("msx141-spine-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut spine = Spine::open(&dir, "msx-141-interop", &key).map_err(|e| e.to_string())?;
    let rec = match spine
        .ingest(
            NewRawRecord {
                source_kind: SourceKind::Chat,
                speaker: "interop-test".into(),
                session_id: "msx-141".into(),
                ts_observed_ms: 1_764_000_000_000,
                ts_valid_ms: None,
                text: b"Interop test statement: the clinic shifts run Tuesday to Friday.".to_vec(),
                provenance_ref: "msx-141:mint".into(),
                scope: "user".into(),
            },
            "2026-11-24T00:00:00Z",
        )
        .map_err(|e| e.to_string())?
    {
        IngestOutcome::Stored(r) => r,
        IngestOutcome::Replay(_) => return Err("fresh store replayed".into()),
    };
    let text = String::from_utf8(rec.text.clone()).unwrap();
    let a = spine
        .file_assertion(
            &AssertionInput {
                subject: "interop".into(),
                predicate: "states".into(),
                object: Term::literal(serde_json::json!("clinic shifts Tuesday to Friday")),
                state: AssertionState::Claimed,
                raw_id: rec.id.clone(),
                span: format!("0..{}", text.len()),
                valid_from_ms: None,
            },
            "2026-11-24T00:00:01Z",
        )
        .map_err(|e| e.to_string())?;
    spine.verify_receipts().map_err(|e| e.to_string())?;
    let envs: Vec<Value> = spine
        .receipts()
        .iter()
        .map(|m| Value::Object(m.clone()))
        .collect();
    let out = json!({
        "key_hex": hex(&key),
        "assertion_id": a.id,
        "envelopes": envs,
    });
    std::fs::write(out_path, serde_json::to_string_pretty(&out).unwrap())
        .map_err(|e| e.to_string())?;
    println!(
        "minted {} envelopes, assertion {}",
        out["envelopes"].as_array().unwrap().len(),
        a.id
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn verify(in_path: &str) -> Result<(), String> {
    let raw = std::fs::read_to_string(in_path).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let key = unhex(v["key_hex"].as_str().ok_or("no key_hex")?)?;
    let envs: Vec<Map<String, Value>> = v["envelopes"]
        .as_array()
        .ok_or("no envelopes")?
        .iter()
        .map(|e| e.as_object().cloned().ok_or("envelope not an object".to_string()))
        .collect::<Result<_, _>>()?;
    receipt::verify_chain_with(&key, &envs)?;
    println!("spine verifier: chain of {} envelope(s) OK", envs.len());
    for e in &envs {
        println!(
            "  claim_id={} kind={}",
            e["claim_id"].as_str().unwrap_or("?"),
            e["payload"]["kind"].as_str().unwrap_or("?")
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let r = match (args.get(1).map(|s| s.as_str()), args.get(2)) {
        (Some("mint"), Some(p)) => mint(p),
        (Some("verify"), Some(p)) => verify(p),
        _ => Err("usage: interop_receipt <mint|verify> <file.json>".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
