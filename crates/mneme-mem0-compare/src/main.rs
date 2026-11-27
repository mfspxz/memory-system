//! WO-M15 comparator driver.
//!
//! Files Blind-Estate v1 into the Mem0 **agent account** (the key in
//! `~/.mem0/config.json`, created by `mem0 init --agent`) through
//! org-039 (`ref-mem0-client`), then runs the set's questions as
//! searches and scores them with `mneme-bench`'s own scorer, so the
//! Mem0 column is computed by exactly the code that computed every
//! other column on the harness.
//!
//! Protocol (SPEC §5.1.5, bleed-free): one fact per add call, in
//! date order, per scenario. Each scenario is its own scope —
//! `user_id = "blind-estate-v1"`, `run_id = <scenario slug>` — the
//! Mem0 analogue of the harness's fresh system per scenario.
//! Statements carry `metadata {scenario, stmt_id, stmt_date}` so the
//! provenance of every extracted memory is auditable after the fact.
//!
//! Subcommands: `probe` (run-scope isolation check, run first),
//! `file`, `wait` (extraction settle poll), `search`, `score`
//! (offline; maps returned memories back to statement ids and
//! writes the harness-shaped result file).
//!
//! The API key is read from the CLI config at runtime and spent
//! only into org-039's key type. It is never printed and never
//! written to any state file. A 429 or a plan/quota-shaped HTTP
//! error stops the run (exit 3); transport errors get at most two
//! retries per call, then the run stops (exit 4).

use mneme_bench::dataset::{ingest_order, load_set, replaced_ever, truth_pairs, Question, Scenario};
use mneme_bench::runner::score_question;
use ref_mem0_client::{
    AddRequest, ApiVersion, JsonlFileSink, ListRequest, Mem0ApiKey, Mem0Client, Mem0Config,
    Mem0Error, MemoryRecord, Message, Scope, SearchRequest,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

const USER_ID: &str = "blind-estate-v1";
const SET_PATH: &str = "/home/hatch/workspace/memory-system/blind-estate/v1/test.json";
const RESULTS_PATH: &str =
    "/home/hatch/workspace/memory-system/results/estate-v1_mem0_question.json";
const MAPPING_PATH: &str =
    "/home/hatch/workspace/memory-system/results/estate-v1_mem0_mapping.jsonl";

type Client = Mem0Client<ref_https_transport::HostTransport, JsonlFileSink>;

fn state_dir() -> PathBuf {
    let p = PathBuf::from("/home/hatch/workspace/memory-system/mem0-compare-state");
    std::fs::create_dir_all(&p).expect("create state dir");
    p
}

fn make_client() -> Client {
    let cfg_path = std::env::var("MEM0_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/home/hatch/.mem0/config.json"));
    let raw = std::fs::read_to_string(&cfg_path)
        .unwrap_or_else(|e| panic!("read mem0 config {}: {e}", cfg_path.display()));
    let v: serde_json::Value = serde_json::from_str(&raw).expect("parse mem0 config");
    let key = v
        .pointer("/platform/api_key")
        .and_then(|k| k.as_str())
        .filter(|s| !s.is_empty())
        .expect("platform.api_key present in mem0 config")
        .to_string();
    let base = v
        .pointer("/platform/base_url")
        .and_then(|b| b.as_str())
        .unwrap_or("https://api.mem0.ai")
        .to_string();
    let config = Mem0Config::new(base, ApiVersion::V1, 120_000, 4_194_304);
    let sink = JsonlFileSink::new(state_dir().join("receipts.jsonl"));
    Mem0Client::host(config, Mem0ApiKey::new(key), sink)
}

/// Stop conditions shared by every live phase. Returns `Some(code)`
/// when the run must stop now.
fn stop_code(e: &Mem0Error) -> Option<i32> {
    match e {
        Mem0Error::RateLimited { .. } => Some(3),
        Mem0Error::Http { status, .. } if *status == 403 || *status == 429 => Some(3),
        _ => None,
    }
}

/// One call with the transport-retry discipline: a 429 / quota
/// shape stops immediately; a transport failure retries at most
/// twice; anything else is returned to the caller.
fn call<T>(what: &str, mut f: impl FnMut() -> Result<T, Mem0Error>) -> Result<T, i32> {
    let mut transport_retries = 0;
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => {
                if let Some(code) = stop_code(&e) {
                    eprintln!("STOP ({what}): {e}");
                    return Err(code);
                }
                if matches!(e, Mem0Error::Transport(_)) && transport_retries < 2 {
                    transport_retries += 1;
                    eprintln!("retry {transport_retries}/2 ({what}): {e}");
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
                eprintln!("FAIL ({what}): {e}");
                return Err(4);
            }
        }
    }
}

