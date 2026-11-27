//! Scoring: protocol enforcement and metric computation.
//!
//! Protocol (SPEC §5.1, inherited from the donor):
//! - statements are fed one at a time, in date order (bleed-free);
//! - test splits report aggregates only — per-item misses are refused by
//!   the CLI for any split whose name starts with "test";
//! - change detection is scored by (old, successor) pairs, exactly as the
//!   donor counts them; wrong retirements are retirements of statements
//!   gold says were never replaced.

use crate::dataset::{ingest_order, replaced_ever, truth_pairs, Question, Scenario};
use crate::stats::fmt_rate;
use crate::systems::make_system;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize)]
pub struct QRecord {
    pub scenario: String,
    pub id: String,
    #[serde(rename = "type")]
    pub qtype: String,
    pub top1: bool,
    pub top3: bool,
    pub all_k2: Option<bool>,
    pub hit10: Option<bool>,
    pub recall10: Option<f64>,
    pub empty: bool,
    pub stale_top: Option<bool>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct SupTally {
    pub true_pairs: u64,
    pub predicted: u64,
    pub correct: u64,
    /// Predicted pairs whose old statement gold says was never replaced
    /// (the donor's "mistaken retirements").
    pub false_retire: u64,
    /// All predicted pairs that are not exactly right.
    pub fp_pairs: u64,
}

#[derive(Debug, Serialize)]
pub struct RunOutput {
    pub config: String,
    pub sup: SupTally,
    pub loaded_statements: u64,
    pub qs: Vec<QRecord>,
}

/// Score one question against a ranked hit list. `replaced` is the scenario's
/// gold replaced-ever set (used for the stale check when the question does
/// not carry its own `stale_ids`, as LongMemEval questions do).
pub fn score_question(
    scenario: &str,
    q: &Question,
    hits: &[String],
    replaced: &BTreeSet<String>,
) -> QRecord {
    let answers: BTreeSet<&str> = q.answer_ids.iter().map(|s| s.as_str()).collect();
    let hit_set: BTreeSet<&str> = hits.iter().map(|s| s.as_str()).collect();
    let top1 = !hits.is_empty() && answers.contains(hits[0].as_str());
    let top3 = hits.iter().take(3).any(|h| answers.contains(h.as_str()));
    let (all_k2, hit10, recall10) = if answers.is_empty() {
        (None, None, None)
    } else {
        let k = answers.len();
        let all = answers.iter().all(|a| hits.iter().take(k + 2).any(|h| h == a));
        let inter10 = answers.iter().filter(|a| hit_set.contains(**a)).count();
        (
            if q.qtype == "multi" { Some(all) } else { None },
            Some(inter10 > 0),
            Some(inter10 as f64 / k as f64),
        )
    };
    let stale_top = if !q.stale_ids.is_empty() {
        Some(!hits.is_empty() && q.stale_ids.contains(&hits[0]))
    } else if q.qtype == "current" {
        Some(!hits.is_empty() && replaced.contains(&hits[0]))
    } else {
        None
    };
    QRecord {
        scenario: scenario.to_string(),
        id: q.id.clone(),
        qtype: q.qtype.clone(),
        top1,
        top3,
        all_k2,
        hit10,
        recall10,
        empty: hits.is_empty(),
        stale_top,
    }
}

/// Run one system over a whole set under one query mode.
pub fn run_set(
    scenarios: &[Scenario],
    system_name: &str,
    mode: &str,
) -> Result<RunOutput, String> {
    let oracle = mode == "oracle";
    let mut out = RunOutput {
        config: format!("system={system_name} mode={mode}"),
        sup: SupTally::default(),
        loaded_statements: 0,
        qs: Vec::new(),
    };
    for sc in scenarios {
        let mut sys = make_system(system_name)?;
        let truth = truth_pairs(sc);
        let replaced = replaced_ever(sc);
        let mut predicted: BTreeSet<(String, String)> = BTreeSet::new();
        for stmt in ingest_order(sc) {
            out.loaded_statements += 1;
            for old in sys.ingest(stmt) {
                predicted.insert((old, stmt.id.clone()));
            }
        }
        out.sup.true_pairs += truth.len() as u64;
        out.sup.predicted += predicted.len() as u64;
        out.sup.correct += predicted.intersection(&truth).count() as u64;
        out.sup.false_retire += predicted
            .iter()
            .filter(|(old, _)| !replaced.contains(old))
            .count() as u64;
        out.sup.fp_pairs += predicted.difference(&truth).count() as u64;
        for q in &sc.questions {
            let reference = if oracle {
                q.as_of.as_deref().unwrap_or(sc.today.as_str())
            } else {
                sc.today.as_str()
            };
            let hits = sys.search(&q.text, reference, oracle, 10);
            out.qs.push(score_question(&sc.scenario, q, &hits, &replaced));
        }
    }
    Ok(out)
}

/// splitmix64 — small deterministic PRNG (stable across runs and
/// platforms; no entropy source, so the negative control is a
/// reproducible measurement, not a sample of luck).
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn seed_for(scenario: &str, qid: &str) -> u64 {
    // FNV-1a over the question's stable identity.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in scenario.bytes().chain([0u8]).chain(qid.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The negative-control random-retrieval baseline (MSX-139): for every
/// question, return 10 statement ids drawn uniformly at random from
/// the WHOLE set's statement pool (all scenarios — a retriever with no
/// scoping, no ranking signal, no temporal resolution). Scored with
/// the same `score_question` as every real system, so its numbers sit
/// beside theirs honestly. Expected mean recall@10 ≈ 10 / pool size.
///
/// Statement identity is (scenario, id): Blind-Estate ids are
/// scenario-local — every scenario reuses s1..sN — so a pool keyed
/// by bare id collapses ~350 distinct statements to ~30 symbols,
/// and a drawn namesake from another scenario scores as a hit for
/// the question's own gold statement. That measured symbol
/// frequency, not retrieval (v1 came out at 0.3054 ≈ 10/30 against
/// this doc's 10/pool-size expectation). The pool below is the
/// set's distinct statements; a drawn statement is passed to the
/// scorer under its bare id only for its own scenario's questions —
/// for any other scenario it is a different statement, passed as a
/// qualified token that matches no answer id.
pub fn random_baseline(scenarios: &[Scenario]) -> RunOutput {
    let mut pool: Vec<(&str, &str)> = Vec::new();
    for sc in scenarios {
        for st in &sc.statements {
            pool.push((sc.scenario.as_str(), st.id.as_str()));
        }
    }
    pool.sort();
    pool.dedup();
    let mut out = RunOutput {
        config: "system=random-negative-control mode=question".to_string(),
        sup: SupTally::default(),
        loaded_statements: pool.len() as u64,
        qs: Vec::new(),
    };
    for sc in scenarios {
        let replaced = replaced_ever(sc);
        for q in &sc.questions {
            let mut state = seed_for(&sc.scenario, &q.id);
            // Partial Fisher–Yates: 10 distinct draws from the pool.
            let mut idx: Vec<usize> = (0..pool.len()).collect();
            let k = 10.min(idx.len());
            for i in 0..k {
                let j = i + (splitmix64(&mut state) % (idx.len() - i) as u64) as usize;
                idx.swap(i, j);
            }
            let hits: Vec<String> = idx[..k]
                .iter()
                .map(|&i| {
                    let (scen, id) = pool[i];
                    if scen == sc.scenario.as_str() {
                        id.to_string()
                    } else {
                        format!("{scen}::{id}")
                    }
                })
                .collect();
            out.qs.push(score_question(&sc.scenario, q, &hits, &replaced));
        }
    }
    out
}

/// Mean recall@10 over answerable questions (None when there are none).
pub fn mean_recall10(qs: &[QRecord]) -> Option<f64> {
    let ans: Vec<&QRecord> = qs.iter().filter(|q| q.recall10.is_some()).collect();
    if ans.is_empty() {
        None
    } else {
        Some(ans.iter().map(|q| q.recall10.unwrap_or(0.0)).sum::<f64>() / ans.len() as f64)
    }
}

/// The stale-first rate over questions that carry a stale verdict.
pub fn stale_first_rate(qs: &[QRecord]) -> Option<f64> {
    let sel: Vec<&QRecord> = qs.iter().filter(|q| q.stale_top.is_some()).collect();
    if sel.is_empty() {
        None
    } else {
        Some(sel.iter().filter(|q| q.stale_top.unwrap_or(false)).count() as f64 / sel.len() as f64)
    }
}

/// MSX-151 regression alarm: a Blind-Estate v1 run fails when its
/// stale-first rate exceeds 6.0% (the frozen WO-M04/M04C level).
/// Exactly 6.0% passes — the alarm fires on *exceeding* the budget.
pub const V1_STALE_FIRST_BUDGET: f64 = 0.06;

pub fn stale_first_alarm(qs: &[QRecord]) -> Option<f64> {
    stale_first_rate(qs).filter(|r| *r > V1_STALE_FIRST_BUDGET)
}

fn rate_line(label: &str, sel: &[&QRecord], f: impl Fn(&QRecord) -> bool) -> String {
    let k = sel.iter().filter(|q| f(q)).count() as u64;
    format!("{label:<12}{}", fmt_rate(k, sel.len() as u64))
}

pub fn print_report(out: &RunOutput, set_label: &str) {
    let qs: Vec<&QRecord> = out.qs.iter().collect();
    println!("\n{set_label}: {} questions", qs.len());
    let mut types: Vec<&str> = Vec::new();
    for q in &qs {
        if !types.contains(&q.qtype.as_str()) {
            types.push(q.qtype.as_str());
        }
    }
    for t in &types {
        let sub: Vec<&QRecord> = qs.iter().filter(|q| &q.qtype == t).copied().collect();
        if sub.iter().all(|q| q.hit10.is_none()) {
            // Answer-less type (absent): top-1/top-3 are undefined; the
            // empty-result rate below is the metric.
            continue;
        }
        println!(
            "{}",
            rate_line(&format!("{t} top-1"), &sub, |q| q.top1)
        );
        println!("{}", rate_line(&format!("{t} top-3"), &sub, |q| q.top3));
        let multi: Vec<&QRecord> = sub.iter().filter(|q| q.all_k2.is_some()).copied().collect();
        if !multi.is_empty() {
            println!(
                "{}",
                rate_line("  all-in-k+2", &multi, |q| q.all_k2.unwrap_or(false))
            );
        }
    }
    let answerable: Vec<&QRecord> = qs
        .iter()
        .filter(|q| q.hit10.is_some())
        .copied()
        .collect();
    println!("{}", rate_line("answerable top-1", &answerable, |q| q.top1));
    println!("{}", rate_line("answerable top-3", &answerable, |q| q.top3));
    println!(
        "{}",
        rate_line("answerable hit@10", &answerable, |q| q.hit10.unwrap_or(false))
    );
    if !answerable.is_empty() {
        let mean_recall = answerable
            .iter()
            .map(|q| q.recall10.unwrap_or(0.0))
            .sum::<f64>()
            / answerable.len() as f64;
        println!("mean recall@10 (answerable): {:.1}%", 100.0 * mean_recall);
    }
    let stale: Vec<&QRecord> = qs.iter().filter(|q| q.stale_top.is_some()).copied().collect();
    if !stale.is_empty() {
        println!(
            "{}",
            rate_line("stale-first", &stale, |q| q.stale_top.unwrap_or(false))
        );
    }
    let absent: Vec<&QRecord> = qs
        .iter()
        .filter(|q| q.hit10.is_none())
        .copied()
        .collect();
    if !absent.is_empty() {
        println!(
            "{}",
            rate_line("absent: empty result", &absent, |q| q.empty)
        );
    }
    let sup = &out.sup;
    if sup.true_pairs > 0 {
        println!("\nchange detection (by old→successor pair)");
        println!("  recall     {}", fmt_rate(sup.correct, sup.true_pairs));
        println!("  precision  {}", fmt_rate(sup.correct, sup.predicted));
        println!(
            "  wrong retirements: {} of {} predicted (pairs retiring a never-replaced statement)",
            sup.false_retire, sup.predicted
        );
        println!("  false pairs total: {}", sup.fp_pairs);
    } else if sup.predicted > 0 {
        println!(
            "\nchange detection: {} decisions made, unscored — this set carries no gold supersession labels",
            sup.predicted
        );
    }
    println!("loaded statements: {}", out.loaded_statements);
}

/// The acceptance probe: prove the stale-first metric actually moves.
/// (a) scorer-level: a deliberately wrong ranking (stale fact first) must
/// score stale-first = 1/1; the corrected ranking must score 0/1.
/// (b) end-to-end: both baselines run the probe scenario for real.
pub fn probe() -> String {
    use crate::dataset::{Question, Scenario, Statement};
    let sc = Scenario {
        scenario: "probe-stale-first".to_string(),
        today: "2026-11-01".to_string(),
        statements: vec![
            Statement {
                id: "s1".into(),
                date: "2026-01-05".into(),
                text: "My phone is an iPhone 12 and the battery still lasts all day".into(),
                replaces: vec![],
            },
            Statement {
                id: "s2".into(),
                date: "2026-03-14".into(),
                text: "Took the bus to the market on Saturday and bought tulips".into(),
                replaces: vec![],
            },
            Statement {
                id: "s3".into(),
                date: "2026-06-10".into(),
                text: "Got a Pixel 9 today, finally replaced the old iPhone".into(),
                replaces: vec!["s1".into()],
            },
        ],
        questions: vec![Question {
            id: "q1".into(),
            text: "What phone do I have?".into(),
            qtype: "current".into(),
            answer_ids: vec!["s3".into()],
            as_of: None,
            stale_ids: vec![],
        }],
    };
    let replaced = replaced_ever(&sc);
    let q = &sc.questions[0];
    let wrong = score_question(&sc.scenario, q, &["s1".into(), "s3".into()], &replaced);
    let right = score_question(&sc.scenario, q, &["s3".into(), "s1".into()], &replaced);
    let mut s = String::new();
    s += "stale-first probe\n";
    s += &format!(
        "  deliberately-wrong ranking [s1, s3]: stale_top = {:?} (must be Some(true))\n",
        wrong.stale_top
    );
    s += &format!(
        "  corrected ranking        [s3, s1]: stale_top = {:?} (must be Some(false))\n",
        right.stale_top
    );
    assert_eq!(wrong.stale_top, Some(true), "metric did not register the stale hit");
    assert_eq!(right.stale_top, Some(false), "metric fired on a correct ranking");
    for name in ["sim", "bm25"] {
        let out = run_set(std::slice::from_ref(&sc), name, "question").expect("probe run");
        let rec = &out.qs[0];
        s += &format!(
            "  end-to-end {name}: top1={} stale_top={:?}\n",
            rec.top1, rec.stale_top
        );
    }
    s += "probe OK: the stale-first metric moves.\n";
    s
}

/// Structural + label-consistency validation of a set. Hard errors make a
/// set unfreezable; warnings are label smells for the adjudication pass.
pub fn validate(scenarios: &[Scenario]) -> (Vec<String>, Vec<String>, String) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let (mut n_stmt, mut n_pairs, mut n_q) = (0u64, 0u64, 0u64);
    for sc in scenarios {
        let ids: BTreeSet<&str> = sc.statements.iter().map(|s| s.id.as_str()).collect();
        if ids.len() != sc.statements.len() {
            errors.push(format!("{}: duplicate statement ids", sc.scenario));
        }
        let date_of: std::collections::HashMap<&str, &str> = sc
            .statements
            .iter()
            .map(|s| (s.id.as_str(), s.date.as_str()))
            .collect();
        for st in &sc.statements {
            n_stmt += 1;
            for old in &st.replaces {
                n_pairs += 1;
                match date_of.get(old.as_str()) {
                    None => errors.push(format!(
                        "{}: {} replaces unknown id {old}",
                        sc.scenario, st.id
                    )),
                    Some(d) if *d > st.date.as_str() => errors.push(format!(
                        "{}: {} (dated {}) replaces later statement {old} (dated {d})",
                        sc.scenario, st.id, st.date
                    )),
                    _ => {}
                }
            }
        }
        // gold chain state: who is retired, and by when
        let mut retired_by_date: Vec<(&str, &str)> = Vec::new(); // (old, successor date)
        for st in &sc.statements {
            for old in &st.replaces {
                retired_by_date.push((old.as_str(), st.date.as_str()));
            }
        }
        let retired_ever: BTreeSet<&str> = retired_by_date.iter().map(|(o, _)| *o).collect();
        for q in &sc.questions {
            n_q += 1;
            for a in &q.answer_ids {
                if !ids.contains(a.as_str()) {
                    errors.push(format!(
                        "{}: question {} answers unknown id {a}",
                        sc.scenario, q.id
                    ));
                }
            }
            match q.qtype.as_str() {
                "past" => {
                    let as_of = match &q.as_of {
                        Some(d) => d.as_str(),
                        None => {
                            errors.push(format!(
                                "{}: past question {} has no as_of",
                                sc.scenario, q.id
                            ));
                            continue;
                        }
                    };
                    for a in &q.answer_ids {
                        let stated = date_of.get(a.as_str()).copied().unwrap_or("");
                        if stated > as_of {
                            warnings.push(format!(
                                "{}: past {} answers {a}, stated {stated} after as_of {as_of}",
                                sc.scenario, q.id
                            ));
                        }
                        if retired_by_date
                            .iter()
                            .any(|(o, d)| *o == a.as_str() && *d <= as_of)
                        {
                            warnings.push(format!(
                                "{}: past {} answers {a}, already replaced by {as_of}",
                                sc.scenario, q.id
                            ));
                        }
                    }
                }
                "current" | "multi" => {
                    for a in &q.answer_ids {
                        if retired_ever.contains(a.as_str()) {
                            warnings.push(format!(
                                "{}: {} {} answers {a}, which gold retires later",
                                sc.scenario, q.qtype, q.id
                            ));
                        }
                    }
                    if q.qtype == "multi" && q.answer_ids.len() < 2 {
                        warnings.push(format!(
                            "{}: multi {} has fewer than 2 answers",
                            sc.scenario, q.id
                        ));
                    }
                }
                "absent" => {
                    if !q.answer_ids.is_empty() {
                        errors.push(format!(
                            "{}: absent question {} has answers",
                            sc.scenario, q.id
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    let summary = format!(
        "{} scenarios, {n_stmt} statements, {n_pairs} replaces-pairs, {n_q} questions",
        scenarios.len()
    );
    (errors, warnings, summary)
}
