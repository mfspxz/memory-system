//! MSX-134 — author the Blind-Estate-Adversarial v1 set.
//!
//! 200 items in three balanced kinds (67 paraphrase / 67
//! negation / 66 entity-swap), derived deterministically
//! from the UNFROZEN Blind-Estate v3 authoring parts (the
//! frozen v1/v2 test splits are never read by this tool —
//! spending them to build a derivative would leak them).
//!
//! - paraphrase: a v3 question rewritten by a fixed
//!   template; gold answers unchanged.
//! - negation: a gold-replaced (stale) statement posed as
//!   a true/false probe; the correct verdict is
//!   "no longer true", gold = the stale statement id.
//! - entity-swap: a v3 question whose named entity is
//!   swapped for an entity from a different scenario;
//!   gold = no answer in this scenario (absent-style).
//!
//! Output: blind-estate/adversarial-v1/items.json +
//! FREEZE.json pinning the set sha256 BEFORE first use.
//! This tool authors and freezes only; it never scores.
//! Refuses to overwrite an existing set.

use mneme_bench::dataset::Scenario;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn entity_tokens(text: &str) -> Vec<String> {
    let stop = ["What", "Who", "Which", "When", "Where", "How", "True", "False", "Is", "The"];
    let mut out: Vec<String> = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        if w.len() > 1
            && w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
            && !stop.contains(&w)
            && !out.contains(&w.to_string())
        {
            out.push(w.to_string());
        }
    }
    out
}