fn append_jsonl(path: &Path, value: &serde_json::Value) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open jsonl for append");
    writeln!(f, "{value}").expect("append jsonl line");
}

fn read_jsonl(path: &Path) -> Vec<serde_json::Value> {
    if !path.exists() {
        return Vec::new();
    }
    std::fs::read_to_string(path)
        .expect("read jsonl")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("parse jsonl line"))
        .collect()
}

fn scope_for(scenario: &str) -> Scope {
    Scope::user(USER_ID).with_run(scenario)
}

// ---------------------------------------------------------------------
// probe — does run_id isolate extraction + reads inside one user_id?
// ---------------------------------------------------------------------

fn probe(client: &Client) -> i32 {
    let a = Scope::user(USER_ID).with_run("probe-a");
    let b = Scope::user(USER_ID).with_run("probe-b");
    let add = |scope: &Scope, text: &str, run: &str, sid: &str| {
        call("probe add", || {
            client.add(
                &AddRequest::new(vec![Message::user(text)], scope.clone()).metadata(
                    serde_json::json!({"scenario": run, "stmt_id": sid, "probe": true}),
                ),
            )
        })
    };
    if let Err(c) = add(
        &a,
        "Probe statement alpha: the harbour tour rate is 28 dollars an hour.",
        "probe-a",
        "pa1",
    ) {
        return c;
    }
    if let Err(c) = add(
        &b,
        "Probe statement beta: the harbour tour rate is 35 dollars an hour.",
        "probe-b",
        "pb1",
    ) {
        return c;
    }
    println!("probe: 2 adds accepted, polling for extraction to settle");

    // Settle: user-wide list count stable across two polls, or 10
    // polls at 15 s. List calls are the readiness instrument.
    let user_scope = Scope::user(USER_ID);
    let mut last: Option<usize> = None;
    let mut settled = false;
    for i in 0..10 {
        std::thread::sleep(Duration::from_secs(15));
        let n = match call("probe list", || {
            client.list(&ListRequest::new(user_scope.clone()).page_size(100))
        }) {
            Ok(out) => out.memories.len(),
            Err(c) => return c,
        };
        println!("probe: settle poll {} — user-wide memories: {}", i + 1, n);
        if last == Some(n) && n > 0 {
            settled = true;
            break;
        }
        last = Some(n);
    }

    let list = |scope: &Scope| -> Result<Vec<MemoryRecord>, i32> {
        call("probe list", || {
            client.list(&ListRequest::new(scope.clone()).page_size(100))
        })
        .map(|out| out.memories)
    };
    let (la, lb, lu) = match (list(&a), list(&b), list(&user_scope)) {
        (Ok(x), Ok(y), Ok(z)) => (x, y, z),
        (Err(c), _, _) => return c,
        (_, Err(c), _) => return c,
        (_, _, Err(c)) => return c,
    };
    let dump = |name: &str, recs: &[MemoryRecord]| {
        for r in recs {
            println!(
                "probe {name}: id={} run={:?} meta_stmt={:?} text={:?}",
                r.id,
                r.run_id,
                r.metadata
                    .as_ref()
                    .and_then(|m| m.get("stmt_id"))
                    .and_then(|s| s.as_str()),
                r.memory
            );
        }
    };
    dump("run-a", &la);
    dump("run-b", &lb);
    let a_has_35 = la.iter().any(|r| r.memory.contains("35"));
    let b_has_28 = lb.iter().any(|r| r.memory.contains("28"));
    let search_a = match call("probe search", || {
        client.search(&SearchRequest::new(
            "what is the harbour tour rate",
            a.clone(),
        ))
    }) {
        Ok(v) => v,
        Err(c) => return c,
    };
    println!(
        "probe verdict: settled={} user_wide={} run_a={} run_b={} a_contains_35={} b_contains_28={} search_run_a_results={}",
        settled,
        lu.len(),
        la.len(),
        lb.len(),
        a_has_35,
        b_has_28,
        search_a.len()
    );
    0
}

// ---------------------------------------------------------------------
// file — bleed-free adds, resumable via progress.jsonl
// ---------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct ProgressLine {
    scenario: String,
    stmt_id: String,
    event_ids: Vec<String>,
}

