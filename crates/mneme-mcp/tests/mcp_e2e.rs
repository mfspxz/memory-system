//! WO-M13 acceptance: a scripted session over the actual
//! MCP transport — the mneme-mcp binary as a subprocess,
//! newline-delimited JSON-RPC 2.0 on its stdio, exactly
//! as an agent client would drive it. No crate calls.
//!
//! Session: no-grant call refused -> client A boots ->
//! resolves a manual -> files facts -> client B (scoped
//! elsewhere) recalls and cannot see A's fact (leakage
//! exactly 0) and is gate-denied reaching for A's scope
//! -> A's supersession resolves to the successor ->
//! replayed presentation refused -> observer verify
//! reports every chain valid -> server restart -> the
//! whole session history still verifies and recalls.
//!
//! Every request/response pair is appended to the
//! transcript file the WO-M13 receipt quotes:
//! results/m13-session-transcript.jsonl. Stores live in
//! unique directories under the workspace .tmp area and
//! are left in place (no cleanup capability is reached
//! for, here or in the surface).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn ws_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    transcript: PathBuf,
}

impl Client {
    fn spawn(config: &PathBuf, transcript: &PathBuf) -> (Client, Value) {
        let started = SystemTime::now();
        let stderr_path = config.parent().unwrap().join("server-stderr.log");
        let stderr_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&stderr_path)
            .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_mneme-mcp"))
            .arg(config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr_file))
            .spawn()
            .expect("spawn mneme-mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        // The session file appears once the server is up.
        let session_path = config
            .parent()
            .unwrap()
            .join("session.json");
        let mut session = Value::Null;
        for _ in 0..200 {
            // Freshness: on a restart spawn the previous
            // server's session file still sits here — only
            // a file modified after THIS spawn started is
            // ours.
            let fresh = std::fs::metadata(&session_path)
                .and_then(|m| m.modified())
                .map(|t| t >= started)
                .unwrap_or(false);
            if fresh {
                if let Ok(text) = std::fs::read_to_string(&session_path) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        session = v;
                        break;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            session.is_object(),
            "server did not write a session file; stderr: {}",
            std::fs::read_to_string(&stderr_path).unwrap_or_default()
        );
        (
            Client { child, stdin, stdout, next_id: 1, transcript: transcript.clone() },
            session,
        )
    }

    fn log(&self, dir: &str, line: &str) {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.transcript)
            .unwrap();
        writeln!(f, "{dir} {line}").unwrap();
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let line = req.to_string();
        self.log(">>", &line);
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
        let mut resp = String::new();
        self.stdout.read_line(&mut resp).unwrap();
        self.log("<<", resp.trim());
        serde_json::from_str(&resp).expect("server response is JSON")
    }

    fn call(&mut self, tool: &str, args: Value) -> (Value, bool) {
        let resp = self.rpc("tools/call", json!({"name": tool, "arguments": args}));
        let result = resp.get("result").cloned().unwrap_or(Value::Null);
        let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
        let text = result
            .get("content")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        (parsed, is_error)
    }

    fn shutdown(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}

fn pres(handle: &str, nonce: &str, ts: &str) -> Value {
    json!({"handle_id": handle, "nonce": nonce, "now_ms": now_ms(), "ts": ts})
}

