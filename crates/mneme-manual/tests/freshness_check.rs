//! MSX-102 — manual freshness check.
//!
//! Acceptance (verbatim from QUEUE-NEXT-1000): "a deliberately
//! edited source file trips the check and names the stale
//! section (M17 #10 stays HELD under edits)."
//!
//! The check compares the catalog's recorded hashes (whole
//! file + per-section) against the source file on disk. An
//! edit to one section's body trips the check and names
//! exactly that section; the same edit keeps `resolve`
//! refusing with `StaleCatalog` — the M17 #10 behaviour —
//! so no stale content is ever served.

use mneme_manual::{Catalog, FreshnessVerdict, ManualError};
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("mneme-manual-fresh-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const MANUAL: &str = "\
# 1 Fixture manual
Root body.

## 1.1 Child section
Child body.

# 2 Second root
Second body, the one the test edits.

# 3 Third root
Third body.
";

fn fixture(tag: &str) -> (PathBuf, PathBuf, Catalog) {
    let base = scratch(tag);
    let root = base.join("fixture-manual");
    std::fs::create_dir_all(&root).unwrap();
    let manual_path = root.join("MANUAL.md");
    std::fs::write(&manual_path, MANUAL).unwrap();
    let store = base.join("store");
    let catalog = Catalog::index(&store, &[root]).unwrap();
    assert_eq!(catalog.manuals.len(), 1);
    assert_eq!(catalog.manuals[0].id, "fixture-manual");
    // The catalog carries one hash per section.
    assert_eq!(
        catalog.manuals[0].section_hashes.len(),
        catalog.manuals[0].sections.len()
    );
    (base, manual_path, catalog)
}

fn stale_sections(catalog: &Catalog) -> Vec<String> {
    match &catalog.freshness_check()[..] {
        [FreshnessVerdict::Stale { stale_sections, .. }] => stale_sections.clone(),
        other => panic!("expected one Stale verdict, got {other:?}"),
    }
}

#[test]
fn unedited_manual_is_fresh() {
    let (_base, _path, catalog) = fixture("fresh");
    let verdicts = catalog.freshness_check();
    assert_eq!(
        verdicts,
        vec![FreshnessVerdict::Fresh { id: "fixture-manual".to_string() }]
    );
}

#[test]
fn edited_section_is_named_and_resolve_still_refuses() {
    let (_base, path, catalog) = fixture("edit");
    // Deliberate edit: one line appended inside section 2 only.
    let mut text = std::fs::read_to_string(&path).unwrap();
    text = text.replace(
        "Second body, the one the test edits.",
        "Second body, the one the test edits.\nTAMPERED LINE.",
    );
    std::fs::write(&path, &text).unwrap();

    // The check trips and names section 2 — not 1, not 1.1, not 3.
    assert_eq!(stale_sections(&catalog), vec!["2 (edited)".to_string()]);

    // M17 #10 stays HELD under the same edit: resolve refuses
    // the whole manual as StaleCatalog, serving nothing.
    match catalog.resolve("fixture") {
        Err(ManualError::StaleCatalog { id, .. }) => assert_eq!(id, "fixture-manual"),
        other => panic!("expected StaleCatalog refusal, got {other:?}"),
    }
}

#[test]
fn removed_and_added_sections_are_named() {
    let (_base, path, catalog) = fixture("shape");
    let text = std::fs::read_to_string(&path).unwrap();
    // Remove section 3 entirely, add a new section 4.
    let text = text.replace("# 3 Third root\nThird body.\n", "");
    let text = format!("{text}\n# 4 Fourth root\nNew body.\n");
    std::fs::write(&path, text).unwrap();
    let named = stale_sections(&catalog);
    assert!(named.contains(&"3 (removed)".to_string()), "{named:?}");
    assert!(named.contains(&"4 (added)".to_string()), "{named:?}");
    assert_eq!(named.len(), 2, "{named:?}");
}