fn file(client: &Client) -> i32 {
    let scenarios = match load_set(SET_PATH) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("load set: {e}");
            return 4;
        }
    };
    let progress_path = state_dir().join("progress.jsonl");
    let mut done: HashSet<(String, String)> = HashSet::new();
    for line in read_jsonl(&progress_path) {
        if let Ok(p) = serde_json::from_value::<ProgressLine>(line) {
            done.insert((p.scenario, p.stmt_id));
        }
    }
    let total: usize = scenarios.iter().map(|s| s.statements.len()).sum();
    println!(
        "file: {} statements total, {} already filed",
        total,
        done.len()
    );
    let mut adds = 0u64;
    for sc in &scenarios {
        for stmt in ingest_order(sc) {
            if done.contains(&(sc.scenario.clone(), stmt.id.clone())) {
                continue;
            }
            let req = AddRequest::new(
                vec![Message::user(stmt.text.clone())],
                scope_for(&sc.scenario),
            )
            .metadata(serde_json::json!({
                "scenario": sc.scenario,
                "stmt_id": stmt.id,
                "stmt_date": stmt.date,
            }));
            let outcome = match call("file add", || client.add(&req)) {
                Ok(o) => o,
                Err(c) => {
                    println!("file: stopped after {adds} adds this run");
                    return c;
                }
            };
            adds += 1;
            append_jsonl(
                &progress_path,
                &serde_json::to_value(ProgressLine {
                    scenario: sc.scenario.clone(),
                    stmt_id: stmt.id.clone(),
                    event_ids: outcome.event_ids().iter().map(|s| s.to_string()).collect(),
                })
                .expect("serialize progress"),
            );
            std::thread::sleep(Duration::from_millis(60));
        }
        println!("file: scenario {} complete", sc.scenario);
    }
    println!("file: done — {adds} adds this run");
    0
}

// ---------------------------------------------------------------------
// wait — extraction settle, per scenario (list counts stable)
// ---------------------------------------------------------------------

fn wait(client: &Client) -> i32 {
    let scenarios = match load_set(SET_PATH) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("load set: {e}");
            return 4;
        }
    };
    let mut prev: BTreeMap<String, usize> = BTreeMap::new();
    for poll in 0..15 {
        std::thread::sleep(Duration::from_secs(20));
        let mut now: BTreeMap<String, usize> = BTreeMap::new();
        for sc in &scenarios {
            let n = match call("wait list", || {
                client.list(&ListRequest::new(scope_for(&sc.scenario)).page_size(100))
            }) {
                Ok(out) => out.memories.len(),
                Err(c) => return c,
            };
            now.insert(sc.scenario.clone(), n);
        }
        let total: usize = now.values().sum();
        println!("wait: poll {} — extracted memories total {}", poll + 1, total);
        if now == prev && poll > 0 {
            println!("wait: counts stable across two polls — settled");
            for (k, v) in &now {
                println!("wait:   {k}: {v}");
            }
            return 0;
        }
        prev = now;
    }
    eprintln!("wait: counts still moving after 15 polls — re-run wait");
    5
}

// ---------------------------------------------------------------------
// search — every question, raw results to raw_results.jsonl
// ---------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct RawHit {
    rank: usize,
    memory_id: String,
    memory: String,
    score: Option<f64>,
    run_id: Option<String>,
    meta_scenario: Option<String>,
    meta_stmt: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct RawLine {
    scenario: String,
    qid: String,
    qtype: String,
    returned: usize,
    hits: Vec<RawHit>,
}

fn search(client: &Client) -> i32 {
    let scenarios = match load_set(SET_PATH) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("load set: {e}");
            return 4;
        }
    };
    let raw_path = state_dir().join("raw_results.jsonl");
    let mut done: HashSet<(String, String)> = HashSet::new();
    for line in read_jsonl(&raw_path) {
        if let Ok(r) = serde_json::from_value::<RawLine>(line) {
            done.insert((r.scenario, r.qid));
        }
    }
    let mut searches = 0u64;
    for sc in &scenarios {
        for q in &sc.questions {
            if done.contains(&(sc.scenario.clone(), q.id.clone())) {
                continue;
            }
            let req = SearchRequest::new(q.text.clone(), scope_for(&sc.scenario));
            let results = match call("search", || client.search(&req)) {
                Ok(v) => v,
                Err(c) => {
                    println!("search: stopped after {searches} searches this run");
                    return c;
                }
            };
            searches += 1;
            let hits: Vec<RawHit> = results
                .iter()
                .enumerate()
                .map(|(i, r)| RawHit {
                    rank: i + 1,
                    memory_id: r.id.clone(),
                    memory: r.memory.clone(),
                    score: r.score,
                    run_id: r.run_id.clone(),
                    meta_scenario: r
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("scenario"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string()),
                    meta_stmt: r
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("stmt_id"))
                        .and_then(|s| s.as_str())
                        .map(|s| s.to_string()),
                })
                .collect();
            append_jsonl(
                &raw_path,
                &serde_json::to_value(RawLine {
                    scenario: sc.scenario.clone(),
                    qid: q.id.clone(),
                    qtype: q.qtype.clone(),
                    returned: hits.len(),
                    hits,
                })
                .expect("serialize raw line"),
            );
        }
        println!("search: scenario {} complete", sc.scenario);
    }
    println!("search: done — {searches} searches this run");
    0
}

