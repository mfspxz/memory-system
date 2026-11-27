//! WO-FIX-6 regression — demo §13 defect 3.2: the read
//! model kept serving a spine-superseded fact.
//!
//! The demo's shifts pair (Blind-Estate v1,
//! nico-vancouver-pedicab-work): the conflict rules
//! decided supersede / anchor_transition, the surface's
//! supersede tool executed it on the spine of record —
//! and recall still served the retired statement as a
//! full hot hit, live and after a server restart rebuilt
//! the read model from the spine's receipt chain. The
//! rate pair resolved correctly throughout: it is
//! near-verbatim, so the read model's ingest-time decider
//! re-derived its retirement from lexical similarity,
//! while the low-overlap shifts pair was never re-derived
//! and no other channel carried the spine's executed
//! supersession into the read model.
//!
//! This test drives the real surface in-process
//! (Server + call_tool): file the demo facts, supersede
//! both pairs through the tool, and recall. The rate pair
//! is the control (passes before and after the fix); the
//! shifts pair is the regression (fails before, passes
//! after — in the live generation AND after a reopen
//! rebuilds the read model from the receipt chain).

use mneme_gate::GrantScope;
use mneme_mcp::{
    call_tool, session_json, BootLimitsCfg, ChainLinkCfg, ClientCfg, Config, ConflictCfg, Server,
    WriterCfg,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const S2_TEXT: &str = "My rate at Harbour Loop is $28 an hour plus tips, paid every Friday.";
const S10_TEXT: &str =
    "Harbour Loop cut my rate to $26 an hour for the winter season, tips still on top.";
const S5_TEXT: &str = "I usually work Friday to Sunday, 10am to 6pm, no night shifts.";
const S14_TEXT: &str =
    "I switched my regular shifts to Thursday to Monday, 9am to 5pm, because the weekend-only thing wasnt working.";
const S3_TEXT: &str = "My pedicab permit number is PL-4419 for the Vancouver season.";

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn ws_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "mneme-mcp-fix6-{}-{}-{}",
        std::process::id(),
        tag,
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn policy(scope: &str, ops: &[&str]) -> Value {
    json!({
        "on_empty": "deny",
        "on_missing_input": "fail",
        "gates": [
            {"name": "CHAIN", "predicates": [
                {"input": "human_terminus_present", "op": "eq", "threshold": true}]},
            {"name": "EXPIRY", "predicates": [
                {"input": "grant_expired", "op": "eq", "threshold": false}]},
            {"name": "SCOPE", "predicates": [
                {"input": "scope_requested", "op": "eq", "threshold": scope},
                {"input": "grant_scopes", "op": "contains", "threshold": scope},
                {"input": "layer_requested", "op": "in", "threshold": ["semantic"]},
                {"input": "op_requested", "op": "in", "threshold": ops}]}
        ]
    })
}

fn chain(agent: &str) -> Vec<ChainLinkCfg> {
    [
        ("org", "org-fix6-test"),
        ("human", "human-commitment-1"),
        ("software", agent),
    ]
    .iter()
    .map(|(level, subject)| ChainLinkCfg {
        level: level.to_string(),
        subject: subject.to_string(),
    })
    .collect()
}

fn config(store_dir: PathBuf) -> Config {
    Config {
        store_dir,
        manual_store_dir: ws_root().join("store").join("manual"),
        session_file: PathBuf::from("session.json"),
        actor: "mneme-mcp".to_string(),
        key_hex: "cd".repeat(32),
        filter_max_chars: 4000,
        boot_limits: BootLimitsCfg {
            max_manual_sections: 8,
            max_section_bytes: 1024,
            max_bundle_bytes: 16384,
        },
        manual_excerpt_bytes: 384,
        manual_max_refs: 8,
        conflict: ConflictCfg {
            duplicate_jaccard: 0.85,
            conflict_floor: 0.5,
        },
        folders: json!({"folders": [
            {"name": "housing", "match_any": [{"topic": "housing"}]},
            {"name": "unfiled", "catch_all": true}
        ]}),
        writer: WriterCfg {
            credential_name: "writer".to_string(),
            credential_namespace: "memory".to_string(),
            credential_value: "fix6-test-writer-value".to_string(),
            scopes: vec!["scope-alpha".to_string(), "scope-beta".to_string()],
            chain: chain("mneme-mcp-writer"),
        },
        clients: vec![ClientCfg {
            name: "agent-a".to_string(),
            credential_name: "reader-a".to_string(),
            credential_namespace: "memory".to_string(),
            credential_value: "fix6-test-a-value".to_string(),
            grant: GrantScope {
                scopes: vec!["scope-alpha".to_string()],
                layers: vec!["semantic".to_string()],
                ops: vec!["read".to_string(), "write".to_string(), "verify".to_string()],
                max_state: "claimed".to_string(),
            },
            ttl_ms: 3_600_000,
            chain: chain("agent-a"),
            policy: policy("scope-alpha", &["read", "write", "verify"]),
        }],
    }
}

fn pres(handle: &str, nonce: &str) -> Value {
    json!({"handle_id": handle, "nonce": nonce, "now_ms": now_ms(), "ts": "2026-11-23T19:00:00Z"})
}

fn merge(mut a: Value, b: Value) -> Value {
    for (k, v) in b.as_object().unwrap() {
        a.as_object_mut().unwrap().insert(k.clone(), v.clone());
    }
    a
}

fn file_fact(server: &mut Server, a: &str, nonce: &str, text: &str, date: &str) -> String {
    let (out, is_err) = call_tool(
        server,
        "file_fact",
        &merge(
            pres(a, nonce),
            json!({"text": text, "scope": "scope-alpha", "date": date, "source_kind": "chat"}),
        ),
    );
    assert!(!is_err, "file_fact failed: {out}");
    let filed = out["filed"].as_array().expect("filed list");
    assert_eq!(filed.len(), 1, "filed outcome: {out}");
    filed[0]["assertion_id"].as_str().unwrap().to_string()
}

fn supersede(server: &mut Server, a: &str, nonce: &str, old_id: &str, text: &str, date: &str) -> Value {
    let (out, is_err) = call_tool(
        server,
        "supersede",
        &merge(
            pres(a, nonce),
            json!({"old_assertion_id": old_id, "text": text, "date": date}),
        ),
    );
    assert!(!is_err, "supersede failed: {out}");
    out
}

fn recall_payloads(server: &mut Server, a: &str, nonce: &str, query: &str) -> Vec<String> {
    let (out, is_err) = call_tool(
        server,
        "recall",
        &merge(
            pres(a, nonce),
            json!({"query": query, "scopes": ["scope-alpha"], "limit": 10}),
        ),
    );
    assert!(!is_err, "recall failed: {out}");
    out["hits"]
        .as_array()
        .expect("hits list")
        .iter()
        .map(|h| h["payload"].as_str().unwrap_or("").to_string())
        .collect()
}

/// The shifts-pair expectation, checked identically in
/// the live generation and after the reopen rebuild.
fn assert_shifts_resolved(server: &mut Server, a: &str, nonce: &str, leg: &str) {
    let hits = recall_payloads(server, a, nonce, "regular shifts");
    assert!(
        hits.iter().any(|p| p.contains("Thursday to Monday")),
        "{leg}: successor not served: {hits:?}"
    );
    assert!(
        !hits.iter().any(|p| p.contains("Friday to Sunday")),
        "{leg}: spine-superseded fact still served by the read model: {hits:?}"
    );
}

#[test]
fn spine_supersession_retires_predecessor_in_read_model_live_and_after_rebuild() {
    let dir = tmpdir("readmodel");

    // ── live generation ────────────────────────────────
    {
        let mut server = Server::open(config(dir.join("store"))).expect("server open");
        let session = session_json(&server);
        let a = session["agent-a"].as_str().unwrap().to_string();

        let a_s2 = file_fact(&mut server, &a, "f-1", S2_TEXT, "2025-09-12");
        let a_s5 = file_fact(&mut server, &a, "f-2", S5_TEXT, "2025-10-03");
        let _a_s3 = file_fact(&mut server, &a, "f-3", S3_TEXT, "2025-10-20");

        // Control — the rate pair: spine supersession
        // executes and recall resolves (this leg passed
        // before the fix as well: the pair is near-verbatim
        // and the ingest decider re-derived it).
        let sup_rate = supersede(&mut server, &a, "sup-rate", &a_s2, S10_TEXT, "2025-11-15");
        assert!(
            sup_rate["superseded"]
                .as_array()
                .map(|ss| ss.iter().any(|v| v.as_str() == Some(a_s2.as_str())))
                .unwrap_or(false),
            "rate supersession did not execute on the spine: {sup_rate}"
        );
        let hits = recall_payloads(&mut server, &a, "rec-rate", "rate at Harbour Loop");
        assert!(hits.iter().any(|p| p.contains("$26")), "rate successor not served: {hits:?}");
        assert!(!hits.iter().any(|p| p.contains("$28")), "rate predecessor still served: {hits:?}");

        // Regression — the shifts pair: the spine leg
        // executes exactly as the rate pair's did…
        let sup_shifts = supersede(&mut server, &a, "sup-shifts", &a_s5, S14_TEXT, "2026-01-10");
        assert!(
            sup_shifts["superseded"]
                .as_array()
                .map(|ss| ss.iter().any(|v| v.as_str() == Some(a_s5.as_str())))
                .unwrap_or(false),
            "shifts supersession did not execute on the spine: {sup_shifts}"
        );
        // …and the read model must follow.
        assert_shifts_resolved(&mut server, &a, "rec-shifts-live", "live generation");
    }

    // ── reopen: the read model is rebuilt by replaying
    // the spine's receipt chain ────────────────────────
    {
        let mut server = Server::open(config(dir.join("store"))).expect("server reopen");
        let session = session_json(&server);
        let a2 = session["agent-a"].as_str().unwrap().to_string();
        assert_shifts_resolved(&mut server, &a2, "rec-shifts-rebuilt", "after rebuild");
        let hits = recall_payloads(&mut server, &a2, "rec-rate-rebuilt", "rate at Harbour Loop");
        assert!(hits.iter().any(|p| p.contains("$26")), "rebuilt: rate successor not served: {hits:?}");
        assert!(!hits.iter().any(|p| p.contains("$28")), "rebuilt: rate predecessor still served: {hits:?}");
        let (ver, is_err) = call_tool(
            &mut server,
            "verify",
            &merge(pres(&a2, "ver-1"), json!({"scope": "scope-alpha"})),
        );
        assert!(!is_err, "verify failed: {ver}");
        assert_eq!(ver["ok"], true, "verify not ok after rebuild: {ver}");
    }
}
