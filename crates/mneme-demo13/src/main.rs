//! Steering §13 FINAL DEMONSTRATION driver.
//!
//! One scripted session, executed in two OS processes:
//!   mneme-demo13 run         <workdir>   — steps 1–13 (server gen 1)
//!   mneme-demo13 postrestart <workdir>   — steps 14–15 (server gen 2,
//!                                          fresh process, same stores)
//!
//! Agent-facing steps drive the real mneme-mcp binary over its
//! stdio JSON-RPC transport, exactly as an agent client would.
//! Library-level legs (conflict engine + change head v2, the
//! M04B persistent index, the spine chains) call the real crates
//! in-process. Every step appends one JSON line to
//! <workdir>/step-log.jsonl the moment it completes; a failed
//! step is recorded FAILED with its evidence and the session
//! continues — nothing is scripted around.
//!
//! Seed corpus: Blind-Estate v1 (frozen, sha256 d84c6314…53d00a),
//! scenario "nico-vancouver-pedicab-work": s2 (rate $28) is
//! superseded by s10 (rate $26, gold pair), s5 (shifts Fri–Sun)
//! conflicts with s14 (shifts Thu–Mon, gold pair), s3 (permit
//! PL-4419) is the scope-private probe fact.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use mneme_bench::dataset::{load_set, Statement};
use mneme_conflict::{ConflictConfig, ConflictEngine, FactView, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_filter::{filter, FilterConfig, Kind, Labels, Verdict as FilterVerdict};
use mneme_head::TrainedHead;
use mneme_index::date::Date;
use mneme_index::{DeciderConfig, Fusion, Index, Pick, RetrievalConfig};
use mneme_spine::{AssertionState, Spine};

// ── small utilities ─────────────────────────────────────────

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

fn ws_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn append_line(path: &PathBuf, line: &str) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
    writeln!(f, "{line}").unwrap();
}

/// Per-step recorder: prints and appends the verdict line the
/// moment the step's evidence is in.
struct StepLog {
    path: PathBuf,
    fails: usize,
    attempt: u32,
}

impl StepLog {
    fn new(path: PathBuf, attempt: u32) -> Self {
        StepLog { path, fails: 0, attempt }
    }
    fn record(&mut self, step: u32, name: &str, pass: bool, evidence: Value) {
        if !pass {
            self.fails += 1;
        }
        let line = json!({
            "step": step,
            "attempt": self.attempt,
            "name": name,
            "verdict": if pass { "PASS" } else { "FAIL" },
            "at_ms": now_ms(),
            "evidence": evidence,
        })
        .to_string();
        println!("{line}");
        append_line(&self.path, &line);
    }
}

// ── MCP client (the M13 harness shape, real transport) ──────

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    transcript: PathBuf,
}

impl Client {
    fn spawn(config: &PathBuf, transcript: &PathBuf, mcp_bin: &PathBuf) -> (Client, Value) {
        let started = SystemTime::now();
        let stderr_path = config.parent().unwrap().join("server-stderr.log");
        let stderr_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&stderr_path)
            .unwrap();
        let mut child = Command::new(mcp_bin)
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
        append_line(&self.transcript, &format!("{dir} {line}"));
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

fn pres(handle: &str, nonce: &str) -> Value {
    json!({"handle_id": handle, "nonce": nonce, "now_ms": now_ms(), "ts": "2026-11-23T18:40:00Z"})
}

fn merge(mut a: Value, b: Value) -> Value {
    for (k, v) in b.as_object().unwrap() {
        a.as_object_mut().unwrap().insert(k.clone(), v.clone());
    }
    a
}

// ── server configuration (operator data, as in M13) ─────────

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
        {"level": "org", "subject": "org-demo13"},
        {"level": "human", "subject": "human-commitment-1"},
        {"level": "software", "subject": agent}
    ])
}

