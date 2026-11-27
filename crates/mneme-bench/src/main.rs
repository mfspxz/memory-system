//! mneme-bench CLI (WO-M01).
//!
//! Subcommands:
//!   score        --set F --system bm25|sim --mode question|oracle [--json OUT] [--misses]
//!   partition    --set F --partition P --system bm25|sim
//!   validate     --set F
//!   freeze       --set F --out FREEZE.json        (refuses to overwrite)
//!   verify-freeze--set F [--freeze FREEZE.json]
//!   probe                                          (stale-first acceptance probe)
//!   mcnemar      A.json B.json
//!
//! Test-split discipline (SPEC §5.1): a set file whose stem starts with
//! "test" can only be scored against a verified freeze record (this
//! harness's FREEZE.json, or the donor's FROZEN.sha256), and --misses is
//! refused on it outright. Reading test misses spends the set.

use mneme_bench::dataset::load_set;
use mneme_bench::partition::{load_partition, print_partition, run_partition};
use mneme_bench::runner::{print_report, probe, run_set, validate};
use mneme_bench::stats::mcnemar_exact;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::process::ExitCode;

fn sha256_file(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(format!("{:x}", h.finalize()))
}

fn stem_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".json").unwrap_or(name).to_string()
}

fn is_test_split(path: &str) -> bool {
    stem_of(path).starts_with("test")
}

/// Verify a freeze record for a test split: our FREEZE.json or the donor's
/// FROZEN.sha256 in the same directory. Returns the freeze hash on success.
fn verify_freeze_for(path: &str) -> Result<String, String> {
    let dir = path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_else(|| ".".into());
    let actual = sha256_file(path)?;
    let our = format!("{dir}/FREEZE.json");
    if std::path::Path::new(&our).exists() {
        let raw = std::fs::read_to_string(&our).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let recorded = v["sha256"].as_str().unwrap_or("");
        if recorded == actual {
            return Ok(actual);
        }
        return Err(format!(
            "FREEZE.json hash mismatch: recorded {recorded}, actual {actual} — the set changed after freezing"
        ));
    }
    let donor = format!("{dir}/FROZEN.sha256");
    if std::path::Path::new(&donor).exists() {
        let raw = std::fs::read_to_string(&donor).map_err(|e| e.to_string())?;
        let name = path.rsplit('/').next().unwrap_or(path);
        for line in raw.lines() {
            let mut it = line.splitn(2, " *");
            let (hash, file) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
            if file == name {
                if hash == actual {
                    return Ok(actual);
                }
                return Err(format!("donor FROZEN.sha256 mismatch for {name}"));
            }
        }
        return Err(format!("donor FROZEN.sha256 has no entry for {name}"));
    }
    Err(format!(
        "refused: '{path}' is a test split with no freeze record in {dir} (no FREEZE.json, no FROZEN.sha256)"
    ))
}

fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    // civil-from-days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

