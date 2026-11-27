//! Dataset types for blind memory evaluation sets.
//!
//! The on-disk shape is the donor's (`scripts/blind_memory` in the Primnox
//! tree): a JSON array of scenarios, each with dated first-person statements
//! carrying gold `replaces` links, and questions with gold `answer_ids`.
//! LongMemEval scenarios in the donor's `lme_e2e` shape use the same structs:
//! statements there simply omit `replaces`, and questions carry `stale_ids`.

use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Deserialize)]
pub struct Statement {
    pub id: String,
    pub date: String, // YYYY-MM-DD, lexicographic order == chronological order
    pub text: String,
    #[serde(default)]
    pub replaces: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(rename = "type")]
    pub qtype: String, // current | past | multi | absent | knowledge-update | single-session-user
    #[serde(default)]
    pub answer_ids: Vec<String>,
    #[serde(default)]
    pub as_of: Option<String>,
    #[serde(default)]
    pub stale_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scenario {
    pub scenario: String,
    pub today: String,
    pub statements: Vec<Statement>,
    #[serde(default)]
    pub questions: Vec<Question>,
}

pub fn load_set(path: &str) -> Result<Vec<Scenario>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    // MSX-140: a dataset governed by a provenance ledger loads only if
    // its sha256 still matches the recorded freeze entry.
    crate::provenance::verify_dataset(path, &bytes)?;
    let raw = String::from_utf8(bytes).map_err(|e| format!("utf8 {path}: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {path}: {e}"))
}

/// Statements in the order the protocol feeds them: one at a time, date order.
/// This ordering is the bleed-free rule made concrete: a system under test
/// only ever sees statement i after statements 0..i, never the whole file.
pub fn ingest_order(sc: &Scenario) -> Vec<&Statement> {
    let mut v: Vec<&Statement> = sc.statements.iter().collect();
    v.sort_by(|a, b| (a.date.as_str(), a.id.as_str()).cmp(&(b.date.as_str(), b.id.as_str())));
    v
}

/// Gold supersession pairs (old_id, successor_id) for a scenario.
pub fn truth_pairs(sc: &Scenario) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for s in &sc.statements {
        for old in &s.replaces {
            out.insert((old.clone(), s.id.clone()));
        }
    }
    out
}

/// Every statement id that gold says was ever replaced in this scenario.
pub fn replaced_ever(sc: &Scenario) -> BTreeSet<String> {
    sc.statements
        .iter()
        .flat_map(|s| s.replaces.iter().cloned())
        .collect()
}