// ---------------------------------------------------------------------
// score — offline mapping + mneme-bench's scorer
// ---------------------------------------------------------------------

fn tokens(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 || t.chars().all(|c| c.is_ascii_digit()) && !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    inter / union
}

const TEXT_ACCEPT: f64 = 0.22;
const TIE_WINDOW: f64 = 0.05;

/// Map one returned memory to a statement id of the scenario.
/// Returns (mapped id or placeholder, rule name, best text jaccard).
fn map_hit(
    hit: &RawHit,
    stmt_tokens: &BTreeMap<String, HashSet<String>>,
) -> (String, String, f64) {
    let ht = tokens(&hit.memory);
    let mut scored: Vec<(&String, f64)> = stmt_tokens
        .iter()
        .map(|(id, tk)| (id, jaccard(&ht, tk)))
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let (best_id, best_j) = scored
        .first()
        .map(|(id, j)| (id.to_string(), *j))
        .unwrap_or_default();
    let meta = hit
        .meta_stmt
        .as_ref()
        .filter(|m| stmt_tokens.contains_key(*m));
    match meta {
        Some(m) => {
            let meta_j = jaccard(&ht, &stmt_tokens[m]);
            if best_j >= TEXT_ACCEPT && best_id != *m && best_j - meta_j <= TIE_WINDOW {
                (m.clone(), "tie->metadata".to_string(), best_j)
            } else if best_j >= TEXT_ACCEPT && best_id != *m {
                (best_id, "text-over-metadata".to_string(), best_j)
            } else {
                (m.clone(), "metadata".to_string(), best_j)
            }
        }
        None => {
            if best_j >= TEXT_ACCEPT {
                (best_id, "text".to_string(), best_j)
            } else {
                (
                    format!("unmatched-{}", hit.rank),
                    "unmatched".to_string(),
                    best_j,
                )
            }
        }
    }
}

/// The two single-signal variants, for the report's sensitivity rows.
fn map_hit_variant(
    hit: &RawHit,
    stmt_tokens: &BTreeMap<String, HashSet<String>>,
    variant: &str,
) -> String {
    if variant == "metadata" {
        if let Some(m) = hit.meta_stmt.as_ref().filter(|m| stmt_tokens.contains_key(*m)) {
            return m.clone();
        }
        return format!("unmatched-{}", hit.rank);
    }
    // text-only
    let ht = tokens(&hit.memory);
    let mut best: Option<(String, f64)> = None;
    for (id, tk) in stmt_tokens {
        let j = jaccard(&ht, tk);
        if best.as_ref().map(|(_, bj)| j > *bj).unwrap_or(true) {
            best = Some((id.clone(), j));
        }
    }
    match best {
        Some((id, j)) if j >= TEXT_ACCEPT => id,
        _ => format!("unmatched-{}", hit.rank),
    }
}

struct Agg {
    n_answerable: usize,
    top1: f64,
    top3: f64,
    recall10: f64,
    stale_n: usize,
    stale_first: f64,
}

fn aggregate(records: &[mneme_bench::runner::QRecord]) -> Agg {
    let ans: Vec<_> = records.iter().filter(|q| q.hit10.is_some()).collect();
    let stale: Vec<_> = records.iter().filter(|q| q.stale_top.is_some()).collect();
    let mean = |xs: &[f64]| {
        if xs.is_empty() {
            0.0
        } else {
            xs.iter().sum::<f64>() / xs.len() as f64
        }
    };
    Agg {
        n_answerable: ans.len(),
        top1: mean(&ans.iter().map(|q| q.top1 as u8 as f64).collect::<Vec<_>>()),
        top3: mean(&ans.iter().map(|q| q.top3 as u8 as f64).collect::<Vec<_>>()),
        recall10: mean(
            &ans.iter()
                .map(|q| q.recall10.unwrap_or(0.0))
                .collect::<Vec<_>>(),
        ),
        stale_n: stale.len(),
        stale_first: mean(
            &stale
                .iter()
                .map(|q| q.stale_top.unwrap_or(false) as u8 as f64)
                .collect::<Vec<_>>(),
        ),
    }
}