fn arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn cmd_score(args: &[String]) -> Result<(), String> {
    let set = arg(args, "--set").ok_or("score needs --set")?;
    let system = arg(args, "--system").ok_or("score needs --system")?;
    let mode = arg(args, "--mode").unwrap_or_else(|| "question".into());
    if mode != "question" && mode != "oracle" {
        return Err(format!("--mode must be question|oracle, got {mode}"));
    }
    let mut freeze_hash: Option<String> = None;
    if is_test_split(&set) {
        if has(args, "--misses") {
            eprintln!("refused: --misses on a test split. Reading test misses spends the set.");
            std::process::exit(2);
        }
        let hash = verify_freeze_for(&set)?;
        println!("freeze verified for {set}: sha256 {hash}");
        freeze_hash = Some(hash);
    }
    let scenarios = load_set(&set)?;
    let out = run_set(&scenarios, &system, &mode)?;
    print_report(&out, &format!("{set} [{mode}]"));
    // MSX-139: the negative-control random baseline is printed beside
    // every scored run's numbers (question mode; oracle mode leaks the
    // as-of date, which a random control may not use).
    let baseline = if mode == "question" {
        let b = mneme_bench::runner::random_baseline(&scenarios);
        let r10 = mneme_bench::runner::mean_recall10(&b.qs).unwrap_or(0.0);
        let ans: Vec<&mneme_bench::runner::QRecord> =
            b.qs.iter().filter(|q| q.hit10.is_some()).collect();
        let top1 = ans.iter().filter(|q| q.top1).count();
        println!(
            "random baseline (negative control): answerable top-1 {}  mean recall@10 {:.1}%  (n={})",
            mneme_bench::stats::fmt_rate(top1 as u64, ans.len() as u64),
            100.0 * r10,
            ans.len()
        );
        Some(b)
    } else {
        None
    };
    if let Some(json_path) = arg(args, "--json") {
        let mut v = serde_json::json!({
            "config": out.config,
            "set": set,
            "sup": out.sup,
            "qs": out.qs,
        });
        if let Some(b) = &baseline {
            v["random_baseline"] = serde_json::json!({
                "config": b.config,
                "mean_recall10": mneme_bench::runner::mean_recall10(&b.qs),
                "qs": b.qs,
            });
        }
        std::fs::write(&json_path, serde_json::to_string_pretty(&v).unwrap())
            .map_err(|e| format!("write {json_path}: {e}"))?;
        println!("wrote {json_path}");
    }
    // MSX-151: stale-first regression alarm on the frozen v1 set.
    // Identified by its freeze hash, so no other set can trip it and
    // no edit to v1 can slip past it (an edited v1 fails the freeze
    // check above before scoring).
    const V1_SHA256: &str = "d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a";
    if freeze_hash.as_deref() == Some(V1_SHA256) {
        if let Some(rate) = mneme_bench::runner::stale_first_alarm(&out.qs) {
            eprintln!(
                "STALE-FIRST ALARM (MSX-151): v1 stale-first {:.1}% exceeds the 6.0% budget — run FAILED",
                100.0 * rate
            );
            std::process::exit(3);
        }
    }
    if has(args, "--misses") {
        println!("\nmisses (non-test split only; ids only)");
        for q in out.qs.iter().filter(|q| q.hit10.is_some() && !q.top1) {
            println!("  [{}] {}/{}", q.qtype, q.scenario, q.id);
        }
    }
    Ok(())
}

fn cmd_partition(args: &[String]) -> Result<(), String> {
    let set = arg(args, "--set").ok_or("partition needs --set")?;
    let part_path = arg(args, "--partition").ok_or("partition needs --partition")?;
    let system = arg(args, "--system").ok_or("partition needs --system")?;
    if is_test_split(&set) {
        let hash = verify_freeze_for(&set)?;
        println!("freeze verified for {set}: sha256 {hash}");
    }
    let scenarios = load_set(&set)?;
    let part = load_partition(&part_path)?;
    let out = run_partition(&scenarios, &part, &system)?;
    print_partition(&out, &system);
    if out.leakage != 0 {
        return Err(format!("LEAKAGE GATE FAILED: {} out-of-scope hits", out.leakage));
    }
    if !out.rerun_identical || !out.identical_to_control {
        return Err("determinism/indistinguishability check failed".into());
    }
    Ok(())
}