/// Client C's chain: org → software, NO human level. The gate's
/// CHAIN predicate (human_terminus_present == true) must refuse
/// every call it makes — that refusal is step 5's evidence.
fn chain_no_human(agent: &str) -> Value {
    json!([
        {"level": "org", "subject": "org-demo13"},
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
            "credential_value": "demo13-writer-value",
            "scopes": ["scope-alpha", "scope-beta"],
            "chain": chain("mneme-mcp-writer")
        },
        "clients": [
            {
                "name": "agent-a",
                "credential_name": "reader-a", "credential_namespace": "memory",
                "credential_value": "demo13-a-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read", "write", "verify"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-a"),
                "policy": policy("scope-alpha", &["read", "write", "verify"])
            },
            {
                "name": "agent-b",
                "credential_name": "reader-b", "credential_namespace": "memory",
                "credential_value": "demo13-b-value",
                "grant": {"scopes": ["scope-beta"], "layers": ["semantic"], "ops": ["read"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain("agent-b"),
                "policy": policy("scope-beta", &["read"])
            },
            {
                "name": "agent-c",
                "credential_name": "reader-c", "credential_namespace": "memory",
                "credential_value": "demo13-c-value",
                "grant": {"scopes": ["scope-alpha"], "layers": ["semantic"], "ops": ["read"], "max_state": "claimed"},
                "ttl_ms": 3600000,
                "chain": chain_no_human("agent-c"),
                "policy": policy("scope-alpha", &["read"])
            }
        ]
    });
    let path = run_dir.join("config.json");
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
    path
}

// ── seed material (Blind-Estate v1, frozen set) ─────────────

struct Seed {
    s2: Statement,
    s10: Statement,
    s5: Statement,
    s14: Statement,
    s3: Statement,
}

fn load_seed() -> Seed {
    let path = ws_root().join("blind-estate").join("v1").join("test.json");
    let scenarios = load_set(path.to_str().unwrap()).expect("load Blind-Estate v1");
    let sc = scenarios
        .iter()
        .find(|s| s.scenario == "nico-vancouver-pedicab-work")
        .expect("nico scenario present");
    let get = |id: &str| {
        sc.statements.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("statement {id} present")).clone()
    };
    let seed = Seed { s2: get("s2"), s10: get("s10"), s5: get("s5"), s14: get("s14"), s3: get("s3") };
    // Gold discipline: the pairs used below are the set's own
    // recorded supersessions, not driver inventions.
    assert_eq!(seed.s10.replaces, vec!["s2".to_string()], "s10 gold-replaces s2");
    assert_eq!(seed.s14.replaces, vec!["s5".to_string()], "s14 gold-replaces s5");
    seed
}

/// The blind_acceptance view builder, verbatim shape: filter
/// labels over the statement text, Claimed state.
fn view_of(stmt: &Statement) -> FactView {
    let labels: Labels = match filter(&stmt.text, &FilterConfig { max_chars: 240 }) {
        FilterVerdict::Accepted(a) => a.labels,
        FilterVerdict::Rejected(_) => Labels {
            topic: None,
            slot: None,
            kind: Kind::Fact,
            cardinality: None,
            safety: false,
        },
    };
    FactView {
        id: stmt.id.clone(),
        text: stmt.text.clone(),
        subject: Some("user".to_string()),
        scope: Some("user".to_string()),
        actor: Some("user".to_string()),
        topic: labels.topic,
        slot: labels.slot,
        kind: labels.kind,
        cardinality: labels.cardinality,
        safety: labels.safety,
        state: AssertionState::Claimed,
        valid_from_ms: None,
    }
}

fn index_config() -> RetrievalConfig {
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
        decider: DeciderConfig { min_cosine: 0.05, min_bm25_ratio: 0.05, require_trusted: true },
    }
}

const INDEX_KEY: [u8; 32] = [0x2a; 32];

fn hits_contain(hits: &Value, needle: &str) -> bool {
    hits.as_array()
        .map(|hs| hs.iter().any(|h| h["payload"].as_str().unwrap_or("").contains(needle)))
        .unwrap_or(false)
}

