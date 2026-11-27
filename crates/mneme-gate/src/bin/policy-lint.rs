//! policy-lint (MSX-082): scan every policy fixture shipped in the
//! workspace and flag any policy document that omits the EXPIRY
//! predicate (a gate named `EXPIRY` or any predicate over the
//! `grant_expired` input).
//!
//! Since MSX-081 the gate refuses expired grants intrinsically, so
//! a missing EXPIRY gate is no longer an admission hole — but the
//! lint stays as the audit surface that names every policy still
//! relying on the intrinsic alone, including deliberate test
//! fixtures that omit the gate on purpose.
//!
//! Usage: policy-lint [ROOT]   (default: the memory-system
//! workspace root, derived from this crate's manifest dir).
//! Output: one line per policy document found —
//!   OK      <file>:<line> gates=[...]
//!   FLAGGED <file>:<line> gates=[...]  (no EXPIRY predicate)
//! and a final `FINDINGS <n> flagged of <m> policies` line.
//! Exit code is always 0: this is a report, not a gate.

use std::path::{Path, PathBuf};

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().map(|n| n == "target").unwrap_or(false) {
                continue;
            }
            collect_rs(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// Extract policy documents from one source file: a policy document
/// is the brace-balanced block starting at a `{` on a line that
/// contains `"gates"`. Returns (line_number, gate_names, has_expiry).
fn policies_in(text: &str) -> Vec<(usize, Vec<String>, bool)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if !line.contains("\"gates\"") {
            continue;
        }
        // Skip comment lines (this lint's own doc comments mention
        // `"gates"` in prose and are not policy documents).
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        // Walk back to the opening brace of this json! literal if the
        // `"gates"` key is not on the opening line itself.
        let mut start = i;
        while start > 0 && !lines[start].contains('{') {
            start -= 1;
        }
        // Brace-balance forward from `start` to find the block end.
        let mut depth: i64 = 0;
        let mut begun = false;
        let mut block = String::new();
        for l in &lines[start..] {
            block.push_str(l);
            block.push('\n');
            for c in l.chars() {
                match c {
                    '{' => {
                        depth += 1;
                        begun = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if begun && depth <= 0 {
                break;
            }
        }
        let mut gates = Vec::new();
        let mut rest = block.as_str();
        while let Some(pos) = rest.find("\"name\":") {
            let tail = &rest[pos + 7..];
            let tail = tail.trim_start();
            if let Some(stripped) = tail.strip_prefix('"') {
                if let Some(end) = stripped.find('"') {
                    gates.push(stripped[..end].to_string());
                }
            }
            rest = &rest[pos + 7..];
        }
        let has_expiry = gates.iter().any(|g| g == "EXPIRY")
            || block.contains("\"grant_expired\"");
        out.push((start + 1, gates, has_expiry));
    }
    out
}

fn main() {
    let root = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        // crates/mneme-gate -> workspace root is ../../ from the
        // manifest dir; CARGO_MANIFEST_DIR is set at compile time.
        let m = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        m.join("../..").canonicalize().unwrap_or(m)
    });
    let mut files = Vec::new();
    collect_rs(&root, &mut files);
    files.sort();
    let mut total = 0usize;
    let mut flagged = 0usize;
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.contains("\"gates\"") {
            continue;
        }
        for (line, gates, has_expiry) in policies_in(&text) {
            total += 1;
            let rel = f.strip_prefix(&root).unwrap_or(f);
            if has_expiry {
                println!("OK      {}:{} gates={:?}", rel.display(), line, gates);
            } else {
                flagged += 1;
                println!(
                    "FLAGGED {}:{} gates={:?} (no EXPIRY predicate)",
                    rel.display(),
                    line,
                    gates
                );
            }
        }
    }
    println!("FINDINGS {flagged} flagged of {total} policies");
}