fn cmd_freeze(args: &[String]) -> Result<(), String> {
    let set = arg(args, "--set").ok_or("freeze needs --set")?;
    let out_path = arg(args, "--out").ok_or("freeze needs --out")?;
    if std::path::Path::new(&out_path).exists() {
        return Err(format!("refused: {out_path} already exists — a freeze is not overwritten"));
    }
    let scenarios = load_set(&set)?;
    let (errors, _warnings, summary) = validate(&scenarios);
    if !errors.is_empty() {
        return Err(format!("set has hard errors, not freezing: {errors:?}"));
    }
    let hash = sha256_file(&set)?;
    let mut by_type: BTreeMap<String, u64> = BTreeMap::new();
    let mut n_q = 0u64;
    for sc in &scenarios {
        for q in &sc.questions {
            *by_type.entry(q.qtype.clone()).or_insert(0) += 1;
            n_q += 1;
        }
    }
    // Optional Partition S supplement, frozen alongside with its OWN
    // manifest (Amendment 01 §A5.4): partition_s.json gets its hash into
    // the main manifest and a standalone FROZEN-S.sha256 beside it.
    let set_dir = set.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_else(|| ".".into());
    let set_name = set.rsplit('/').next().unwrap_or(&set).to_string();
    let mut manifest_lines = vec![format!("{hash} *{set_name}")];
    let mut partition_info = serde_json::Value::Null;
    if let Some(part_path) = arg(args, "--partition") {
        let part = load_partition(&part_path)?;
        let phash = sha256_file(&part_path)?;
        let pname = part_path.rsplit('/').next().unwrap_or(&part_path).to_string();
        manifest_lines.push(format!("{phash} *{pname}"));
        let s_manifest = format!("{set_dir}/FROZEN-S.sha256");
        if std::path::Path::new(&s_manifest).exists() {
            return Err(format!("refused: {s_manifest} already exists"));
        }
        std::fs::write(&s_manifest, format!("{phash} *{pname}\n"))
            .map_err(|e| format!("write {s_manifest}: {e}"))?;
        partition_info = serde_json::json!({
            "file": pname,
            "sha256": phash,
            "grant": part.grant,
            "probes": part.probes.len(),
            "manifest": "FROZEN-S.sha256",
        });
        println!("froze partition supplement {part_path}\n  sha256 {phash}\n  manifest: {s_manifest}");
    }
    // The sha256sum-format manifest is the freeze's load-bearing artifact:
    // `sha256sum -c FROZEN.sha256` must pass, in full, forever. (The
    // donor's own FROZEN.sha256 fails that check on its combined files —
    // the defect this unit is under orders not to repeat.)
    let manifest_path = format!("{set_dir}/FROZEN.sha256");
    if std::path::Path::new(&manifest_path).exists() {
        return Err(format!("refused: {manifest_path} already exists"));
    }
    std::fs::write(&manifest_path, manifest_lines.join("\n") + "\n")
        .map_err(|e| format!("write {manifest_path}: {e}"))?;
    let v = serde_json::json!({
        "set_file": set_name,
        "sha256": hash,
        "frozen_at": iso_now(),
        "summary": summary,
        "questions": n_q,
        "questions_by_type": by_type,
        "manifest": "FROZEN.sha256",
        "partition_s": partition_info,
        "protocol": "Frozen before any scored run on this set. Scored once per decision; per-item misses on this split are refused by the harness.",
    });
    std::fs::write(&out_path, serde_json::to_string_pretty(&v).unwrap())
        .map_err(|e| format!("write {out_path}: {e}"))?;
    println!("froze {set}\n  sha256 {hash}\n  {summary}\n  freeze record: {out_path}\n  manifest: {manifest_path}");
    Ok(())
}

/// `reopen-helper --spine D --state D` (WO-M04B): the
/// helper half of the hybrid-reopen proof. Spawned as a
/// fresh process by HybridReopenSystem; opens an index
/// over the spine, restores the persisted state, re-saves
/// it, and prints `docs=<n>` + `state_sha256=<hex>` for
/// the parent to compare against its own fingerprint.
fn cmd_reopen_helper(args: &[String]) -> Result<(), String> {
    let spine = arg(args, "--spine").ok_or("reopen-helper needs --spine")?;
    let state = arg(args, "--state").ok_or("reopen-helper needs --state")?;
    let report = mneme_bench::systems::reopen_helper(
        std::path::Path::new(&spine),
        std::path::Path::new(&state),
    )?;
    println!("{report}");
    Ok(())
}