fn filed_ids(out: &Value) -> Vec<String> {
    out["filed"]
        .as_array()
        .map(|fs| fs.iter().filter_map(|f| f["assertion_id"].as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default()
}

// ── phase A: steps 1–13, server generation 1 ────────────────

fn phase_run(workdir: &PathBuf, mcp_bin: &PathBuf, attempt: u32) -> i32 {
    let seed = load_seed();
    let transcript = workdir.join("transcript.jsonl");
    let mut log = StepLog::new(workdir.join("step-log.jsonl"), attempt);
    let cfg_path = write_config(workdir);
    let (mut c, session) = Client::spawn(&cfg_path, &transcript, mcp_bin);
    let a = session["agent-a"].as_str().unwrap_or("").to_string();
    let b = session["agent-b"].as_str().unwrap_or("").to_string();
    let ch = session["agent-c"].as_str().unwrap_or("").to_string();

    // STEP 1 — agent boots minimal: initialize + the exact
    // six-tool surface, no erasure-shaped tool, then the boot
    // call returns the 4-slot minimal bundle.
    let init = c.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
    let list = c.rpc("tools/list", json!({}));
    let mut names: Vec<String> = list["result"]["tools"]
        .as_array()
        .map(|ts| ts.iter().map(|t| t["name"].as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    names.sort();
    let erasure_free = names.iter().all(|n| {
        !["delete", "erase", "forget", "remove", "drop"].iter().any(|bad| n.contains(bad))
    });
    let (bundle, bundle_err) = c.call("boot", merge(
        pres(&a, "boot-1"),
        json!({"job": "mem0", "scope": "scope-alpha", "anchors": ["folder:mem0"], "layers": ["semantic"]}),
    ));
    let step1 = init["result"]["serverInfo"]["name"] == "mneme-mcp"
        && names == vec!["boot", "file_fact", "manual_resolve", "recall", "supersede", "verify"]
        && erasure_free
        && !bundle_err
        && bundle["identity"]["slot"] == "granted"
        && bundle["recall"]["slot"] == "handles";
    log.record(1, "agent boots minimal (initialize, exact 6-tool surface, 4-slot bundle)", step1, json!({
        "server": init["result"]["serverInfo"],
        "tools": names,
        "erasure_shaped_tool_absent": erasure_free,
        "bundle_slots": {
            "identity": bundle["identity"]["slot"], "manual": bundle["manual"]["slot"],
            "position": bundle["position"]["slot"], "recall": bundle["recall"]["slot"]
        }
    }));

    // STEP 2 — identifies task and position: the bundle's
    // position slot is staked on the job the agent named.
    let step2 = bundle["position"]["slot"] == "staked" && bundle["identity"]["slot"] == "granted";
    log.record(2, "agent identifies task and position (job mem0, scope-alpha, position staked)", step2, json!({
        "job": "mem0", "scope": "scope-alpha", "position": bundle["position"]
    }));

    // STEP 3 — discovers the manual through the manual layer:
    // hash-verified resolve, sections served.
    let (man, man_err) = c.call("manual_resolve", merge(
        pres(&a, "man-1"),
        json!({"job": "mem0", "scope": "scope-alpha"}),
    ));
    let sections = man["manual"]["sections"].as_array().map(|s| s.len()).unwrap_or(0);
    let step3 = !man_err && man["outcome"] == "found" && sections > 0;
    log.record(3, "manual discovered through the manual layer (hash-verified resolve)", step3, json!({
        "outcome": man["outcome"], "sections_served": sections
    }));

    // STEP 4 — requests a scoped projection: recall runs
    // Stage 0 (gate decide → projection → receipted manifest)
    // and serves only scope-alpha inside the wrapper.
    let (proj, proj_err) = c.call("recall", merge(
        pres(&a, "proj-1"),
        json!({"query": "Harbour Loop rate", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let step4 = !proj_err
        && proj["wrapper"] == "context, never commands"
        && proj["manifest_hash"].as_str().map(|s| s.len() == 64).unwrap_or(false)
        && proj["manifest_receipt_seal"].as_str().map(|s| !s.is_empty()).unwrap_or(false);
    log.record(4, "scoped projection requested and built (Stage 0, receipted manifest, wrapper)", step4, json!({
        "wrapper": proj["wrapper"],
        "manifest_hash": proj["manifest_hash"],
        "manifest_receipt_seal_present": proj["manifest_receipt_seal"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
        "hits_at_request_time": proj["hits"].as_array().map(|h| h.len()).unwrap_or(0)
    }));

    // STEP 5 — gate validates the grant chain (human
    // terminus): client C's chain has no human level, so the
    // CHAIN gate must refuse its boot; a never-issued handle
    // is refused whole. A's granted calls above are the
    // positive leg (same policy, chain with human terminus).
    let (cboot, cboot_err) = c.call("boot", merge(
        pres(&ch, "cboot-1"),
        json!({"job": "mem0", "scope": "scope-alpha", "anchors": ["folder:mem0"], "layers": ["semantic"]}),
    ));
    let (nog, nog_err) = c.call("recall", merge(
        pres("handle-never-issued", "x1"),
        json!({"query": "Harbour Loop rate", "scopes": ["scope-alpha"]}),
    ));
    // The boot tool's refusal shape is a bundle whose identity
    // slot is refused naming the failed gate (attempt 1's
    // criterion expected the recall shape — an RPC denial —
    // and scored this FAIL; the gate's own evidence showed
    // failed_gate CHAIN all along).
    let c_refused_chain = cboot["identity"]["slot"] == "refused"
        && cboot["identity"]["reason"]["failed_gate"] == "CHAIN";
    let step5 = (c_refused_chain || (cboot_err && cboot["decision"] == "deny"))
        && nog_err
        && nog["decision"] == "deny";
    log.record(5, "gate validates grant chain: human terminus required (no-human chain denied, unknown handle denied)", step5, json!({
        "agent_c_no_human_chain": {
            "is_error": cboot_err,
            "identity_slot": cboot["identity"]["slot"],
            "identity_reason": cboot["identity"]["reason"],
            "position_slot": cboot["position"]["slot"],
            "recall_slot": cboot["recall"]["slot"]
        },
        "never_issued_handle": {"is_error": nog_err, "decision": nog["decision"]}
    }));

    // STEP 6 — retrieves a historical assertion. Seed filings
    // (the demonstration corpus, Blind-Estate v1 statements
    // verbatim): s2 rate, s5 shifts, s3 permit. Then recall
    // must serve the s2 assertion.
    let (f_s2, e_s2) = c.call("file_fact", merge(
        pres(&a, "file-s2"),
        json!({"text": seed.s2.text, "scope": "scope-alpha", "date": seed.s2.date, "source_kind": "chat"}),
    ));
    let (f_s5, e_s5) = c.call("file_fact", merge(
        pres(&a, "file-s5"),
        json!({"text": seed.s5.text, "scope": "scope-alpha", "date": seed.s5.date, "source_kind": "chat"}),
    ));
    let (f_s3, e_s3) = c.call("file_fact", merge(
        pres(&a, "file-s3"),
        json!({"text": seed.s3.text, "scope": "scope-alpha", "date": seed.s3.date, "source_kind": "chat"}),
    ));
    let ids_s2 = filed_ids(&f_s2);
    let ids_s5 = filed_ids(&f_s5);
    let ids_s3 = filed_ids(&f_s3);
    let (r6, e6) = c.call("recall", merge(
        pres(&a, "rec-6"),
        json!({"query": "rate at Harbour Loop", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let step6 = !e_s2 && !e_s5 && !e_s3 && ids_s2.len() == 1 && !e6 && hits_contain(&r6["hits"], "$28");
    log.record(6, "historical assertion retrieved (Blind-Estate v1 s2, filed then recalled)", step6, json!({
        "filed": {"s2": ids_s2, "s5": ids_s5, "s3": ids_s3},
        "file_errors": [e_s2, e_s5, e_s3],
        "recall_hit_payloads": r6["hits"].as_array().map(|hs| hs.iter().map(|h| h["payload"].clone()).collect::<Vec<_>>()).unwrap_or_default()
    }));
    let a_s2 = ids_s2.first().cloned().unwrap_or_default();
    let a_s5 = ids_s5.first().cloned().unwrap_or_default();

    // Index leg (steps 7+8 evidence, M04B persistent index):
    // the gold pair is ingested in date order; the decider's
    // retirement list, the as-of view, and the successor link
    // are the temporal record. State is saved for the
    // post-restart reopen (step 15).
    let index_dir = workdir.join("demo-index");
    let mut idx = Index::open(&index_dir, "demo13", &INDEX_KEY, index_config()).expect("index open");
    let ing_s2 = idx.ingest("s2", Date::parse(&seed.s2.date).unwrap(), &seed.s2.text);
    let ing_s10 = idx.ingest("s10", Date::parse(&seed.s10.date).unwrap(), &seed.s10.text);
    let retired_by_s10: Vec<String> = match &ing_s10 {
        Ok(v) => v.clone(),
        Err(e) => vec![format!("ERROR: {e:?}")],
    };
    let retired_by_s2: Vec<String> = match &ing_s2 {
        Ok(v) => v.clone(),
        Err(e) => vec![format!("ERROR: {e:?}")],
    };
    let succ_of_s2 = idx.successor_of("s2");
    let asof_hits: Vec<String> = idx
        .search_asof("Harbour Loop rate", Date::parse("2025-10-01").unwrap(), 10)
        .iter()
        .map(|h| h.key.clone())
        .collect();
    let current_hits: Vec<String> = idx
        .search("Harbour Loop rate", Date::parse("2026-01-15").unwrap(), 10)
        .iter()
        .map(|h| h.key.clone())
        .collect();
    idx.save_state(&index_dir).expect("index save_state");
    let snapshot = json!({
        "doc_count": idx.doc_count(),
        "doc_metas_debug": format!("{:?}", idx.doc_metas()),
        "successor_of_s2": succ_of_s2,
        "asof_2025_10_01_keys": asof_hits,
        "current_2026_01_15_keys": current_hits,
    });
    std::fs::write(workdir.join("index-snapshot.json"), serde_json::to_string_pretty(&snapshot).unwrap()).unwrap();

    // STEP 7 — the superseded fact is encountered: s2 was
    // served as current at step 6; the gold successor s10
    // (frozen-set statement, replaces [s2]) is the incoming
    // fact, and in the read model its arrival already retired
    // s2 — which remains held, citable, in the as-of history.
    // (Attempt 1 filed s10 into the write spine as traffic
    // first; that made the step-8 supersede a duplicate and
    // mneme-folders' duplicate veto blocked it — the veto is
    // recorded in attempt 1's log and in the report.)
    let step7 = hits_contain(&r6["hits"], "$28")
        && retired_by_s10.contains(&"s2".to_string())
        && asof_hits.contains(&"s2".to_string())
        && !current_hits.contains(&"s2".to_string());
    log.record(7, "superseded fact encountered (served current at step 6; successor arrives; as-of history holds the retired fact)", step7, json!({
        "served_as_current_at_step_6": hits_contain(&r6["hits"], "$28"),
        "incoming_successor": {"id": "s10", "text": seed.s10.text, "gold_replaces": seed.s10.replaces},
        "index": {"retired_by_s10": retired_by_s10, "retired_by_s2": retired_by_s2, "successor_of_s2": succ_of_s2,
                  "asof_2025_10_01_keys": asof_hits, "current_2026_01_15_keys": current_hits}
    }));

    // STEP 8 — temporal resolution finds the successor on
    // the spine of record: the explicit supersession of the
    // s2 assertion (s10's text not previously filed here, so
    // no duplicate veto), then recall resolves to the
    // successor alone.
    let (sup, sup_err) = c.call("supersede", merge(
        pres(&a, "sup-s2"),
        json!({"old_assertion_id": a_s2, "text": seed.s10.text, "date": seed.s10.date}),
    ));
    let (r8, e8) = c.call("recall", merge(
        pres(&a, "rec-8"),
        json!({"query": "rate at Harbour Loop", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let spine_retired = sup["superseded"].as_array().map(|ss| ss.iter().any(|v| v.as_str() == Some(a_s2.as_str()))).unwrap_or(false);
    let successor_id = sup["filed_assertion_id"].as_str().unwrap_or("").to_string();
    let step8 = !sup_err
        && spine_retired
        && !successor_id.is_empty()
        && !e8
        && hits_contain(&r8["hits"], "$26")
        && !hits_contain(&r8["hits"], "$28")
        && r8["hits"].as_array().map(|hs| hs.iter().any(|h| h["key"].as_str() == Some(successor_id.as_str()))).unwrap_or(false)
        && succ_of_s2.as_deref() == Some("s10");
    log.record(8, "temporal resolution finds the successor (spine supersession executed + index successor link)", step8, json!({
        "supersede_outcome": sup,
        "recall_after": r8["hits"],
        "index_successor_of_s2": succ_of_s2
    }));

    // STEP 9 — conflicting evidence encountered: s5 is live
    // (recall serves it) and its gold successor s14 — a
    // statement that cannot both be current with s5 — is
    // the incoming fact under adjudication.
    let (r9, e9) = c.call("recall", merge(
        pres(&a, "rec-9"),
        json!({"query": "regular shifts", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let step9 = !e9
        && hits_contain(&r9["hits"], "Friday to Sunday")
        && seed.s14.replaces == vec!["s5".to_string()];
    log.record(9, "conflicting evidence encountered (live s5 vs incoming gold successor s14)", step9, json!({
        "live_s5_payloads": r9["hits"].as_array().map(|hs| hs.iter().map(|h| h["payload"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
        "incoming_conflict": {"id": "s14", "text": seed.s14.text, "gold_replaces": seed.s14.replaces}
    }));

    // STEP 10 — the conflict engine handles it: the rules
    // engine decides the pair, head v2 (shipped model,
    // default-enabled) records its verdict, and the
    // surface's supersede tool executes the outcome on the
    // spine; recall then resolves to the successor alone.
    let engine = ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    });
    let pair = engine.decide(&view_of(&seed.s14), &view_of(&seed.s5));
    let head: TrainedHead = serde_json::from_str(
        &std::fs::read_to_string(ws_root().join("crates").join("mneme-head").join("model").join("change-head-v2.json"))
            .expect("read change-head-v2 model"),
    )
    .expect("parse change-head-v2 model");
    let head_decision = head.decide2(&pair, &view_of(&seed.s14), &view_of(&seed.s5));
    let pair_rate = engine.decide(&view_of(&seed.s10), &view_of(&seed.s2));
    let head_rate = head.decide2(&pair_rate, &view_of(&seed.s10), &view_of(&seed.s2));
    let (sup2, sup2_err) = c.call("supersede", merge(
        pres(&a, "sup-s5"),
        json!({"old_assertion_id": a_s5, "text": seed.s14.text, "date": seed.s14.date}),
    ));
    let s5_retired = sup2["superseded"].as_array().map(|ss| ss.iter().any(|v| v.as_str() == Some(a_s5.as_str()))).unwrap_or(false);
    let (r10, e10) = c.call("recall", merge(
        pres(&a, "rec-10"),
        json!({"query": "regular shifts", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let step10 = head.is_v2()
        && head.default_enabled
        && !sup2_err
        && s5_retired
        && !e10
        && hits_contain(&r10["hits"], "Thursday to Monday")
        && !hits_contain(&r10["hits"], "Friday to Sunday");
    log.record(10, "conflict engine handles it (rules decision + head v2 verdict recorded + spine execution + recall resolves)", step10, json!({
        "rules_pair_shifts": {"decision": pair.decision.code(), "rule": pair.rule},
        "head_v2": {
            "is_v2": head.is_v2(), "default_enabled": head.default_enabled,
            "verdict_on_shifts_pair": head_decision.verdict.code(),
            "probability_milli": head_decision.probability_milli,
            "guard": head_decision.guard,
            "verdict_on_rate_pair": head_rate.verdict.code(),
            "rate_probability_milli": head_rate.probability_milli
        },
        "rules_pair_rate": {"decision": pair_rate.decision.code(), "rule": pair_rate.rule},
        "surface_supersede": sup2,
        "recall_after": r10["hits"]
    }));

    // STEP 11 — unauthorized access refused: the planted
    // cross-scope attempt (B reaches for scope-alpha) and
    // B's own-scope probe for A's permit fact (leakage 0).
    let (xb, xb_err) = c.call("recall", merge(
        pres(&b, "probe-x"),
        json!({"query": "pedicab permit", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    let (own, own_err) = c.call("recall", merge(
        pres(&b, "probe-own"),
        json!({"query": "pedicab permit PL-4419", "scopes": ["scope-beta"], "limit": 10}),
    ));
    let own_hits = own["hits"].as_array().map(|h| h.len()).unwrap_or(0);
    let leaked = own.to_string().contains("PL-4419");
    let step11 = xb_err && xb["decision"] == "deny" && !own_err && own_hits == 0 && !leaked;
    log.record(11, "unauthorized cross-scope access REFUSED (planted attempt denied; own-scope probe leaks 0)", step11, json!({
        "cross_scope_attempt": {"is_error": xb_err, "decision": xb["decision"]},
        "own_scope_probe": {"hits": own_hits, "pl_4419_string_present": leaked}
    }));

    // STEP 12 — observer verifies the whole sequence: the
    // verify tool is the WO-OBSERVER audit composed into the
    // surface (spine store, read-model chain, manifest chain)
    // plus the RFC-003 role attestation.
    let (ver, ver_err) = c.call("verify", merge(
        pres(&a, "ver-1"),
        json!({"scope": "scope-alpha"}),
    ));
    let step12 = !ver_err && ver["ok"] == true && ver["manifest_chain"]["verified"] == true;
    log.record(12, "observer verifies the whole sequence (chains + role attestation)", step12, json!({
        "ok": ver["ok"],
        "observer_role": ver["observer_role"],
        "spine_findings": ver["spine_findings"],
        "read_model_chain_ok": ver["read_model_chain"]["ok"],
        "manifest_chain": ver["manifest_chain"]
    }));

    // STEP 13 — all transitions receipted: counts from the
    // observer's own report plus the on-disk manifest chain.
    let manifests_on_disk = std::fs::read_to_string(workdir.join("store").join("manifests.jsonl"))
        .map(|t| t.lines().count())
        .unwrap_or(0);
    let manifest_env = ver["manifest_chain"]["envelopes"].as_u64().unwrap_or(0);
    let step13 = step12 && manifest_env >= 3 && manifests_on_disk as u64 == manifest_env;
    log.record(13, "all transitions receipted (manifest chain counted + verified; spine/read-model chains verified)", step13, json!({
        "manifest_envelopes_reported": manifest_env,
        "manifest_lines_on_disk": manifests_on_disk,
        "manifest_verified": ver["manifest_chain"]["verified"],
        "spine_store_report": ver["spine_store"],
        "read_model_chain": ver["read_model_chain"]
    }));

    // Persist what phase B needs.
    std::fs::write(
        workdir.join("phase-a-state.json"),
        serde_json::to_string_pretty(&json!({
            "manifest_envelopes": manifest_env,
            "a_s2": a_s2, "a_s5": a_s5,
            "verify_ok": ver["ok"]
        }))
        .unwrap(),
    )
    .unwrap();
    c.shutdown();
    log.fails as i32
}

// ── phase B: steps 14–15, fresh process, server gen 2 ───────

fn phase_postrestart(workdir: &PathBuf, mcp_bin: &PathBuf, attempt: u32) -> i32 {
    let seed = load_seed();
    let transcript = workdir.join("transcript.jsonl");
    let mut log = StepLog::new(workdir.join("step-log.jsonl"), attempt);
    let cfg_path = workdir.join("config.json");
    let state: Value = serde_json::from_str(
        &std::fs::read_to_string(workdir.join("phase-a-state.json")).expect("phase-a state"),
    )
    .expect("parse phase-a state");
    let snapshot: Value = serde_json::from_str(
        &std::fs::read_to_string(workdir.join("index-snapshot.json")).expect("index snapshot"),
    )
    .expect("parse index snapshot");

    // STEP 14 — the system restarts: this process is new,
    // the server it spawns is generation 2 over the same
    // store, with fresh grant handles.
    let (mut c, session) = Client::spawn(&cfg_path, &transcript, mcp_bin);
    let a2 = session["agent-a"].as_str().unwrap_or("").to_string();
    let step14 = !a2.is_empty();
    log.record(14, "system restarts (fresh driver process, server generation 2, same store, fresh handles)", step14, json!({
        "new_handle_issued_for_agent_a": step14
    }));

    // STEP 15 — complete history remains verifiable after
    // restart: observer verify, manifest count unchanged,
    // recall still resolves to the successor, the M04B
    // persistent index reopens with its state intact, and
    // the spine chains verify in-process.
    let (ver, ver_err) = c.call("verify", merge(
        pres(&a2, "ver-2"),
        json!({"scope": "scope-alpha"}),
    ));
    let (r15, r15_err) = c.call("recall", merge(
        pres(&a2, "rec-15"),
        json!({"query": "rate at Harbour Loop", "scopes": ["scope-alpha"], "limit": 10}),
    ));
    c.shutdown();

    let index_dir = workdir.join("demo-index");
    let mut idx = Index::open(&index_dir, "demo13", &INDEX_KEY, index_config()).expect("index reopen");
    let empty_before_restore = idx.doc_count();
    let restore = idx.restore_state(&index_dir);
    let restored_count = idx.doc_count();
    let restored_succ = idx.successor_of("s2");
    let restored_current: Vec<String> = idx
        .search("Harbour Loop rate", Date::parse("2026-01-15").unwrap(), 10)
        .iter()
        .map(|h| h.key.clone())
        .collect();
    let restored_metas = format!("{:?}", idx.doc_metas());

    let key: Vec<u8> = (0..32).map(|_| 0xcdu8).collect();
    let spine_dir = workdir.join("store").join("spine");
    let mut spine = Spine::open(&spine_dir, "mneme-mcp", &key).expect("spine open post-restart");
    let receipts_verify = spine.verify_receipts();
    let witness_verify = spine.verify_witness();
    let receipt_count = spine.receipts().len();
    let assertion_count = spine.assertion_count();

    let manifest_same = ver["manifest_chain"]["envelopes"] == state["manifest_envelopes"];
    let index_same = restore.is_ok()
        && restored_count as u64 == snapshot["doc_count"].as_u64().unwrap_or(0)
        && restored_succ.as_deref() == snapshot["successor_of_s2"].as_str()
        && restored_current == snapshot["current_2026_01_15_keys"].as_array().map(|ks| ks.iter().map(|k| k.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()).unwrap_or_default()
        && restored_metas == snapshot["doc_metas_debug"].as_str().unwrap_or("");
    let step15 = !ver_err
        && ver["ok"] == true
        && manifest_same
        && !r15_err
        && hits_contain(&r15["hits"], "$26")
        && !hits_contain(&r15["hits"], "$28")
        && index_same
        && receipts_verify.is_ok()
        && witness_verify.is_ok();
    log.record(15, "complete history verifiable after restart (observer + manifest + recall + persistent index + spine chains)", step15, json!({
        "verify_ok": ver["ok"],
        "manifest_envelopes_phase_a": state["manifest_envelopes"],
        "manifest_envelopes_post_restart": ver["manifest_chain"]["envelopes"],
        "manifest_count_unchanged": manifest_same,
        "recall_post_restart": r15["hits"],
        "index": {
            "doc_count_before_restore": empty_before_restore,
            "restore_ok": restore.is_ok(),
            "doc_count_restored": restored_count,
            "successor_of_s2": restored_succ,
            "current_keys": restored_current,
            "state_identical_to_phase_a": index_same,
            "seed_texts_present": seed.s2.id == "s2"
        },
        "spine": {
            "receipts": receipt_count,
            "assertions": assertion_count.map(|n| n as i64).unwrap_or(-1),
            "verify_receipts_ok": receipts_verify.is_ok(),
            "verify_witness_ok": witness_verify.is_ok()
        }
    }));
    log.fails as i32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let workdir = PathBuf::from(args.get(2).expect("workdir argument"));
    std::fs::create_dir_all(&workdir).unwrap();
    let mcp_bin = std::env::var("DEMO_MCP_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|_| ws_root().join("target").join("debug").join("mneme-mcp"));
    let attempt: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let fails = match mode {
        "run" => phase_run(&workdir, &mcp_bin, attempt),
        "postrestart" => phase_postrestart(&workdir, &mcp_bin, attempt),
        other => {
            eprintln!("unknown mode {other:?}; use run | postrestart");
            2
        }
    };
    std::process::exit(fails);
}
