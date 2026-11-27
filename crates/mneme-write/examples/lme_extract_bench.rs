//! WO-M06B — LongMemEval extraction-F1 measurement harness.
//!
//! Measurement only: no mneme-write behaviour is changed by
//! this file. It scores the extraction lanes *as implemented*
//! (`RuleSplitter`, `ModelExtractor` over org-035) on the only
//! LongMemEval data that exists on disk: the donor-built
//! oracle derivative at
//! `~/workspace/city/memory-system/system_one/data/lme_e2e/lme_e2e.json`
//! (136 scenarios, knowledge-update + single-session-user,
//! 2,147 statements). The raw `longmemeval_oracle.json` is NOT
//! on disk, so the original user turns cannot be replayed.
//! Instead each turn's input is RECONSTRUCTED by joining the
//! turn's surviving gold facts (statement ids encode
//! session/turn/fact: `s{si:02d}t{ti:03d}f{k:02d}`), and the
//! turn's gold facts are the derivative's statements. The
//! boundary this creates is stated in WO-M06B-RECEIPT.md:
//! the gold was produced by the donor's own rule-splitter and
//! the dropped sentences of the original turns are
//! unrecoverable, so precision is measured on inputs with no
//! distractor sentences (an upper-bound flavour), and the
//! deterministic lane is scored against its own family's
//! output (a named circularity).
//!
//! Scoring is mneme-write's own `eval::score_cases`
//! (token-Jaccard >= threshold, greedy best-first, one-to-one,
//! micro-averaged) — the identical matcher M06's seeded eval
//! used, so the only changed variable is the dataset.
//!
//! Usage:
//!   lme_extract_bench --lane splitter [--data PATH] [--out PATH] [--summary PATH]
//!   lme_extract_bench --lane whole    [...]
//!   lme_extract_bench --lane model    [...]   (NIM via authd surrogate)
//!
//! Per-turn records append to `--out` as JSONL and are
//! checkpointed: a rerun skips turns already recorded without
//! error and re-attempts errored ones (last line per key wins).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mneme_write::eval::score_cases;
use mneme_write::{Extractor, ModelExtractor, RuleSplitter, SplitterConfig};
use ref_credential_broker::CredentialRef;
use ref_https_transport::HostTransport;
use ref_model_call_live::{
    AuthStyle, CredentialResolver, FailoverPolicy, Lane, MemorySink, ModelCaller, ModelStrategy,
    NoGuard, ResolvedAuth, RouterConfig,
};
use serde_json::{json, Value};
use sha2::Digest as _;

const DEFAULT_DATA: &str =
    "/home/hatch/workspace/city/memory-system/system_one/data/lme_e2e/lme_e2e.json";
const THRESHOLD: f64 = 0.5;
/// Model-lane wiring, selected by LME_VIA. Probe history
/// (WO-M06B, all verified live 2026-11-23):
/// - `nim` (direct NIM): the account's servable catalog is
///   now reasoning models whose answers land in
///   reasoning_content (nemotron-lightning returned [] /
///   unparseable extractions; mistral-large-4 and
///   muse-glimmer returned content:null); the one clean
///   instruct pin (llama-3.3-70b) is EOL (HTTP 410) and
///   gemma-3-12b-it 404s. Not measurable as the lane.
/// - `router` (ai-router): groq and deepseek lanes have no
///   key in the Worker (502 "pinned lane unavailable");
///   mistral lane keyed but rate-limited at probe time.
/// - `deepseek` (default, the measured route): org-035 lane
///   at api.deepseek.com, authd surrogate credential
///   `custom.deepseek` — the estate's first-choice generation
///   provider under standing routing, a clean non-reasoning
///   chat model, direct-lane attribution (asked == served).
fn via() -> String {
    std::env::var("LME_VIA").unwrap_or_else(|_| "deepseek".to_string())
}
fn nim_model() -> String {
    std::env::var("LME_NIM_MODEL")
        .unwrap_or_else(|_| "google/gemma-3-12b-it".to_string())
}
fn router_model() -> String {
    std::env::var("LME_MODEL")
        .unwrap_or_else(|_| "groq/llama-3.3-70b-versatile".to_string())
}
fn deepseek_model() -> String {
    std::env::var("LME_MODEL").unwrap_or_else(|_| "deepseek-chat".to_string())
}
fn pin() -> String {
    match via().as_str() {
        "router" => format!("router/{}", router_model()),
        "nim" => format!("nim/{}", nim_model()),
        _ => format!("deepseek/{}", deepseek_model()),
    }
}

