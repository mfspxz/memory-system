//! MSX-096: workspace guard for the float-seal bug class
//! (MSX-092/093/095 audits).
//!
//! The estate's seal invariant, as audited: seals are computed
//! ONLY over (a) canonical JSON produced by a canonicalizer that
//! REJECTS floats, (b) caller-supplied byte strings, or (c)
//! integer-only token structs. A seal over re-serialized float
//! text is the defect (17-digit floats do not round-trip; the
//! sealed text can differ from the verified text).
//!
//! This guard enforces the load-bearing halves of that invariant
//! statically, in the workspace_guard.rs style (production
//! sources, `#[cfg(test)]` modules and full-line comments
//! stripped):
//!
//! 1. Both canonicalizers still carry the float rejection
//!    (`floats are not permitted in PL records`): mneme-spine's
//!    receipt.rs and proof-ledger's canon.rs.
//! 2. The byte/int seal crates carry no float types at all:
//!    mneme-rail's lib (token serialization, MSX-095) and
//!    org-034 ref-replay-registry (presentation seal, MSX-093).
//!
//! Plant-proven: adding an `f64` field to mneme-rail's lib or
//! deleting the rejection line from either canonicalizer fails
//! this test. Known limit, recorded in the MSX-096 outcome: a
//! FUTURE seal site in a new crate is not covered — the audit
//! (MSX-092) remains the enumeration of record, and new seal
//! crates must be added to FLOAT_FREE_CRATES when they appear.

use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    // crates/mneme-spine -> memory-system root
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn production_sources(path: &PathBuf) -> String {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let body = raw.split("#[cfg(test)]").next().unwrap_or("").to_string();
    body.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn has_float_type(src: &str) -> bool {
    src.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|tok| tok == "f64" || tok == "f32")
}

#[test]
fn canonicalizers_still_reject_floats() {
    let root = workspace_root();
    let spine_receipt = production_sources(&root.join("crates/mneme-spine/src/receipt.rs"));
    assert!(
        spine_receipt.contains("floats are not permitted in PL records"),
        "mneme-spine receipt canonicalizer lost its float rejection"
    );
    let pl_canon_path = root.join("../proof-ledger/rs/src/canon.rs");
    let pl_canon = production_sources(&pl_canon_path);
    assert!(
        pl_canon.contains("floats are not permitted in PL records"),
        "proof-ledger canonicalizer lost its float rejection"
    );
}

#[test]
fn byte_and_int_seal_crates_have_no_float_types() {
    let root = workspace_root();
    let rail = production_sources(&root.join("crates/mneme-rail/src/lib.rs"));
    assert!(!has_float_type(&rail), "mneme-rail lib gained a float type (MSX-095 invariant)");
    let org034_dir = root.join("../organelles/crates/ref-replay-registry/src");
    let mut checked = 0;
    for entry in std::fs::read_dir(&org034_dir).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().map(|e| e == "rs").unwrap_or(false) {
            let src = production_sources(&p);
            assert!(
                !has_float_type(&src),
                "org-034 ref-replay-registry {} gained a float type (MSX-093 invariant)",
                p.display()
            );
            checked += 1;
        }
    }
    assert!(checked >= 2, "org-034 sources not found at {}", org034_dir.display());
}
