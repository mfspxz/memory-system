//! MSX-133 — benchmark leakage auditor.
//!
//! Scans every file under a spine-store directory for the
//! verbatim text of any frozen benchmark question (v1 and
//! v2). A benchmark question found verbatim in the store
//! means the store was contaminated with the test split.
//! Emits, per set: question count, verbatim hits, and the
//! sha256 of the question corpus (the exact byte stream
//! that was searched for), so the audit is reproducible.
//!
//! Usage: leakage_audit --store-dir D --set F [--set F ...] [--out report.json]

use mneme_bench::dataset::load_set;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_files(&p, out);
            } else if p.is_file() {
                out.push(p);
            }
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|w| w == needle)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let store_dir = args
        .windows(2)
        .find(|w| w[0] == "--store-dir")
        .map(|w| w[1].clone())
        .ok_or("leakage_audit needs --store-dir")?;
    let set_paths: Vec<String> = args
        .windows(2)
        .filter(|w| w[0] == "--set")
        .map(|w| w[1].clone())
        .collect();
    if set_paths.is_empty() {
        return Err("leakage_audit needs at least one --set".into());
    }
    let mut files = Vec::new();
    collect_files(Path::new(&store_dir), &mut files);
    files.sort();
    let mut blobs: Vec<(String, Vec<u8>)> = Vec::new();
    for f in &files {
        let bytes = std::fs::read(f).map_err(|e| format!("read {}: {e}", f.display()))?;
        blobs.push((f.display().to_string(), bytes));
    }
    let total_bytes: usize = blobs.iter().map(|(_, b)| b.len()).sum();
    println!(
        "store_dir={store_dir} files={} bytes={total_bytes}",
        blobs.len()
    );
    let mut report_sets = Vec::new();
    for set_path in &set_paths {
        let scenarios = load_set(set_path)?;
        let mut questions: Vec<String> = Vec::new();
        for sc in &scenarios {
            for q in &sc.questions {
                questions.push(q.text.clone());
            }
        }
        // The query corpus: every question text, one per
        // line, in set order. Its sha256 is the audit's
        // fingerprint of exactly what was searched for.
        let corpus = questions
            .iter()
            .map(|q| format!("{q}\n"))
            .collect::<Vec<_>>()
            .join("");
        let mut h = Sha256::new();
        h.update(corpus.as_bytes());
        let corpus_sha = format!("{:x}", h.finalize());
        let mut found: Vec<String> = Vec::new();
        for q in &questions {
            if blobs.iter().any(|(_, b)| contains(b, q.as_bytes())) {
                found.push(q.clone());
            }
        }
        println!(
            "set={set_path} questions={} verbatim_found={} query_corpus_sha256={corpus_sha}",
            questions.len(),
            found.len()
        );
        for q in &found {
            println!("  FOUND VERBATIM: {q}");
        }
        report_sets.push(serde_json::json!({
            "set": set_path,
            "questions": questions.len(),
            "verbatim_found": found.len(),
            "found_texts": found,
            "query_corpus_sha256": corpus_sha,
        }));
    }
    if let Some(out) = args.windows(2).find(|w| w[0] == "--out").map(|w| w[1].clone()) {
        let v = serde_json::json!({
            "store_dir": store_dir,
            "files_scanned": blobs.len(),
            "bytes_scanned": total_bytes,
            "sets": report_sets,
        });
        std::fs::write(&out, serde_json::to_string_pretty(&v).unwrap())
            .map_err(|e| format!("write {out}: {e}"))?;
        println!("wrote {out}");
    }
    let any_found = report_sets
        .iter()
        .any(|s| s["verbatim_found"].as_u64().unwrap_or(0) > 0);
    if any_found {
        return Err("LEAKAGE: frozen benchmark questions found verbatim in the store".into());
    }
    Ok(())
}
