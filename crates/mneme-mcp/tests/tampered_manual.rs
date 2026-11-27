//! MSX-106 — tampered-manual refusal through the MCP
//! surface.
//!
//! Acceptance (verbatim): "a stdio session presenting a
//! tampered catalog gets a typed refusal, not partial
//! content."
//!
//! A fixture manual is indexed into a scratch catalog
//! store; the catalog's recorded sha256 for the manual is
//! then rewritten (tampered) on disk, and a real stdio
//! session is started over that store. Its manual_resolve
//! call must come back as an error carrying the typed
//! StaleCatalog refusal — and must not contain a single
//! byte of the manual's section bodies.

mod msx_mcp_harness;
use msx_mcp_harness::*;

use mneme_manual::Catalog;
use serde_json::json;

const SECRET_MARKER: &str = "TAMPERFIXTURE-BODY-MARKER-7f3a";

#[test]
fn tampered_catalog_gets_typed_refusal_not_partial_content() {
    let dir = run_dir("tampered-manual");
    // Fixture manual with a distinctive body marker.
    let root = dir.join("fixture-manual");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("MANUAL.md"),
        format!(
            "# 1 Fixture manual\n{SECRET_MARKER} root body.\n\n# 2 Second section\n{SECRET_MARKER} second body.\n"
        ),
    )
    .unwrap();
    let manual_store = dir.join("manual-store");
    let catalog = Catalog::index(&manual_store, &[root]).unwrap();
    assert_eq!(catalog.manuals.len(), 1);

    // Tamper: rewrite the catalog's recorded hash so it no
    // longer matches the source file.
    let catalog_path = manual_store.join("manual-catalog.json");
    let mut catalog_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&catalog_path).unwrap()).unwrap();
    catalog_json["manuals"][0]["sha256"] = json!("0".repeat(64));
    std::fs::write(
        &catalog_path,
        serde_json::to_string_pretty(&catalog_json).unwrap(),
    )
    .unwrap();

    let cfg = write_config(&dir, &manual_store);
    let mut client = Client::spawn(&cfg);
    let handle = client.handle.clone();
    let (out, is_err, text) = client.call(
        "manual_resolve",
        merge(
            pres(&handle, "msx106-1"),
            json!({"job": "fixture", "scope": "scope-alpha"}),
        ),
    );
    client.shutdown();

    assert!(is_err, "tampered catalog must refuse, got success: {out}");
    // Typed refusal: the error names the stale catalog.
    assert!(
        text.contains("stale catalog"),
        "refusal must name the stale catalog: {text}"
    );
    assert!(
        out["error"].as_str().unwrap_or("").contains("manual resolve"),
        "typed surface error: {out}"
    );
    // Not partial content: no section body leaks.
    assert!(
        !text.contains(SECRET_MARKER),
        "manual body leaked through the refusal: {text}"
    );
    assert!(out.get("manual").is_none(), "no manual payload: {out}");
}
