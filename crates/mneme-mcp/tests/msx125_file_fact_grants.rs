//! MSX-125 — scoped-write grants on the MCP file_fact
//! path (Amendment A4.1), over the real stdio transport:
//! - a write naming a scope outside the presenting
//!   client's grant scope set is refused (gate denial
//!   shape over stdio, naming the scope);
//! - a write whose pipeline-assigned state is above the
//!   presenting client's grant max_state is refused —
//!   the refusal rides the outcome over stdio as a
//!   `state_ceiling` rejection with its receipt payload,
//!   and nothing is filed;
//! - controls: the same low-ceiling client CAN file a
//!   fact whose assigned state is at its ceiling, and a
//!   normally-granted client files at claimed as before.
//!
//! The above-ceiling case is the MSX-125 fix: before it,
//! tool_file_fact hardcoded the write ceiling to Claimed
//! instead of the presenting client's grant max_state,
//! so an "unknown"-ceiling client filed claimed facts.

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
        let session_path = config.parent().unwrap().join("session.json");
        let mut session = Value::Null;
        for _ in 0..200 {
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
        {"level": "org", "subject": "org-msx125-test"},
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
            "credential_value": "msx125-test-writer-value",
            "scopes": ["scope-alpha", "scope-beta"],
            "chain": chain("mneme-mcp-writer")
        },
        "clients": [
            {
                "name": "agent-a",
                "credential_name": "reader-a", "credential_namespace": "memory",
                "credential_value": "msx125-test-a-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read", "write", "verify"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-a"),
                "policy": policy("scope-alpha", &["read", "write", "verify"])
            },
            {
                "name": "agent-c",
                "credential_name": "reader-c", "credential_namespace": "memory",
                "credential_value": "msx125-test-c-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read", "write"], "max_state": "unknown"},
                "ttl_ms": 3600000,
                "chain": chain("agent-c"),
                "policy": policy("scope-alpha", &["read", "write"])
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
        .join("msx125-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn file_fact_enforces_grant_scope_set_and_max_state() {
    let dir = run_dir("grants");
    let transcript = dir.join("transcript.jsonl");
    let cfg_path = write_config(&dir);
    let (mut c, session) = Client::spawn(&cfg_path, &transcript);
    let a = session["agent-a"].as_str().unwrap().to_string();
    let low = session["agent-c"].as_str().unwrap().to_string();

    // 1. Scope outside the grant set: agent-a's grant
    // carries scope-alpha only; a file_fact naming
    // scope-beta is refused whole, in the gate denial
    // shape, naming the offending scope.
    let (out, is_err) = c.call("file_fact", merge(
        pres(&a, "msx125-scope-1", "2026-11-24T12:00:00Z"),
        json!({"text": "The beta scope keeps its own separate ledger book", "scope": "scope-beta", "date": "2026-01-15", "source_kind": "chat"}),
    ));
    assert!(is_err, "out-of-grant scope write must be refused: {out}");
    assert_eq!(out["decision"], "deny");
    assert_eq!(out["detail"]["reason"]["reason"], "scope_not_granted");
    assert_eq!(out["detail"]["reason"]["scope"], "scope-beta");

    // 2. Above the grant's max_state: agent-c's grant
    // ceiling is "unknown". A chat fact is assigned
    // Claimed by the pipeline — above the ceiling — so
    // the filing is refused: nothing filed, and the
    // refusal rides the outcome as a state_ceiling
    // rejection carrying its receipt payload + proposal
    // hash (the receipt over stdio).
    let (out, is_err) = c.call("file_fact", merge(
        pres(&low, "msx125-state-1", "2026-11-24T12:00:01Z"),
        json!({"text": "The harbor ferry leaves from the north pier at dawn", "scope": "scope-alpha", "date": "2026-01-16", "source_kind": "chat"}),
    ));
    assert!(!is_err, "the pipeline outcome is a result, not a transport error: {out}");
    assert_eq!(out["filed"].as_array().map(|v| v.len()), Some(0), "nothing may be filed above the ceiling: {out}");
    let rejected = out["rejected"].as_array().expect("rejected list");
    assert_eq!(rejected.len(), 1, "exactly one rejection: {out}");
    assert_eq!(rejected[0]["code"]["code"], "state_ceiling");
    assert_eq!(rejected[0]["code"]["state"], "claimed");
    assert!(
        rejected[0]["receipt_payload"].is_object(),
        "the refusal carries its receipt payload: {rejected:?}"
    );
    assert!(
        rejected[0]["proposal_sha256"].as_str().map(|s| s.len() == 64).unwrap_or(false),
        "the refusal binds the proposal's hash: {rejected:?}"
    );

    // 3. Control, same client at its ceiling: a tool-
    // sourced fact is assigned Unknown — at agent-c's
    // ceiling — and files.
    let (out, is_err) = c.call("file_fact", merge(
        pres(&low, "msx125-state-2", "2026-11-24T12:00:02Z"),
        json!({"text": "The harbor ferry leaves from the north pier at dawn", "scope": "scope-alpha", "date": "2026-01-16", "source_kind": "tool"}),
    ));
    assert!(!is_err, "at-ceiling write failed: {out}");
    let filed = out["filed"].as_array().expect("filed list");
    assert_eq!(filed.len(), 1, "at-ceiling write files exactly one: {out}");
    assert_eq!(filed[0]["state"], "unknown");
    assert_eq!(filed[0]["quarantined"], true);

    // 4. Control, normal grant: agent-a files the same
    // chat fact at Claimed — the ceiling change did not
    // narrow a grant that carries claimed.
    let (out, is_err) = c.call("file_fact", merge(
        pres(&a, "msx125-state-3", "2026-11-24T12:00:03Z"),
        json!({"text": "The studio rent is nine hundred dollars monthly", "scope": "scope-alpha", "date": "2026-01-17", "source_kind": "chat"}),
    ));
    assert!(!is_err, "normal-grant write failed: {out}");
    let filed = out["filed"].as_array().expect("filed list");
    assert_eq!(filed.len(), 1, "normal grant files exactly one: {out}");
    assert_eq!(filed[0]["state"], "claimed");

    // The store still verifies end to end after the
    // refusals (refusals are records, not corruption).
    let (ver, is_err) = c.call("verify", merge(
        pres(&a, "msx125-ver-1", "2026-11-24T12:00:04Z"),
        json!({"scope": "scope-alpha"}),
    ));
    assert!(!is_err, "verify failed: {ver}");
    assert_eq!(ver["ok"], true, "verify not ok: {ver}");

    c.shutdown();
}