/// CredentialResolver reading the ai-router bearer from the
/// estate key file (the same lookup router-call.py performs
/// first). The value lives only in this process's memory and
/// in the Authorization header org-035 attaches; it is never
/// printed or written anywhere by this harness.
struct FileResolver {
    value: String,
}

impl CredentialResolver for FileResolver {
    fn resolve(
        &self,
        _reference: &CredentialRef,
    ) -> Result<ResolvedAuth, ref_model_call_live::ModelCallError> {
        Ok(ResolvedAuth {
            style: AuthStyle::Bearer,
            value: ref_model_call_live::SecretString::new(self.value.clone()),
        })
    }
}
/// Request-start pacing per route: NIM direct stays under
/// the ~39-40 RPM account cap; the router route stays under
/// the router's own 30 RPM groq-lane limit; DeepSeek's paid
/// API limits are generous (30 RPM is the router's own cap
/// for the lane), paced at 1.2 s.
fn pace_ms() -> u64 {
    match via().as_str() {
        "router" => 2100,
        "nim" => 1600,
        _ => 1200,
    }
}

#[derive(Clone)]
struct Turn {
    key: String,
    scenario: String,
    session: usize,
    turn: usize,
    gold: Vec<String>,
}

#[derive(Clone)]
struct Record {
    gold: Vec<String>,
    predicted: Vec<String>,
    error: Option<String>,
    served: Option<String>,
    substituted: Option<bool>,
}

fn parse_id(id: &str) -> Option<(usize, usize, usize)> {
    let rest = id.strip_prefix('s')?;
    let (si, rest) = rest.split_once('t')?;
    let (ti, fi) = rest.split_once('f')?;
    Some((si.parse().ok()?, ti.parse().ok()?, fi.parse().ok()?))
}

fn load_turns(data: &Value) -> Vec<Turn> {
    let mut by_key: BTreeMap<String, (String, usize, usize, Vec<(usize, String)>)> =
        BTreeMap::new();
    for sc in data.as_array().expect("dataset is a list") {
        let scenario = sc["scenario"].as_str().expect("scenario id").to_string();
        for st in sc["statements"].as_array().expect("statements list") {
            let id = st["id"].as_str().expect("statement id");
            let (si, ti, fi) = parse_id(id).unwrap_or_else(|| panic!("unparsable id {id}"));
            let key = format!("{scenario}|s{si:02}|t{ti:03}");
            by_key
                .entry(key)
                .or_insert_with(|| (scenario.clone(), si, ti, Vec::new()))
                .3
                .push((fi, st["text"].as_str().expect("statement text").to_string()));
        }
    }
    by_key
        .into_iter()
        .map(|(key, (scenario, session, turn, mut facts))| {
            facts.sort_by_key(|(fi, _)| *fi);
            Turn {
                key,
                scenario,
                session,
                turn,
                gold: facts.into_iter().map(|(_, t)| t).collect(),
            }
        })
        .collect()
}

fn load_records(path: &str) -> BTreeMap<String, Record> {
    let mut map = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let key = v["key"].as_str().unwrap_or_default().to_string();
            let strings = |f: &str| -> Vec<String> {
                v[f].as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            map.insert(
                key,
                Record {
                    gold: strings("gold"),
                    predicted: strings("predicted"),
                    error: v["error"].as_str().map(|s| s.to_string()),
                    served: v["served"].as_str().map(|s| s.to_string()),
                    substituted: v["substituted"].as_bool(),
                },
            );
        }
    }
    map
}

/// CredentialResolver that fetches the `custom.nvidia-nim`
/// surrogate from authd over its unix socket — the exact
/// protocol mneme-index's NimEncoder uses (M04C). The value
/// obtained is an `hsurr:*` surrogate, asserted as such; the
/// real key never exists on this side of the proxy.
struct AuthdResolver {
    /// The vault credential name to fetch a surrogate for
    /// (`custom.nvidia-nim`, `custom.deepseek`, ...).
    name: String,
    cached: Mutex<Option<(AuthStyle, String)>>,
}

