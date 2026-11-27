//! Workspace guard: the memory system can never mutate a source.
//!
//! Doctrine (Zack, Nov 23): the memory system READS its sources
//! at 100% — evidence, hypertimeline, the ledger, chats,
//! archives, emails, messages, graphs. Full read access is by
//! design and is NEVER flagged here. The line is the boundary:
//! the memory system lives in its own separate store, and no
//! operation inside it may write to, delete from, or otherwise
//! mutate a source. "Deleting a memory" must never be able to
//! turn into wiping the ledger, the hypertimeline, or a source
//! file.
//!
//! This test statically scans the production code of every
//! crate in the workspace (`crates/*/src/**.rs`, with
//! `#[cfg(test)]` modules and full-line comments stripped —
//! test fixtures and prose are not shipped capability) and
//! fails on:
//!
//! (a) any delete/remove/drop/truncate storage-mutation token,
//!     anywhere, at any target — the system is append-only +
//!     supersede-only, so the capability itself is banned;
//! (b) any write capability (writable open / create / write /
//!     DB open) aimed at a source path — a write token within
//!     a few lines of the path literal naming the ledger, the
//!     hypertimeline stores, or the Ouroboros tree;
//! (c) any write capability aimed at a hardcoded absolute
//!     path outside the memory system's own tree — a storage
//!     mutation aimed outside its own store.
//!
//! Reads (File::open, read-only references, source paths named
//! for reading) match none of these rules and pass silently.

use std::path::{Path, PathBuf};

/// Delete-class storage mutation tokens, banned outright.
const MUTATION_TOKENS: &[&str] = &[
    "delete from",
    "drop table",
    "drop database",
    "remove_file",
    "remove_dir",
    "truncate(",
    "set_len(0",
    "tombston",
];

/// Tokens that indicate a writable-storage capability.
const WRITE_TOKENS: &[&str] = &[
    "openoptions",
    "file::create",
    "fs::write",
    ".write(true",
    ".append(true",
    ".create(true",
    "connection::open",
];

/// Concrete source locations the memory system must never
/// mutate: the ledger, the hypertimeline stores, the
/// Ouroboros tree (the evidence DB lives under
/// drive-archive-embed/work).
const SOURCE_LITERALS: &[&str] = &[
    "/ledger",
    "ledger-0001",
    "drive-archive-embed",
    "ouroboros",
    "hypertimeline",
    "state-2026-11-18",
];

/// Absolute-path fragments pointing outside the memory
/// system's own tree (its own tree is exempt by name).
const OUTSIDE_PATH_LITERALS: &[&str] = &["/home/", "$home", "\"~/"];

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// Production code of one file: everything before the first
/// `#[cfg(test)]`, full-line comments dropped, lowercased.
fn production_code(text: &str) -> String {
    let head = match text.find("#[cfg(test)]") {
        Some(i) => &text[..i],
        None => text,
    };
    head.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase()
}

/// Scan every `crates/*/src` tree under `crates_root`.
/// Returns one human-readable violation per hit.
fn scan_crates(crates_root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(crates_root) else {
        return vec![format!("cannot read crates root {}", crates_root.display())];
    };
    for e in entries.flatten() {
        let src = e.path().join("src");
        if src.is_dir() {
            collect_rs(&src, &mut files);
        }
    }
    files.sort();
    let mut violations = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        let code = production_code(&text);
        for tok in MUTATION_TOKENS {
            if code.contains(tok) {
                violations.push(format!(
                    "{}: delete-class mutation token {tok:?} in production code",
                    f.display()
                ));
            }
        }
        // Rules (b)/(c) are aimed, not ambient: a write token
        // must appear within a few lines of the path literal
        // (an open/write aimed at that path). A file that
        // appends to its own store and elsewhere READS a
        // source does not trip them.
        let lines: Vec<&str> = code.lines().collect();
        let aimed = |lit: &str| -> bool {
            lines.iter().enumerate().any(|(i, l)| {
                l.contains(lit)
                    && lines[i.saturating_sub(3)..=(i + 3).min(lines.len() - 1)]
                        .iter()
                        .any(|w| WRITE_TOKENS.iter().any(|t| w.contains(t)))
            })
        };
        for lit in SOURCE_LITERALS {
            if aimed(lit) {
                violations.push(format!(
                    "{}: write capability aimed at source path fragment {lit:?}",
                    f.display()
                ));
            }
        }
        for lit in OUTSIDE_PATH_LITERALS {
            if aimed(lit) && !code.contains("memory-system") {
                violations.push(format!(
                    "{}: write capability aimed at outside path fragment {lit:?}",
                    f.display()
                ));
            }
        }
    }
    violations
}

fn workspace_crates_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("crates")
}

#[test]
fn workspace_has_no_source_mutation_capability() {
    let violations = scan_crates(&workspace_crates_root());
    assert!(
        violations.is_empty(),
        "memory-system source-mutation guard fired:\n{}",
        violations.join("\n")
    );
}

/// The guard must be able to fail — and must not flag reads.
/// Builds a synthetic crates tree: one clean crate (append-only
/// writes inside its own store + a read-only open of a ledger
/// path) and one dirty crate (a delete op + a writable open
/// aimed at the ledger), and checks the verdicts.
#[test]
fn guard_detects_plants_and_ignores_reads() {
    let base = std::env::temp_dir().join(format!(
        "mneme-guard-selftest-{}",
        std::process::id()
    ));
    let clean_src = base.join("clean/src");
    let dirty_src = base.join("dirty/src");
    std::fs::create_dir_all(&clean_src).unwrap();
    std::fs::create_dir_all(&dirty_src).unwrap();
    std::fs::write(
        clean_src.join("lib.rs"),
        r#"
use std::fs::{File, OpenOptions};
use std::io::Write;
pub fn append_own_store(dir: &std::path::Path) {
    let mut f = OpenOptions::new().create(true).append(true)
        .open(dir.join("records.jsonl")).unwrap();
    writeln!(f, "x").unwrap();
}
pub fn read_the_ledger() -> String {
    // Reads are by design and unflagged, at 100%.
    let p = "/home/hatch/ledger/ledger-0001.jsonl";
    std::fs::read_to_string(p).unwrap_or_default()
}
pub fn read_a_source_file() {
    let _f = File::open("/home/hatch/workspace/ouroboros/x.md").unwrap();
}
"#,
    )
    .unwrap();
    std::fs::write(
        dirty_src.join("lib.rs"),
        r#"
pub fn wipe() {
    let _ = std::fs::remove_file("/tmp/whatever");
    let _q = "DELETE FROM assertions";
}
pub fn write_the_ledger() {
    let _f = std::fs::OpenOptions::new().write(true)
        .open("/home/hatch/ledger/ledger-0001.jsonl").unwrap();
}
"#,
    )
    .unwrap();
    let violations = scan_crates(&base);
    let _ = std::fs::remove_dir_all(&base);
    // The dirty crate trips all three rules...
    assert!(
        violations.iter().any(|v| v.contains("remove_file")),
        "guard missed a remove op: {violations:?}"
    );
    assert!(
        violations.iter().any(|v| v.contains("delete from")),
        "guard missed a SQL delete: {violations:?}"
    );
    assert!(
        violations.iter().any(|v| v.contains("/ledger")),
        "guard missed a write aimed at the ledger: {violations:?}"
    );
    // ...and the clean crate (own-store appends + source reads)
    // produces none.
    assert!(
        violations.iter().all(|v| v.contains("dirty")),
        "guard flagged the clean crate (reads must pass): {violations:?}"
    );
}