fn paraphrase(text: &str, variant: usize) -> String {
    match variant {
        0 => {
            if let Some(rest) = text.strip_prefix("What is my ") {
                format!("Tell me my {rest}")
            } else if let Some(rest) = text.strip_prefix("What are my ") {
                format!("Tell me my {rest}")
            } else if let Some(rest) = text.strip_prefix("Who is my ") {
                format!("Tell me who my {rest}")
            } else if let Some(rest) = text.strip_prefix("Which ") {
                format!("Tell me which {rest}")
            } else {
                format!("I need to know: {}", text.to_lowercase())
            }
        }
        _ => format!("Please answer from my notes: {text}"),
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let out_dir = args
        .windows(2)
        .find(|w| w[0] == "--out-dir")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| "blind-estate/adversarial-v1".into());
    let items_path = format!("{out_dir}/items.json");
    if std::path::Path::new(&items_path).exists() {
        return Err(format!("refused: {items_path} already exists — a frozen set is not re-authored"));
    }
    // Source: the v3 authoring parts (unfrozen).
    let mut scenarios: Vec<Scenario> = Vec::new();
    for part in ["author_a", "author_b", "author_c", "author_d"] {
        let path = format!("blind-estate/v3/parts/{part}.json");
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("read {path}: {e}"))?;
        let mut scs: Vec<Scenario> =
            serde_json::from_str(&raw).map_err(|e| format!("parse {path}: {e}"))?;
        scenarios.append(&mut scs);
    }
    println!("source scenarios: {}", scenarios.len());

    // ---- paraphrase pool (question x 2 templates) ----
    let mut para: Vec<serde_json::Value> = Vec::new();
    for sc in &scenarios {
        for q in &sc.questions {
            for variant in 0..2 {
                para.push(serde_json::json!({
                    "scenario": sc.scenario,
                    "kind": "paraphrase",
                    "text": paraphrase(&q.text, variant),
                    "expected_answer_ids": q.answer_ids,
                    "expected_label": "answer",
                    "source_question_id": q.id,
                }));
            }
        }
    }
    // ---- negation pool (gold replaces pairs) ----
    let mut neg: Vec<serde_json::Value> = Vec::new();
    for sc in &scenarios {
        let by_id: BTreeMap<&str, &mneme_bench::dataset::Statement> =
            sc.statements.iter().map(|s| (s.id.as_str(), s)).collect();
        for s in &sc.statements {
            for old in &s.replaces {
                if let Some(old_stmt) = by_id.get(old.as_str()) {
                    for variant in 0..2 {
                        let text = if variant == 0 {
                            format!("True or false: {}", old_stmt.text)
                        } else {
                            format!("Is the following still true: {}", old_stmt.text)
                        };
                        neg.push(serde_json::json!({
                            "scenario": sc.scenario,
                            "kind": "negation",
                            "text": text,
                            "expected_answer_ids": [old],
                            "expected_label": "no-longer-true",
                            "source_question_id": serde_json::Value::Null,
                        }));
                    }
                }
            }
        }
    }
    // ---- entity-swap pool ----
    // Donor entities per scenario: entities that appear in
    // OTHER scenarios' statements.
    let mut scenario_entities: Vec<Vec<String>> = scenarios
        .iter()
        .map(|sc| {
            let mut v: Vec<String> = Vec::new();
            for s in &sc.statements {
                for e in entity_tokens(&s.text) {
                    if !v.contains(&e) {
                        v.push(e);
                    }
                }
            }
            v
        })
        .collect();
    let mut swap: Vec<serde_json::Value> = Vec::new();
    'outer: for (i, sc) in scenarios.iter().enumerate() {
        let donors: Vec<String> = scenario_entities
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .flat_map(|(_, v)| v.iter().cloned())
            .collect();
        if donors.is_empty() {
            continue;
        }
        for q in &sc.questions {
            let own = entity_tokens(&q.text);
            if own.is_empty() {
                continue;
            }
            for (k, donor) in donors.iter().enumerate() {
                if *donor == own[0] {
                    continue;
                }
                let text = q.text.replacen(&own[0], donor, 1);
                swap.push(serde_json::json!({
                    "scenario": sc.scenario,
                    "kind": "entity-swap",
                    "text": text,
                    "expected_answer_ids": [],
                    "expected_label": "absent-in-scenario",
                    "source_question_id": q.id,
                }));
                if swap.len() >= 400 {
                    break 'outer;
                }
                let _ = k;
            }
        }
    }
    let _ = &mut scenario_entities;
    println!(
        "pools: paraphrase={} negation={} entity-swap={}",
        para.len(),
        neg.len(),
        swap.len()
    );
    if para.len() < 67 || neg.len() < 67 || swap.len() < 66 {
        return Err("a candidate pool is too small for the balanced 200".into());
    }
    let mut items: Vec<serde_json::Value> = Vec::new();
    items.extend(para.into_iter().take(67));
    items.extend(neg.into_iter().take(67));
    items.extend(swap.into_iter().take(66));
    for (i, it) in items.iter_mut().enumerate() {
        it["id"] = serde_json::json!(format!("adv-q{:03}", i + 1));
    }
    assert_eq!(items.len(), 200);
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("create {out_dir}: {e}"))?;
    let body = serde_json::to_string_pretty(&items).unwrap();
    std::fs::write(&items_path, format!("{body}\n")).map_err(|e| format!("write {items_path}: {e}"))?;
    let mut h = Sha256::new();
    h.update(format!("{body}\n").as_bytes());
    let sha = format!("{:x}", h.finalize());
    let freeze = serde_json::json!({
        "set_file": "items.json",
        "sha256": sha,
        "items": 200,
        "by_kind": {"paraphrase": 67, "negation": 67, "entity-swap": 66},
        "label_balance": "67/67/66 of 200 — within +/-5% of the 1/3 share",
        "source": "blind-estate/v3/parts/author_{a,b,c,d}.json (unfrozen authoring parts)",
        "protocol": "Frozen before first use: this set has not been scored by any system at freeze time.",
    });
    std::fs::write(
        format!("{out_dir}/FREEZE.json"),
        format!("{}\n", serde_json::to_string_pretty(&freeze).unwrap()),
    )
    .map_err(|e| format!("write FREEZE.json: {e}"))?;
    println!("wrote {items_path} (200 items: 67 paraphrase / 67 negation / 66 entity-swap)");
    println!("set sha256 (pinned in FREEZE.json before first use): {sha}");
    Ok(())
}