impl AuthdResolver {
    fn fetch(name: &str) -> Result<(AuthStyle, String), String> {
        let sock = std::env::var("JARVIS_AUTHD_SOCK")
            .unwrap_or_else(|_| "/run/hatch/auth/authd.sock".to_string());
        let payload = json!({ "name": name }).to_string();
        let request = format!(
            "POST /v1/credentials/surrogate HTTP/1.1\r\nHost: authd.local\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        let mut stream = UnixStream::connect(&sock)
            .map_err(|e| format!("connect authd socket {sock}: {e}"))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(15)))
            .map_err(|e| format!("authd timeout setup: {e}"))?;
        use std::io::Read as _;
        stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("write authd request: {e}"))?;
        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .map_err(|e| format!("read authd response: {e}"))?;
        let text = String::from_utf8_lossy(&raw);
        let body = text
            .split_once("\r\n\r\n")
            .map(|(_, b)| b)
            .ok_or_else(|| "authd response has no body".to_string())?;
        let parsed: Value =
            serde_json::from_str(body).map_err(|e| format!("authd response is not JSON: {e}"))?;
        for entry in parsed["credentials"].as_array().cloned().unwrap_or_default() {
            if entry["name"].as_str() != Some("access_token") {
                continue;
            }
            let surrogate = entry["surrogate"]
                .as_str()
                .ok_or_else(|| "surrogate entry has no value".to_string())?;
            if !surrogate.starts_with("hsurr:") {
                return Err("authd handed out a non-surrogate value; refusing it".into());
            }
            let placement = &entry["placement"];
            if placement.as_str() == Some("bearer_header") {
                return Ok((AuthStyle::Bearer, surrogate.to_string()));
            }
            if let Some(h) = placement["custom_header"].as_str() {
                return Ok((AuthStyle::Header(h.to_string()), surrogate.to_string()));
            }
            return Err(format!("unsupported credential placement: {placement}"));
        }
        Err("no access_token entry in authd surrogate response".into())
    }
}

impl CredentialResolver for AuthdResolver {
    fn resolve(
        &self,
        _reference: &CredentialRef,
    ) -> Result<ResolvedAuth, ref_model_call_live::ModelCallError> {
        let mut guard = self.cached.lock().unwrap();
        if let Some((style, value)) = &*guard {
            return Ok(ResolvedAuth {
                style: style.clone(),
                value: ref_model_call_live::SecretString::new(value.clone()),
            });
        }
        let (style, value) =
            Self::fetch(&self.name).map_err(ref_model_call_live::ModelCallError::Credential)?;
        *guard = Some((style.clone(), value.clone()));
        Ok(ResolvedAuth {
            style,
            value: ref_model_call_live::SecretString::new(value),
        })
    }
}

enum BenchResolver {
    Authd(AuthdResolver),
    File(FileResolver),
}

impl CredentialResolver for BenchResolver {
    fn resolve(
        &self,
        reference: &CredentialRef,
    ) -> Result<ResolvedAuth, ref_model_call_live::ModelCallError> {
        match self {
            BenchResolver::Authd(r) => r.resolve(reference),
            BenchResolver::File(r) => r.resolve(reference),
        }
    }
}

