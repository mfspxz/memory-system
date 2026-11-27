//! Acceptance: the real forged corpus on this disk.
//! - resolve "mem0" → the real manual's real section addresses
//! - resolve nonsense → NoManual
//! - catalog hashes match the files on disk
//! - forge: job prepared without mf; forged with mf when present

use mneme_manual::{forge, sha256_hex, Catalog, ForgeOutcome, ResolveOutcome};
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    // crates/mneme-manual -> ~/workspace
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("mneme-manual-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn estate_catalog(store: &PathBuf) -> Catalog {
    let ws = workspace_root();
    Catalog::index(
        store,
        &[ws.join("mem0-manual"), ws.join("manualforge"), ws.join("legallibrary-organelle")],
    )
    .unwrap()
}

#[test]
fn catalog_hashes_match_disk() {
    let store = scratch("hash");
    let catalog = estate_catalog(&store);
    assert!(catalog.manuals.len() >= 2, "expected the real corpus, got {:?}", catalog.manuals);
    for m in &catalog.manuals {
        let bytes = std::fs::read(&m.source_path).unwrap();
        assert_eq!(m.sha256, sha256_hex(&bytes), "hash mismatch for {}", m.id);
        assert!(!m.sections.is_empty());
    }
    // The legallibrary manual carries no Law-of-Root addresses:
    // it must be skipped, never cataloged with invented sections.
    assert!(
        catalog.skipped.iter().any(|s| s.path.ends_with("legallibrary-organelle/MANUAL.md")),
        "legallibrary should be skipped: {:?}",
        catalog.skipped
    );
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn resolve_mem0_returns_real_sections() {
    let store = scratch("resolve");
    let catalog = estate_catalog(&store);
    let mem0 = catalog
        .manuals
        .iter()
        .find(|m| m.id == "mem0-manual")
        .expect("mem0-manual cataloged");
    // Catalog section map spot-verified against the file.
    let head = |addr: &str| {
        mem0.sections
            .iter()
            .find(|s| s.address == addr)
            .map(|s| s.title.as_str())
    };
    assert_eq!(head("1"), Some("Overview"));
    assert_eq!(head("3"), Some("How we use it"));
    assert_eq!(head("1.5.3"), Some("Retrieval: how a memory is read"));

    match catalog.resolve("mem0 add memory search").unwrap() {
        ResolveOutcome::Found(m) => {
            assert_eq!(m.id, "mem0-manual");
            let s1 = m.section("1").expect("section 1 present");
            assert!(s1.body.contains("Mem0 is a memory layer"), "§1 body: {}", s1.body);
            let s153 = m.section("1.5.3").expect("section 1.5.3 present");
            assert_eq!(s153.title, "Retrieval: how a memory is read");
            assert_eq!(s153.parent.as_deref(), Some("1.5"));
        }
        ResolveOutcome::NoManual { job } => panic!("expected Found for mem0, got NoManual({job})"),
    }
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn resolve_nonsense_is_no_manual() {
    let store = scratch("nonsense");
    let catalog = estate_catalog(&store);
    match catalog.resolve("xyzzy quantum banana hammock repair").unwrap() {
        ResolveOutcome::NoManual { .. } => {}
        ResolveOutcome::Found(m) => panic!("nonsense job resolved to {}", m.id),
    }
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn forge_without_mf_prepares_pinned_job() {
    let store = scratch("forge-prep");
    let snapshot = b"<html><body><h1>Widget Docs</h1><p>Widgets frobnicate via the API.</p></body></html>";
    match forge(&store, "widget-docs", "https://example.com/widget", snapshot, None).unwrap() {
        ForgeOutcome::JobPrepared { job } => {
            assert_eq!(job.snapshot_sha256, sha256_hex(snapshot));
            assert_eq!(std::fs::read(&job.snapshot_path).unwrap(), snapshot);
            let text = std::fs::read_to_string(&job.manual_path).unwrap();
            assert!(text.starts_with("# 1 Overview"));
            assert!(text.contains("https://example.com/widget"));
            assert!(text.contains(&job.snapshot_sha256));
            assert!(text.contains("Widgets frobnicate via the API."));
        }
        ForgeOutcome::Forged { .. } => panic!("no mf given, must not report Forged"),
    }
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn forge_with_mf_builds_and_indexes() {
    let mf = workspace_root().join("manualforge/target/release/mf");
    if !mf.is_file() {
        eprintln!("mf binary absent — skipping live forge test");
        return;
    }
    let store = scratch("forge-live");
    let snapshot = b"Widget API reference. Widgets frobnicate. Call POST /frob with a widget id.";
    match forge(&store, "widget-docs", "https://example.com/widget", snapshot, Some(&mf)).unwrap()
    {
        ForgeOutcome::Forged { job, check_line } => {
            assert!(check_line.contains("law holds"), "check: {check_line}");
            assert!(job.manual_dir.join("manual/graph.json").is_file());
        }
        ForgeOutcome::JobPrepared { .. } => panic!("mf present, job must be forged"),
    }
    // The forged manual joins the catalog and resolves.
    let catalog = Catalog::index(&store, &[]).unwrap();
    assert!(catalog.manuals.iter().any(|m| m.id == "widget-docs"));
    match catalog.resolve("widget docs frobnicate").unwrap() {
        ResolveOutcome::Found(m) => assert_eq!(m.id, "widget-docs"),
        ResolveOutcome::NoManual { job } => panic!("forged manual not resolvable: {job}"),
    }
    let _ = std::fs::remove_dir_all(&store);
}