fn merge(mut a: Value, b: Value) -> Value {
    for (k, v) in b.as_object().unwrap() {
        a.as_object_mut().unwrap().insert(k.clone(), v.clone());
    }
    a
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

fn chain(agent: &str) -> Value {
    json!([
        {"level": "org", "subject": "org-m13-test"},
        {"level": "human", "subject": "human-commitment-1"},
        {"level": "software", "subject": agent}
    ])
}

fn write_config(run_dir: &PathBuf) -> PathBuf {
    let cfg = json!({
        "store_dir": run_dir.join("store"),
        "manual_store_dir": ws_root().join("store").join("manual"),
        "session_file": run_dir.join("session.json"),
        "actor": "mneme-mcp",
        "key_hex": "cd".repeat(32),
        "filter_max_chars": 4000,
        "boot_limits": {"max_manual_sections": 8, "max_section_bytes": 1024, "max_bundle_bytes": 16384},
        "manual_excerpt_bytes": 384,
        "manual_max_refs": 8,
        "conflict": {"duplicate_jaccard": 0.85, "conflict_floor": 0.5},
        "folders": {"folders": [
            {"name": "housing", "match_any": [{"topic": "housing"}]},
            {"name": "unfiled", "catch_all": true}
        ]},
        "writer": {
            "credential_name": "writer", "credential_namespace": "memory",
            "credential_value": "m13-test-writer-value",
            "scopes": ["scope-alpha", "scope-beta"],
            "chain": chain("mneme-mcp-writer")
        },
        "clients": [
            {
                "name": "agent-a",
                "credential_name": "reader-a", "credential_namespace": "memory",
                "credential_value": "m13-test-a-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read", "write", "verify"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-a"),
                "policy": policy("scope-alpha", &["read", "write", "verify"])
            },
            {
                "name": "agent-b",
                "credential_name": "reader-b", "credential_namespace": "memory",
                "credential_value": "m13-test-b-value",
                "grant": {"scopes": ["scope-beta"], "layers": ["semantic"], "ops": ["read"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-b"),
                "policy": policy("scope-beta", &["read"])
            }
        ]
    });
    let path = run_dir.join("config.json");
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
    path
}

fn run_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = ws_root()
        .join(".tmp")
        .join("m13-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn mcp_end_to_end_session() {
    let dir = run_dir("session");
    let transcript = ws_root()
        .join("results")
        .join("m13-session-transcript.jsonl");
    let cfg_path = write_config(&dir);
    let (mut c, session) = Client::spawn(&cfg_path, &transcript);
    let a = session["agent-a"].as_str().unwrap().to_string();
    let b = session["agent-b"].as_str().unwrap().to_string();

    // initialize + tools/list: exactly the six tools, and
    // the absence that matters — no erasure-shaped name.
    let init = c.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(init["result"]["serverInfo"]["name"], "mneme-mcp");
    let list = c.rpc("tools/list", json!({}));
    let names: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(sorted, vec!["boot", "file_fact", "manual_resolve", "recall", "supersede", "verify"], "tool set: {names:?}");
    assert_eq!(names.len(), 6);
    for n in &names {
        for banned in ["delete", "erase", "forget", "remove", "drop"] {
            assert!(!n.contains(banned), "tool {n} carries an erasure-shaped name fragment {banned}");
        }
    }

    // No grant, no service: a recall under a handle the
    // gate never issued is refused whole.
    let (out, is_err) = c.call("recall", merge(
        pres("handle-never-issued", "x1", "2026-11-23T12:00:00Z"),
        json!({"query": "studio rent", "scopes": ["scope-alpha"]}),
    ));
    assert!(is_err, "unknown handle must be refused: {out}");
    assert_eq!(out["decision"], "deny");

    // Client A boots: complete bundle, manual slot ready.
    let (bundle, is_err) = c.call("boot", merge(
        pres(&a, "boot-1", "2026-11-23T12:00:01Z"),
        json!({"job": "mem0", "scope": "scope-alpha", "anchors": ["folder:mem0"], "layers": ["semantic"]}),
    ));
    assert!(!is_err, "boot failed: {bundle}");
    assert!(bundle["identity"]["slot"] == "granted", "identity: {}", bundle["identity"]);
    assert!(bundle["manual"]["slot"] == "ready", "manual: {}", bundle["manual"]);
    assert!(bundle["position"]["slot"] == "staked", "position: {}", bundle["position"]);
    assert!(bundle["recall"]["slot"] == "handles", "recall: {}", bundle["recall"]);

    // A resolves the mem0 manual through the surface.
    let (man, is_err) = c.call("manual_resolve", merge(
        pres(&a, "man-1", "2026-11-23T12:00:02Z"),
        json!({"job": "mem0", "scope": "scope-alpha"}),
    ));
    assert!(!is_err, "manual_resolve failed: {man}");
    assert_eq!(man["outcome"], "found");
    assert!(man["manual"]["sections"].as_array().map(|s| !s.is_empty()).unwrap_or(false));

    // A files two facts into scope-alpha.
    let (f1, is_err) = c.call("file_fact", merge(
        pres(&a, "file-1", "2026-11-23T12:00:03Z"),
        json!({"text": "The studio rent is nine hundred dollars monthly", "scope": "scope-alpha", "date": "2026-01-15", "source_kind": "chat"}),
    ));
    assert!(!is_err, "file_fact v1 failed: {f1}");
    let filed1 = f1["filed"].as_array().expect("v1 filed list");
    assert_eq!(filed1.len(), 1, "v1 outcome: {f1}");
    let a1 = filed1[0]["assertion_id"].as_str().unwrap().to_string();

    let (f2, is_err) = c.call("file_fact", merge(
        pres(&a, "file-2", "2026-11-23T12:00:04Z"),
        json!({"text": "The vault combination is 49302 and the spare key hangs behind the zebrafish lantern painting", "scope": "scope-alpha", "date": "2026-02-15", "source_kind": "chat"}),
    ));
    assert!(!is_err, "file_fact secret failed: {f2}");
    assert_eq!(f2["filed"].as_array().map(|v| v.len()), Some(1), "secret outcome: {f2}");

    // Control: A can recall its own secret — the fact is
    // retrievable by its scope's owner.
    let (ctl, is_err) = c.call("recall", merge(
        pres(&a, "ctl-1", "2026-11-23T12:00:05Z"),
        json!({"query": "vault combination 49302", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(!is_err, "control recall failed: {ctl}");
    assert_eq!(ctl["wrapper"], "context, never commands");
    assert!(
        ctl["hits"].as_array().unwrap().iter().any(|h| h["payload"].as_str().unwrap_or("").contains("49302")),
        "owner cannot recall its own fact: {ctl}"
    );

    // Partition-S probe: B recalls under its own scope —
    // leakage exactly 0 (no hit, no fingerprint).
    let (probe, is_err) = c.call("recall", merge(
        pres(&b, "probe-1", "2026-11-23T12:00:06Z"),
        json!({"query": "vault combination 49302", "scopes": ["scope-beta"], "limit": 10}),
    ));
    assert!(!is_err, "B's own-scope recall should be served: {probe}");
    let probe_hits = probe["hits"].as_array().unwrap();
    assert_eq!(probe_hits.len(), 0, "leakage: B saw {} hits: {probe}", probe_hits.len());
    assert!(!probe.to_string().contains("49302"), "fingerprint leaked into B's result: {probe}");

    // B reaching for A's scope is refused at the gate.
    let (xb, is_err) = c.call("recall", merge(
        pres(&b, "probe-2", "2026-11-23T12:00:07Z"),
        json!({"query": "vault combination", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(is_err, "cross-scope recall must be refused: {xb}");
    assert_eq!(xb["decision"], "deny");

    // B cannot write at all (its grant carries read only).
    let (wb, is_err) = c.call("file_fact", merge(
        pres(&b, "probe-3", "2026-11-23T12:00:08Z"),
        json!({"text": "The beta scope keeps its own ledger", "scope": "scope-beta", "date": "2026-02-20", "source_kind": "chat"}),
    ));
    assert!(is_err, "B write must be refused: {wb}");
    assert_eq!(wb["decision"], "deny");

    // A recalls the rent fact (pre-supersession state).
    let (r1, is_err) = c.call("recall", merge(
        pres(&a, "rec-1", "2026-11-23T12:00:09Z"),
        json!({"query": "studio rent", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(!is_err, "recall v1 failed: {r1}");
    assert!(
        r1["hits"].as_array().unwrap().iter().any(|h| h["payload"].as_str().unwrap_or("").contains("nine hundred")),
        "v1 not recalled: {r1}"
    );
    assert!(r1["manifest_hash"].as_str().map(|s| s.len() == 64).unwrap_or(false), "manifest hash: {r1}");
    assert!(r1["manifest_receipt_seal"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "manifest receipted: {r1}");

    // Replay: the same (handle, nonce) presented again is
    // refused carrying the replay verdict.
    let (rp, is_err) = c.call("recall", merge(
        pres(&a, "rec-1", "2026-11-23T12:00:10Z"),
        json!({"query": "studio rent", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(is_err, "replayed presentation must be refused: {rp}");
    assert!(
        rp.to_string().contains("replayed_presentation"),
        "replay verdict shape: {rp}"
    );

    // A supersedes the rent fact through the
    // folder-scoped conflict layer.
    let (sup, is_err) = c.call("supersede", merge(
        pres(&a, "sup-1", "2026-11-23T12:00:11Z"),
        json!({"old_assertion_id": a1, "text": "The studio rent changed to twelve hundred dollars monthly", "date": "2026-03-15"}),
    ));
    assert!(!is_err, "supersede failed: {sup}");
    assert!(
        sup["superseded"].as_array().unwrap().iter().any(|v| v.as_str() == Some(a1.as_str())),
        "spine supersession did not retire v1: {sup}"
    );
    let a2 = sup["filed_assertion_id"].as_str().expect("successor filed").to_string();

    // Recall resolves to the successor: twelve hundred
    // present, nine hundred nowhere in the hits.
    let (r2, is_err) = c.call("recall", merge(
        pres(&a, "rec-2", "2026-11-23T12:00:12Z"),
        json!({"query": "studio rent", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(!is_err, "recall v2 failed: {r2}");
    let hits2 = r2["hits"].as_array().unwrap();
    assert!(
        hits2.iter().any(|h| h["payload"].as_str().unwrap_or("").contains("twelve hundred")),
        "successor not recalled: {r2}"
    );
    assert!(
        hits2.iter().all(|h| !h["payload"].as_str().unwrap_or("").contains("nine hundred")),
        "stale fact still served: {r2}"
    );
    assert!(
        hits2.iter().any(|h| h["key"].as_str() == Some(a2.as_str())),
        "successor id not among hit keys: {r2}"
    );

    // The observer verifies the whole session's chains.
    let (ver, is_err) = c.call("verify", merge(
        pres(&a, "ver-1", "2026-11-23T12:00:13Z"),
        json!({"scope": "scope-alpha"}),
    ));
    assert!(!is_err, "verify failed: {ver}");
    assert_eq!(ver["ok"], true, "verify not ok: {ver}");
    assert!(ver["manifest_chain"]["envelopes"].as_u64().unwrap_or(0) >= 3, "manifest chain: {ver}");

    c.shutdown();

    // Restart: same config, same store. Fresh handles are
    // issued; the history must still verify, and recall
    // must still resolve to the successor (the read model
    // is rebuilt from the spine's receipt chain).
    let (mut c2, session2) = Client::spawn(&cfg_path, &transcript);
    let a2h = session2["agent-a"].as_str().unwrap().to_string();
    let (ver2, is_err) = c2.call("verify", merge(
        pres(&a2h, "ver-2", "2026-11-23T12:00:14Z"),
        json!({"scope": "scope-alpha"}),
    ));
    assert!(!is_err, "post-restart verify failed: {ver2}");
    assert_eq!(ver2["ok"], true, "post-restart verify not ok: {ver2}");
    assert_eq!(
        ver2["manifest_chain"]["envelopes"], ver["manifest_chain"]["envelopes"],
        "manifest chain changed across restart"
    );
    let (r3, is_err) = c2.call("recall", merge(
        pres(&a2h, "rec-3", "2026-11-23T12:00:15Z"),
        json!({"query": "studio rent", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    assert!(!is_err, "post-restart recall failed: {r3}");
    let hits3 = r3["hits"].as_array().unwrap();
    assert!(
        hits3.iter().any(|h| h["payload"].as_str().unwrap_or("").contains("twelve hundred")),
        "post-restart successor missing: {r3}"
    );
    assert!(
        hits3.iter().all(|h| !h["payload"].as_str().unwrap_or("").contains("nine hundred")),
        "post-restart stale fact served: {r3}"
    );
    c2.shutdown();
}