fn cmd_mcnemar(args: &[String]) -> Result<(), String> {
    let (a_path, b_path) = (args.get(1), args.get(2));
    let (a_path, b_path) = match (a_path, b_path) {
        (Some(a), Some(b)) => (a.clone(), b.clone()),
        _ => return Err("mcnemar needs two --json outputs".into()),
    };
    let load = |p: &str| -> Result<(String, BTreeMap<(String, String), (String, bool)>), String> {
        let raw = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let mut map = BTreeMap::new();
        for q in v["qs"].as_array().ok_or("no qs array")? {
            map.insert(
                (
                    q["scenario"].as_str().unwrap_or("").to_string(),
                    q["id"].as_str().unwrap_or("").to_string(),
                ),
                (
                    q["type"].as_str().unwrap_or("").to_string(),
                    q["top1"].as_bool().unwrap_or(false),
                ),
            );
        }
        Ok((v["config"].as_str().unwrap_or("?").to_string(), map))
    };
    let (ca, a) = load(&a_path)?;
    let (cb, b) = load(&b_path)?;
    println!("A = {ca}\nB = {cb}");
    let keys: Vec<&(String, String)> = a.keys().filter(|k| b.contains_key(*k)).collect();
    if keys.len() != a.len() || keys.len() != b.len() {
        println!(
            "warning: {} vs {} questions, {} paired",
            a.len(),
            b.len(),
            keys.len()
        );
    }
    for (label, types) in [
        ("answerable", vec!["current", "past", "multi", "knowledge-update", "single-session-user"]),
        ("current", vec!["current"]),
        ("past", vec!["past"]),
        ("multi", vec!["multi"]),
    ] {
        let ks: Vec<&&(String, String)> = keys
            .iter()
            .filter(|k| types.contains(&a[*k].0.as_str()))
            .collect();
        if ks.is_empty() {
            continue;
        }
        let only_a = ks.iter().filter(|k| a[**k].1 && !b[**k].1).count() as u64;
        let only_b = ks.iter().filter(|k| !a[**k].1 && b[**k].1).count() as u64;
        let a_hits = ks.iter().filter(|k| a[**k].1).count();
        let b_hits = ks.iter().filter(|k| b[**k].1).count();
        println!(
            "{label:<11} n={:<4} A {a_hits:>3}  B {b_hits:>3}   only-A {only_a:>3}  only-B {only_b:>3}   p={:.4}",
            ks.len(),
            mcnemar_exact(only_a, only_b)
        );
    }
    Ok(())
}

