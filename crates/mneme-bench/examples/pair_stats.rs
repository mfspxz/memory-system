//! WO-M07 gate arithmetic: paired comparison of two
//! mneme-bench `--json` outputs (A = before, B = after).
//! Prints, over the questions both runs share: top-1 and
//! top-3 rates with exact McNemar discordants and p, the
//! stale-first counts, mean recall@10, and the absent
//! empty-result counts. Aggregate-only, like the harness.

use mneme_bench::stats::mcnemar_exact;
use std::collections::BTreeMap;

#[derive(Default, Clone)]
struct Q {
    top1: bool,
    top3: bool,
    stale: Option<bool>,
    recall10: Option<f64>,
    hit10: Option<bool>,
    empty: bool,
}

fn load(path: &str) -> (String, BTreeMap<(String, String), Q>) {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let v: serde_json::Value = serde_json::from_str(&raw).expect("json");
    let mut map = BTreeMap::new();
    for q in v["qs"].as_array().expect("qs array") {
        let key = (
            q["scenario"].as_str().unwrap_or("").to_string(),
            q["id"].as_str().unwrap_or("").to_string(),
        );
        map.insert(
            key,
            Q {
                top1: q["top1"].as_bool().unwrap_or(false),
                top3: q["top3"].as_bool().unwrap_or(false),
                stale: q["stale_top"].as_bool(),
                recall10: q["recall10"].as_f64(),
                hit10: q["hit10"].as_bool(),
                empty: q["empty"].as_bool().unwrap_or(false),
            },
        );
    }
    (v["config"].as_str().unwrap_or("?").to_string(), map)
}

fn paired(label: &str, a: &[&Q], b: &[&Q], fa: impl Fn(&Q) -> bool, fb: impl Fn(&Q) -> bool) {
    let n = a.len();
    let ka = a.iter().filter(|q| fa(q)).count();
    let kb = b.iter().filter(|q| fb(q)).count();
    let only_a = a.iter().zip(b.iter()).filter(|(x, y)| fa(x) && !fb(y)).count() as u64;
    let only_b = a.iter().zip(b.iter()).filter(|(x, y)| !fa(x) && fb(y)).count() as u64;
    println!(
        "{label:<16} n={n:<4} A {:>5.1}%  B {:>5.1}%   only-A {only_a:>3}  only-B {only_b:>3}   McNemar p={:.4}",
        100.0 * ka as f64 / n as f64,
        100.0 * kb as f64 / n as f64,
        mcnemar_exact(only_a, only_b)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (a_path, b_path) = (&args[1], &args[2]);
    let (ca, a) = load(a_path);
    let (cb, b) = load(b_path);
    println!("A = {ca}  ({a_path})\nB = {cb}  ({b_path})");
    let keys: Vec<&(String, String)> = a.keys().filter(|k| b.contains_key(*k)).collect();
    println!("paired questions: {}", keys.len());

    let ans: Vec<&(String, String)> = keys
        .iter()
        .filter(|k| a[*k].hit10.is_some())
        .copied()
        .collect();
    let av: Vec<&Q> = ans.iter().map(|k| &a[*k]).collect();
    let bv: Vec<&Q> = ans.iter().map(|k| &b[*k]).collect();
    paired("top-1", &av, &bv, |q| q.top1, |q| q.top1);
    paired("top-3", &av, &bv, |q| q.top3, |q| q.top3);

    let stale: Vec<&(String, String)> = keys
        .iter()
        .filter(|k| a[*k].stale.is_some() && b[*k].stale.is_some())
        .copied()
        .collect();
    let sa: Vec<&Q> = stale.iter().map(|k| &a[*k]).collect();
    let sb: Vec<&Q> = stale.iter().map(|k| &b[*k]).collect();
    paired("stale-first", &sa, &sb, |q| q.stale == Some(true), |q| q.stale == Some(true));

    let ra: f64 = av.iter().map(|q| q.recall10.unwrap_or(0.0)).sum::<f64>() / av.len() as f64;
    let rb: f64 = bv.iter().map(|q| q.recall10.unwrap_or(0.0)).sum::<f64>() / bv.len() as f64;
    println!(
        "mean recall@10   A {:.1}%  B {:.1}%  (delta {:+.1} pts)",
        100.0 * ra,
        100.0 * rb,
        100.0 * (rb - ra)
    );

    let absent_a = keys.iter().filter(|k| a[*k].hit10.is_none() && a[*k].empty).count();
    let absent_b = keys.iter().filter(|k| b[*k].hit10.is_none() && b[*k].empty).count();
    let absent_n = keys.iter().filter(|k| a[*k].hit10.is_none()).count();
    println!("absent empty-result: A {absent_a}/{absent_n}  B {absent_b}/{absent_n}");
}
