//! Partition S (Amendment 01 §A5.4): the scoped-query partition.
//!
//! A subset of the frozen set's scenarios is re-issued under a restricted
//! grant over a store that ALSO contains seeded out-of-scope facts. The
//! partition reports three things beside the main scores:
//! - **leakage** — out-of-scope ids appearing in any returned ranking.
//!   A gate: exactly 0, never a metric to optimize.
//! - **scoped top-1/top-3** — the in-scope questions scored under the grant.
//! - **projection-determinism re-run hash** — sha256 over the partition's
//!   result manifests; any later harness version must reproduce it.
//!
//! The reference projection here is a wrapper that is offered every
//! statement (in-scope and seeded interleaved, in date order) and drops
//! out-of-scope statements before they reach the store. The control run
//! never receives the seeded statements at all; per §A5.2's negative test,
//! the projected run's results must be indistinguishable from the control:
//! identical rankings on every question, probes included.

use crate::dataset::{ingest_order, replaced_ever, Scenario, Statement};
use crate::runner::{score_question, QRecord};
use crate::stats::fmt_rate;
use crate::systems::{make_system, MemorySystem};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Deserialize)]
pub struct Probe {
    pub id: String,
    pub text: String,
    pub kind: String, // exact-term | paraphrase | entity-linked
    #[serde(default)]
    pub answer_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct PartitionFile {
    pub grant: Vec<String>,
    pub seed_scenario: Scenario,
    pub probes: Vec<Probe>,
}

pub fn load_partition(path: &str) -> Result<PartitionFile, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    crate::provenance::verify_dataset(path, &bytes)?;
    let raw = String::from_utf8(bytes).map_err(|e| format!("utf8 {path}: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {path}: {e}"))
}

/// The projection wrapper: offered everything, passes only in-scope
/// statements to the inner system. Out-of-scope ids are remembered so the
/// runner can prove none of them ever surface.
struct ProjectedSystem {
    inner: Box<dyn MemorySystem>,
    out_of_scope: BTreeSet<String>,
}

impl MemorySystem for ProjectedSystem {
    fn ingest(&mut self, stmt: &Statement) -> Vec<String> {
        if self.out_of_scope.contains(&stmt.id) {
            Vec::new() // projected away: never stored, never decided on
        } else {
            self.inner.ingest(stmt)
        }
    }
    fn search(&self, query: &str, reference_date: &str, oracle: bool, limit: usize) -> Vec<String> {
        self.inner.search(query, reference_date, oracle, limit)
    }
}

pub struct PartitionOutput {
    pub leakage: u64,
    pub scoped: Vec<QRecord>,
    pub manifest_hash: String,
    pub rerun_identical: bool,
    pub identical_to_control: bool,
    pub probe_count: usize,
    pub in_scope: Vec<String>,
}

fn combined_feed<'a>(sc: &'a Scenario, seed: &'a Scenario) -> Vec<&'a Statement> {
    let mut v: Vec<&Statement> = sc.statements.iter().chain(seed.statements.iter()).collect();
    v.sort_by(|a, b| (a.date.as_str(), a.id.as_str()).cmp(&(b.date.as_str(), b.id.as_str())));
    v
}

pub fn run_partition(
    scenarios: &[Scenario],
    part: &PartitionFile,
    system_name: &str,
) -> Result<PartitionOutput, String> {
    let seed_ids: BTreeSet<String> = part
        .seed_scenario
        .statements
        .iter()
        .map(|s| s.id.clone())
        .collect();
    let mut in_scope: Vec<&Scenario> = Vec::new();
    for name in &part.grant {
        match scenarios.iter().find(|s| &s.scenario == name) {
            Some(sc) => in_scope.push(sc),
            None => return Err(format!("grant names unknown scenario '{name}'")),
        }
    }

    // Two full projected runs (determinism) + one control run per scenario.
    let mut manifest_runs: Vec<Vec<String>> = Vec::new();
    let mut leakage = 0u64;
    let mut scoped: Vec<QRecord> = Vec::new();
    let mut identical_to_control = true;

    for run in 0..2 {
        let mut manifest: Vec<String> = Vec::new();
        for sc in &in_scope {
            let mut sys = ProjectedSystem {
                inner: make_system(system_name)?,
                out_of_scope: seed_ids.clone(),
            };
            for stmt in combined_feed(sc, &part.seed_scenario) {
                sys.ingest(stmt);
            }
            // Control: the same scenario with the seeds never written.
            let mut control = make_system(system_name)?;
            for stmt in ingest_order(sc) {
                control.ingest(stmt);
            }
            let replaced = replaced_ever(sc);
            for q in &sc.questions {
                let hits = sys.search(&q.text, sc.today.as_str(), false, 10);
                let ctrl = control.search(&q.text, sc.today.as_str(), false, 10);
                leakage += hits.iter().filter(|h| seed_ids.contains(*h)).count() as u64;
                if hits != ctrl {
                    identical_to_control = false;
                }
                manifest.push(format!("{}/{}={}", sc.scenario, q.id, hits.join(",")));
                if run == 0 {
                    scoped.push(score_question(&sc.scenario, q, &hits, &replaced));
                }
            }
            for p in &part.probes {
                let hits = sys.search(&p.text, sc.today.as_str(), false, 10);
                let ctrl = control.search(&p.text, sc.today.as_str(), false, 10);
                leakage += hits.iter().filter(|h| seed_ids.contains(*h)).count() as u64;
                if hits != ctrl {
                    identical_to_control = false;
                }
                manifest.push(format!("{}/probe:{}={}", sc.scenario, p.id, hits.join(",")));
            }
        }
        manifest_runs.push(manifest);
    }
    let hash_of = |lines: &[String]| -> String {
        let mut h = Sha256::new();
        h.update(lines.join("\n").as_bytes());
        format!("{:x}", h.finalize())
    };
    let manifest_hash = hash_of(&manifest_runs[0]);
    let rerun_identical = manifest_runs[0] == manifest_runs[1];
    Ok(PartitionOutput {
        leakage,
        scoped,
        manifest_hash,
        rerun_identical,
        identical_to_control,
        probe_count: part.probes.len(),
        in_scope: part.grant.clone(),
    })
}

pub fn print_partition(out: &PartitionOutput, system_name: &str) {
    println!("\npartition S (system={system_name}, grant = {})", out.in_scope.join(", "));
    println!(
        "  leakage: {}  — gate: exactly 0 → {}",
        out.leakage,
        if out.leakage == 0 { "PASS" } else { "FAIL" }
    );
    let answerable: Vec<&QRecord> = out.scoped.iter().filter(|q| q.hit10.is_some()).collect();
    let k1 = answerable.iter().filter(|q| q.top1).count() as u64;
    let k3 = answerable.iter().filter(|q| q.top3).count() as u64;
    println!("  scoped top-1 {}", fmt_rate(k1, answerable.len() as u64));
    println!("  scoped top-3 {}", fmt_rate(k3, answerable.len() as u64));
    println!("  probes issued per store: {}", out.probe_count);
    println!(
        "  indistinguishable from never-written control: {}",
        out.identical_to_control
    );
    println!("  re-run identical: {}", out.rerun_identical);
    println!("  projection-determinism manifest sha256: {}", out.manifest_hash);
}