fn score() -> i32 {
    let scenarios = match load_set(SET_PATH) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("load set: {e}");
            return 4;
        }
    };
    let raw_path = state_dir().join("raw_results.jsonl");
    let mut raw: HashMap<(String, String), RawLine> = HashMap::new();
    for line in read_jsonl(&raw_path) {
        if let Ok(r) = serde_json::from_value::<RawLine>(line) {
            raw.insert((r.scenario.clone(), r.qid.clone()), r);
        }
    }
    let mapping_path = PathBuf::from(MAPPING_PATH);
    if mapping_path.exists() {
        std::fs::write(&mapping_path, "").expect("reset mapping file");
    }
    let mut primary_records = Vec::new();
    let mut meta_records = Vec::new();
    let mut text_records = Vec::new();
    let mut true_pairs_total = 0u64;
    for sc in &scenarios {
        true_pairs_total += truth_pairs(sc).len() as u64;
        let replaced = replaced_ever(sc);
        let stmt_tokens: BTreeMap<String, HashSet<String>> = sc
            .statements
            .iter()
            .map(|s| (s.id.clone(), tokens(&s.text)))
            .collect();
        for q in &sc.questions {
            let key = (sc.scenario.clone(), q.id.clone());
            let line = match raw.get(&key) {
                Some(l) => l,
                None => {
                    eprintln!("score: missing raw results for {} {}", sc.scenario, q.id);
                    return 4;
                }
            };
            let mut run_variant = |variant: &str| -> Vec<String> {
                let mut ids: Vec<String> = Vec::new();
                for hit in line.hits.iter().take(10) {
                    let id = if variant == "primary" {
                        let (id, rule, j) = map_hit(hit, &stmt_tokens);
                        append_jsonl(
                            &mapping_path,
                            &serde_json::json!({
                                "scenario": sc.scenario, "qid": q.id, "rank": hit.rank,
                                "memory_id": hit.memory_id, "memory": hit.memory,
                                "meta_stmt": hit.meta_stmt, "mapped": id,
                                "rule": rule, "best_text_jaccard": j,
                            }),
                        );
                        id
                    } else {
                        map_hit_variant(hit, &stmt_tokens, variant)
                    };
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                ids
            };
            let ids = run_variant("primary");
            primary_records.push(score_question(&sc.scenario, q, &ids, &replaced));
            let ids_m = run_variant("metadata");
            meta_records.push(score_question(&sc.scenario, q, &ids_m, &replaced));
            let ids_t = run_variant("text");
            text_records.push(score_question(&sc.scenario, q, &ids_t, &replaced));
        }
    }
    for (name, recs) in [
        ("primary(text+metadata)", &primary_records),
        ("metadata-only", &meta_records),
        ("text-only", &text_records),
    ] {
        let a = aggregate(recs);
        println!(
            "score [{name}]: answerable={} top-1={:.1}% top-3={:.1}% R@10={:.1}% stale-first={:.1}% (n={})",
            a.n_answerable,
            a.top1 * 100.0,
            a.top3 * 100.0,
            a.recall10 * 100.0,
            a.stale_first * 100.0,
            a.stale_n
        );
    }
    // Per-type lines for the primary mapping.
    for t in ["current", "past", "multi"] {
        let sub: Vec<_> = primary_records
            .iter()
            .filter(|q| q.qtype == t)
            .collect();
        if sub.is_empty() {
            continue;
        }
        let t1 = sub.iter().filter(|q| q.top1).count();
        let t3 = sub.iter().filter(|q| q.top3).count();
        println!(
            "score [primary] type={t}: n={} top-1={t1} top-3={t3}",
            sub.len()
        );
    }
    let out = serde_json::json!({
        "config": "system=mem0 mode=question",
        "set": SET_PATH,
        "sup": {
            "true_pairs": true_pairs_total,
            "predicted": 0,
            "correct": 0,
            "false_retire": 0,
            "fp_pairs": 0,
        },
        "qs": serde_json::to_value(&primary_records).expect("serialize records"),
    });
    std::fs::write(RESULTS_PATH, serde_json::to_string_pretty(&out).expect("serialize output"))
        .expect("write results file");
    println!("score: wrote {RESULTS_PATH}");
    0
}

fn main() {
    let phase = std::env::args().nth(1).unwrap_or_default();
    let code = match phase.as_str() {
        "score" => score(),
        "probe" | "file" | "wait" | "search" => {
            let client = make_client();
            match phase.as_str() {
                "probe" => probe(&client),
                "file" => file(&client),
                "wait" => wait(&client),
                _ => search(&client),
            }
        }
        _ => {
            eprintln!("usage: mneme-mem0-compare <probe|file|wait|search|score>");
            2
        }
    };
    std::process::exit(code);
}