/// Load a bench `--json` output into (config, key -> record) where
/// key = (scenario, question id).
fn load_result_json(
    p: &str,
) -> Result<(String, BTreeMap<(String, String), serde_json::Value>), String> {
    let raw = std::fs::read_to_string(p).map_err(|e| format!("read {p}: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| format!("parse {p}: {e}"))?;
    let mut map = BTreeMap::new();
    for q in v["qs"].as_array().ok_or("no qs array")? {
        map.insert(
            (
                q["scenario"].as_str().unwrap_or("").to_string(),
                q["id"].as_str().unwrap_or("").to_string(),
            ),
            q.clone(),
        );
    }
    Ok((v["config"].as_str().unwrap_or("?").to_string(), map))
}

/// `paired-bootstrap A.json B.json [--iters N] [--out F]` (MSX-132):
/// paired bootstrap significance for A-vs-B on the same questions.
/// Emits, per metric, A's rate, B's rate, the mean paired
/// difference (A - B), its 95% bootstrap CI, and a two-sided
/// bootstrap p-value.
fn cmd_paired_bootstrap(args: &[String]) -> Result<(), String> {
    let (a_path, b_path) = match (args.get(1), args.get(2)) {
        (Some(a), Some(b)) => (a.clone(), b.clone()),
        _ => return Err("paired-bootstrap needs two --json outputs".into()),
    };
    let iters: usize = arg(args, "--iters")
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000);
    let (ca, a) = load_result_json(&a_path)?;
    let (cb, b) = load_result_json(&b_path)?;
    let keys: Vec<&(String, String)> = a.keys().filter(|k| b.contains_key(*k)).collect();
    println!("A = {ca}\nB = {cb}");
    println!("paired questions: {} (A {}, B {})", keys.len(), a.len(), b.len());
    if keys.len() != a.len() || keys.len() != b.len() {
        return Err("result files do not cover identical question sets".into());
    }
    let bool_diffs = |field: &str| -> Vec<f64> {
        keys.iter()
            .map(|k| {
                let x = a[*k][field].as_bool().unwrap_or(false) as u8 as f64;
                let y = b[*k][field].as_bool().unwrap_or(false) as u8 as f64;
                x - y
            })
            .collect()
    };
    let opt_diffs = |field: &str| -> Vec<f64> {
        keys.iter()
            .filter_map(|k| {
                let x = a[*k][field].as_f64()?;
                let y = b[*k][field].as_f64()?;
                Some(x - y)
            })
            .collect()
    };
    let mut rows = Vec::new();
    for (metric, diffs) in [
        ("top1", bool_diffs("top1")),
        ("top3", bool_diffs("top3")),
        ("hit@10", opt_diffs("hit10").into_iter().map(|d| d).collect::<Vec<_>>()),
        ("recall@10", opt_diffs("recall10")),
    ] {
        let diffs: Vec<f64> = if metric == "hit@10" {
            // hit10 is Option<bool> in the records: recompute from the
            // paired Some values only.
            keys.iter()
                .filter_map(|k| {
                    let x = a[*k]["hit10"].as_bool()?;
                    let y = b[*k]["hit10"].as_bool()?;
                    Some(x as u8 as f64 - y as u8 as f64)
                })
                .collect()
        } else {
            diffs
        };
        let (mean, lo, hi, p) = mneme_bench::stats::paired_bootstrap(&diffs, iters, 0x132)
            .ok_or("empty metric")?;
        let n = diffs.len();
        let a_rate = match metric {
            "top1" | "top3" => {
                keys.iter().filter(|k| a[**k][metric].as_bool().unwrap_or(false)).count() as f64
                    / n as f64
            }
            "hit@10" => {
                keys.iter()
                    .filter_map(|k| a[*k]["hit10"].as_bool())
                    .map(|b| b as u8 as f64)
                    .sum::<f64>()
                    / n as f64
            }
            _ => keys
                .iter()
                .filter_map(|k| a[*k]["recall10"].as_f64())
                .sum::<f64>()
                / n as f64,
        };
        let b_rate = a_rate - mean;
        println!(
            "{metric:<10} n={n:<4} A {a_rate:.4}  B {b_rate:.4}  diff {mean:+.4}  95% CI [{lo:+.4}, {hi:+.4}]  p={p:.4}"
        );
        rows.push(serde_json::json!({
            "metric": metric, "n": n, "a": a_rate, "b": b_rate,
            "diff_mean": mean, "ci95_lo": lo, "ci95_hi": hi, "p_value": p,
            "bootstrap_iters": iters,
        }));
    }
    if let Some(out) = arg(args, "--out") {
        let v = serde_json::json!({"a_config": ca, "b_config": cb, "metrics": rows});
        std::fs::write(&out, serde_json::to_string_pretty(&v).unwrap())
            .map_err(|e| format!("write {out}: {e}"))?;
        println!("wrote {out}");
    }
    Ok(())
}

/// `stratified --set F --results R.json [--out F]` (MSX-138):
/// per-stratum metrics over an existing bench result. Strata
/// are deterministic tags over the frozen questions (a question
/// may carry several): temporal = type current|past;
/// multi-hop = type multi; negation = type absent or a negation
/// token in the text; entity-dense = >= 2 distinct capitalised
/// entity tokens in the text. Each stratum reports n, top-1
/// with a Wilson 95% CI, and mean recall@10 with a bootstrap
/// 95% CI (answerable subset).
fn cmd_stratified(args: &[String]) -> Result<(), String> {
    let set = arg(args, "--set").ok_or("stratified needs --set")?;
    let results = arg(args, "--results").ok_or("stratified needs --results")?;
    let scenarios = load_set(&set)?;
    let (_cfg, res) = load_result_json(&results)?;
    let neg_tokens = ["not", "no", "never", "none", "no longer"];
    let mut strata: BTreeMap<&str, Vec<serde_json::Value>> = BTreeMap::new();
    for sc in &scenarios {
        for q in &sc.questions {
            let key = (sc.scenario.clone(), q.id.clone());
            let Some(rec) = res.get(&key) else { continue };
            let text_l = q.text.to_lowercase();
            let mut ents: Vec<String> = Vec::new();
            for w in q.text.split(|c: char| !c.is_alphanumeric()) {
                if w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
                    && w.len() > 1
                    && !ents.contains(&w.to_string())
                {
                    ents.push(w.to_string());
                }
            }
            let mut tags: Vec<&str> = Vec::new();
            if q.qtype == "current" || q.qtype == "past" {
                tags.push("temporal");
            }
            if q.qtype == "multi" {
                tags.push("multi-hop");
            }
            if q.qtype == "absent"
                || neg_tokens.iter().any(|t| text_l.split(|c: char| !c.is_alphanumeric()).any(|w| w == *t))
            {
                tags.push("negation");
            }
            if ents.len() >= 2 {
                tags.push("entity-dense");
            }
            for t in tags {
                strata.entry(t).or_default().push(rec.clone());
            }
        }
    }
    let mut rows = Vec::new();
    for name in ["temporal", "multi-hop", "negation", "entity-dense"] {
        let recs = strata.get(name).cloned().unwrap_or_default();
        let n = recs.len() as u64;
        let k = recs.iter().filter(|r| r["top1"].as_bool().unwrap_or(false)).count() as u64;
        let (rate, lo, hi) = mneme_bench::stats::wilson(k, n).unwrap_or((0.0, 0.0, 0.0));
        let recalls: Vec<f64> = recs.iter().filter_map(|r| r["recall10"].as_f64()).collect();
        let (rmean, rlo, rhi) =
            mneme_bench::stats::mean_bootstrap_ci(&recalls, 10_000, 0x138)
                .unwrap_or((0.0, 0.0, 0.0));
        println!(
            "{name:<14} n={n:<4} top1 {rate:5.1}% [{lo:5.1}–{hi:5.1}]  ({k}/{n})   recall@10 mean {rmean:.4} [{rlo:.4}–{rhi:.4}] (n={})",
            recalls.len()
        );
        rows.push(serde_json::json!({
            "stratum": name, "n": n, "top1_hits": k,
            "top1_pct": rate, "top1_ci95_lo": lo, "top1_ci95_hi": hi,
            "recall10_n": recalls.len(), "recall10_mean": rmean,
            "recall10_ci95_lo": rlo, "recall10_ci95_hi": rhi,
        }));
    }
    if let Some(out) = arg(args, "--out") {
        let v = serde_json::json!({"set": set, "results": results, "strata": rows});
        std::fs::write(&out, serde_json::to_string_pretty(&v).unwrap())
            .map_err(|e| format!("write {out}: {e}"))?;
        println!("wrote {out}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    let result: Result<(), String> = match cmd {
        "score" => cmd_score(&args),
        "partition" => cmd_partition(&args),
        "validate" => {
            let set = arg(&args, "--set").unwrap_or_default();
            match load_set(&set) {
                Ok(scenarios) => {
                    let (errors, warnings, summary) = validate(&scenarios);
                    println!("{summary}");
                    for w in &warnings {
                        println!("  warn: {w}");
                    }
                    for e in &errors {
                        println!("  ERROR: {e}");
                    }
                    if errors.is_empty() {
                        println!("valid ({} warnings)", warnings.len());
                        Ok(())
                    } else {
                        Err(format!("{} hard errors", errors.len()))
                    }
                }
                Err(e) => Err(e),
            }
        }
        "freeze" => cmd_freeze(&args),
        "verify-freeze" => {
            let set = arg(&args, "--set").unwrap_or_default();
            match verify_freeze_for(&set) {
                Ok(h) => {
                    println!("freeze OK for {set}: sha256 {h}");
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        "probe" => {
            print!("{}", probe());
            Ok(())
        }
        "mcnemar" => cmd_mcnemar(&args),
        "paired-bootstrap" => cmd_paired_bootstrap(&args),
        "stratified" => cmd_stratified(&args),
        "reopen-helper" => cmd_reopen_helper(&args),
        _ => Err("usage: mneme-bench <score|partition|validate|freeze|verify-freeze|probe|mcnemar|paired-bootstrap|stratified|reopen-helper> [args]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