fn build_model_extractor() -> ModelExtractor<HostTransport, BenchResolver, NoGuard, MemorySink> {
    let (lane, resolver) = match via().as_str() {
        "router" => {
            let key_path = std::env::var("LME_ROUTER_KEY_FILE")
                .unwrap_or_else(|_| "/home/hatch/workspace/keys/ROUTER_KEY".to_string());
            let value = std::fs::read_to_string(&key_path)
                .expect("read router key file")
                .trim()
                .to_string();
            assert!(!value.is_empty(), "router key file is empty");
            (
                Lane {
                    name: "router".to_string(),
                    base_url: "https://ai-router.cutecity.workers.dev/v1".to_string(),
                    credential: Some(
                        CredentialRef::new("custom.ai-router", "router").expect("credential ref"),
                    ),
                    models: vec![router_model()],
                    strategy: ModelStrategy::PoolOrder,
                    timeout_ms: 120_000,
                    model_timeouts_ms: vec![],
                    max_response_bytes: 1_048_576,
                    allow_http: false,
                    abort_lane_on_429: false,
                    headers: vec![],
                },
                BenchResolver::File(FileResolver { value }),
            )
        }
        "nim" => (
            Lane {
                name: "nim".to_string(),
                base_url: "https://integrate.api.nvidia.com/v1".to_string(),
                credential: Some(
                    CredentialRef::new("custom.nvidia-nim", "nim").expect("credential ref"),
                ),
                models: vec![nim_model()],
                strategy: ModelStrategy::PoolOrder,
                timeout_ms: 120_000,
                model_timeouts_ms: vec![],
                max_response_bytes: 1_048_576,
                allow_http: false,
                abort_lane_on_429: true,
                headers: vec![],
            },
            BenchResolver::Authd(AuthdResolver {
                name: "custom.nvidia-nim".to_string(),
                cached: Mutex::new(None),
            }),
        ),
        _ => (
            Lane {
                name: "deepseek".to_string(),
                base_url: "https://api.deepseek.com/v1".to_string(),
                credential: Some(
                    CredentialRef::new("custom.deepseek", "deepseek").expect("credential ref"),
                ),
                models: vec![deepseek_model()],
                strategy: ModelStrategy::PoolOrder,
                timeout_ms: 120_000,
                model_timeouts_ms: vec![],
                max_response_bytes: 1_048_576,
                allow_http: false,
                abort_lane_on_429: false,
                headers: vec![],
            },
            BenchResolver::Authd(AuthdResolver {
                name: "custom.deepseek".to_string(),
                cached: Mutex::new(None),
            }),
        ),
    };
    let config = RouterConfig {
        lanes: vec![lane],
        aliases: vec![],
        failover: FailoverPolicy {
            failover_statuses: vec![],
            failover_on_5xx: false,
            failover_on_transport_error: false,
            max_attempts: Some(1),
        },
    };
    let caller = ModelCaller::new(config, HostTransport, resolver, NoGuard, MemorySink::new())
        .expect("model caller config validates");
    ModelExtractor::new(caller, pin(), 1024)
}

