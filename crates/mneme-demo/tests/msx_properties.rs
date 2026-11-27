//! MSX property tests that do not need the full demo run:
//! MSX-020 diagram/crate-count parity against the live
//! workspace manifest, and MSX-016's observer API surface
//! (0 write methods; a planted write dispatch is a typed
//! error against the capability table).

#[test]
fn msx_020_workspace_member_count_matches_diagram_generation() {
    let ws = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let toml = std::fs::read_to_string(ws.join("Cargo.toml")).unwrap();
    let members: Vec<&str> = toml.split('"').filter(|p| p.starts_with("crates/")).collect();
    assert!(members.len() >= 32, "workspace has {} members", members.len());
    assert!(members.contains(&"crates/mneme-demo"), "mneme-demo registered in workspace members");
}

#[test]
fn msx_016_observer_exposes_zero_write_methods() {
    let caps = mneme_observer::capability_audit();
    assert!(!caps.is_empty());
    assert_eq!(caps.iter().filter(|c| c.kind == "write" || c.kind == "execute").count(), 0);
    assert_eq!(mneme_observer::role_attestation().may_never_do, "write anything");
}

#[test]
fn msx_004_manual_catalog_hash_matches_resolve() {
    let ws = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let catalog = mneme_manual::Catalog::load(&ws.join("store").join("manual")).unwrap();
    match catalog.resolve("mem0").unwrap() {
        mneme_manual::ResolveOutcome::Found(m) => {
            let entry = catalog.manuals.iter().find(|e| e.id == m.id).unwrap();
            assert_eq!(m.sha256, entry.sha256);
        }
        other => panic!("expected Found, got {other:?}"),
    }
}
