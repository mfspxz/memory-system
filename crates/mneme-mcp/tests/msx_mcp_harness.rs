//! Shared stdio harness for the MSX-105 / MSX-106 tests:
//! spawns the real mneme-mcp binary over a scratch store
//! and one read client, exactly as an agent client would
//! drive it (newline-delimited JSON-RPC 2.0 on stdio).
//! Test-only helper module: `mod msx_mcp_harness;`.

#![allow(dead_code)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

pub fn ws_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

pub fn run_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = ws_root()
        .join(".tmp")
        .join("msx-mcp-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn policy(scope: &str) -> Value {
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
                {"input": "op_requested", "op": "in", "threshold": ["read"]}]}
        ]
    })
}

fn chain(agent: &str) -> Value {
    json!([
        {"level": "org", "subject": "org-msx-test"},
        {"level": "human", "subject": "human-commitment-1"},
        {"level": "software", "subject": agent}
    ])
}

/// Write a single-client config whose manual catalog lives
/// in `manual_store_dir`; returns the config path.
pub fn write_config(run_dir: &PathBuf, manual_store_dir: &PathBuf) -> PathBuf {
    let cfg = json!({
        "store_dir": run_dir.join("store"),
        "manual_store_dir": manual_store_dir,
        "session_file": run_dir.join("session.json"),
        "actor": "mneme-mcp",
        "key_hex": "cd".repeat(32),
        "filter_max_chars": 4000,
        "boot_limits": {"max_manual_sections": 8, "max_section_bytes": 1024, "max_bundle_bytes": 16384},
        "manual_excerpt_bytes": 384,
        "manual_max_refs": 8,
        "conflict": {"duplicate_jaccard": 0.85, "conflict_floor": 0.5},
        "folders": {"folders": [
            {"name": "unfiled", "catch_all": true}
        ]},
        "writer": {
            "credential_name": "writer", "credential_namespace": "memory",
            "credential_value": "msx-test-writer-value",
            "scopes": ["scope-alpha"],
            "chain": chain("mneme-mcp-writer")
        },
        "clients": [
            {
                "name": "agent-a",
                "credential_name": "reader-a", "credential_namespace": "memory",
                "credential_value": "msx-test-a-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-a"),
                "policy": policy("scope-alpha")
            }
        ]
    });
    let path = run_dir.join("config.json");
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
    path
}

pub struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    pub handle: String,
}

impl Client {
    pub fn spawn(config: &PathBuf) -> Client {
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
        let mut handle = String::new();
        for _ in 0..200 {
            let fresh = std::fs::metadata(&session_path)
                .and_then(|m| m.modified())
                .map(|t| t >= started)
                .unwrap_or(false);
            if fresh {
                if let Ok(text) = std::fs::read_to_string(&session_path) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        // The session file names each client's
                        // grant handle; take the first string
                        // that looks like one.
                        if let Some(h) = find_handle(&v) {
                            handle = h;
                            break;
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            !handle.is_empty(),
            "server did not write a usable session file; stderr: {}",
            std::fs::read_to_string(&stderr_path).unwrap_or_default()
        );
        Client { child, stdin, stdout, next_id: 1, handle }
    }

    pub fn call(&mut self, tool: &str, args: Value) -> (Value, bool, String) {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                         "params": {"name": tool, "arguments": args}});
        let line = req.to_string();
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
        let mut resp = String::new();
        self.stdout.read_line(&mut resp).unwrap();
        let resp_v: Value = serde_json::from_str(&resp).expect("server response is JSON");
        let result = resp_v.get("result").cloned().unwrap_or(Value::Null);
        let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
        let text = result
            .get("content")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        (parsed, is_error, text)
    }

    pub fn shutdown(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}

fn find_handle(v: &Value) -> Option<String> {
    // The session file maps client name -> grant handle id.
    v.get("agent-a").and_then(|h| h.as_str()).map(|s| s.to_string())
}

pub fn pres(handle: &str, nonce: &str) -> Value {
    json!({"handle_id": handle, "nonce": nonce, "now_ms": now_ms(), "ts": "msx-ts"})
}

pub fn merge(mut a: Value, b: Value) -> Value {
    for (k, v) in b.as_object().unwrap() {
        a.as_object_mut().unwrap().insert(k.clone(), v.clone());
    }
    a
}