fn score_block(cases: &[(Vec<String>, Vec<String>)]) -> Value {
    let c = score_cases(cases, THRESHOLD);
    json!({
        "n_turns": cases.len(),
        "tp": c.tp, "fp": c.fp, "fn": c.fn_,
        "precision": c.precision(), "recall": c.recall(), "f1": c.f1(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut lane = String::new();
    let mut data_path = DEFAULT_DATA.to_string();
    let mut out_path = String::new();
    let mut summary_path = String::new();
    let mut limit: Option<usize> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--lane" => {
                lane = args[i + 1].clone();
                i += 2;
            }
            "--data" => {
                data_path = args[i + 1].clone();
                i += 2;
            }
            "--out" => {
                out_path = args[i + 1].clone();
                i += 2;
            }
            "--summary" => {
                summary_path = args[i + 1].clone();
                i += 2;
            }
            "--limit" => {
                limit = Some(args[i + 1].parse().expect("limit is a number"));
                i += 2;
            }
            other => panic!("unknown arg {other}"),
        }
    }
    assert!(
        ["splitter", "whole", "model"].contains(&lane.as_str()),
        "--lane must be splitter|whole|model"
    );
    if out_path.is_empty() {
        out_path = format!("lme-extract-{lane}.jsonl");
    }
    if summary_path.is_empty() {
        summary_path = format!("lme-extract-{lane}.json");
    }

    let raw = std::fs::read(&data_path).expect("read dataset");
    let dataset_sha = format!("{:x}", sha2::Sha256::digest(&raw));
    let data: Value = serde_json::from_slice(&raw).expect("parse dataset");
    let n_scenarios = data.as_array().map(|a| a.len()).unwrap_or(0);
    let turns = load_turns(&data);
    eprintln!(
        "dataset: {n_scenarios} scenarios, {} turns, {} gold facts",
        turns.len(),
        turns.iter().map(|t| t.gold.len()).sum::<usize>()
    );

    let splitter = RuleSplitter::new(SplitterConfig {
        min_chars: 15,
        keep_all_if_none: true,
    });
    let model = if lane == "model" {
        Some(build_model_extractor())
    } else {
        None
    };

    let mut records = load_records(&out_path);
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out_path)
        .expect("open out file");

    let mut last_start: Option<Instant> = None;
    let mut processed = 0usize;
    for turn in &turns {
        if let Some(rec) = records.get(&turn.key) {
            if rec.error.is_none() {
                continue;
            }
        }
        if let Some(l) = limit {
            if processed >= l {
                break;
            }
        }
        let input = turn.gold.join(" ");
        let started = Instant::now();
        let (predicted, error, served, substituted) = match lane.as_str() {
            "splitter" => match splitter.extract(&input, "user") {
                Ok(props) => (
                    props.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
                    None,
                    None,
                    None,
                ),
                Err(e) => (vec![], Some(e.to_string()), None, None),
            },
            "whole" => (vec![input.clone()], None, None, None),
            "model" => {
                let ex = model.as_ref().unwrap();
                // Pace request starts under the NIM account cap.
                if let Some(prev) = last_start {
                    let elapsed = prev.elapsed();
                    let pace = Duration::from_millis(pace_ms());
                    if elapsed < pace {
                        std::thread::sleep(pace - elapsed);
                    }
                }
                let mut result = None;
                let mut last_err = None;
                for attempt in 0..3 {
                    if attempt > 0 {
                        std::thread::sleep(Duration::from_secs(if attempt == 1 { 5 } else { 20 }));
                    }
                    last_start = Some(Instant::now());
                    match ex.extract(&input, "user") {
                        Ok(props) => {
                            let info = ex.last_call();
                            result = Some((
                                props.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
                                info.as_ref().and_then(|i| i.model_served.clone()),
                                info.as_ref().map(|i| i.substituted),
                            ));
                            break;
                        }
                        Err(e) => last_err = Some(e.to_string()),
                    }
                }
                match result {
                    Some((pred, served, subst)) => (pred, None, served, subst),
                    None => (vec![], last_err, None, None),
                }
            }
            _ => unreachable!(),
        };
        let rec = Record {
            gold: turn.gold.clone(),
            predicted,
            error,
            served,
            substituted,
        };
        let line = json!({
            "key": turn.key, "scenario": turn.scenario,
            "session": turn.session, "turn": turn.turn,
            "gold": rec.gold, "predicted": rec.predicted,
            "error": rec.error, "served": rec.served,
            "substituted": rec.substituted,
            "latency_ms": started.elapsed().as_millis() as u64,
        });
        writeln!(out, "{line}").expect("append record");
        out.flush().expect("flush record");
        records.insert(turn.key.clone(), rec);
        processed += 1;
        if processed % 50 == 0 {
            eprintln!("processed {processed} turns this run");
        }
    }

    // Score from the final record map (last line per key wins).
    let mut all: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut multi: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut single: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut all_ok: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut errors = 0usize;
    let mut served_models: BTreeMap<String, usize> = BTreeMap::new();
    let mut substituted_count = 0usize;
    for turn in &turns {
        let rec = match records.get(&turn.key) {
            Some(r) => r,
            None => continue,
        };
        let case = (rec.gold.clone(), rec.predicted.clone());
        if rec.error.is_some() {
            errors += 1;
        } else {
            all_ok.push(case.clone());
        }
        if rec.gold.len() > 1 {
            multi.push(case.clone());
        } else {
            single.push(case.clone());
        }
        all.push(case);
        if let Some(s) = &rec.served {
            *served_models.entry(s.clone()).or_insert(0) += 1;
        }
        if rec.substituted == Some(true) {
            substituted_count += 1;
        }
    }
    let summary = json!({
        "lane": lane,
        "via": if lane == "model" { Value::from(via()) } else { Value::Null },
        "pin": if lane == "model" { Value::from(pin()) } else { Value::Null },
        "dataset": data_path,
        "dataset_sha256": dataset_sha,
        "n_scenarios": n_scenarios,
        "n_turns_scored": all.len(),
        "threshold": THRESHOLD,
        "matcher": "mneme-write eval::score_cases token-Jaccard, greedy best-first one-to-one, micro-averaged",
        "subsets": {
            "all": score_block(&all),
            "multi_fact_turns": score_block(&multi),
            "single_fact_turns": score_block(&single),
            "all_excluding_errored_turns": score_block(&all_ok),
        },
        "errored_turns": errors,
        "served_models": served_models,
        "substituted_calls": substituted_count,
    });
    std::fs::write(&summary_path, serde_json::to_string_pretty(&summary).unwrap())
        .expect("write summary");
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
