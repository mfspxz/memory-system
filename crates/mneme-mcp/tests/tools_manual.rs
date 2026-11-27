//! MSX-105 — manual sections for all six mneme-mcp tools.
//!
//! Acceptance (verbatim): "each tool's section resolvable
//! by name through manual_resolve; count == 6."
//!
//! The manual under test is the real deliverable on disk:
//! `store/manual/forged/mneme-mcp-tools/MANUAL.md`, indexed
//! into a scratch catalog store. A real stdio session
//! against the real mneme-mcp binary resolves, for each of
//! the six tool names, a job naming that tool — and the
//! returned manual must carry a section titled exactly
//! that tool's name. The six tool sections are counted:
//! exactly 6.

mod msx_mcp_harness;
use msx_mcp_harness::*;

use mneme_manual::Catalog;
use serde_json::json;

const TOOLS: [&str; 6] = ["boot", "manual_resolve", "recall", "file_fact", "supersede", "verify"];

#[test]
fn all_six_tool_sections_resolve_by_name_through_manual_resolve() {
    // Index the real tools manual into a scratch store.
    let dir = run_dir("tools-manual");
    let manual_store = dir.join("manual-store");
    let tools_root = ws_root()
        .join("store")
        .join("manual")
        .join("forged")
        .join("mneme-mcp-tools");
    let catalog = Catalog::index(&manual_store, &[tools_root]).unwrap();
    assert_eq!(catalog.manuals.len(), 1);
    assert_eq!(catalog.manuals[0].id, "mneme-mcp-tools");

    let cfg = write_config(&dir, &manual_store);
    let mut client = Client::spawn(&cfg);
    let handle = client.handle.clone();

    let mut resolved_sections: Vec<String> = Vec::new();
    for (i, tool) in TOOLS.iter().enumerate() {
        let (out, is_err, _text) = client.call(
            "manual_resolve",
            merge(
                pres(&handle, &format!("msx105-{i}")),
                json!({"job": format!("mneme-mcp {tool}"), "scope": "scope-alpha"}),
            ),
        );
        assert!(!is_err, "manual_resolve for {tool} errored: {out}");
        assert_eq!(out["outcome"], "found", "job for {tool}: {out}");
        assert_eq!(out["manual"]["id"], "mneme-mcp-tools");
        let sections = out["manual"]["sections"].as_array().unwrap();
        let named = sections
            .iter()
            .find(|s| s["title"] == json!(tool))
            .unwrap_or_else(|| panic!("no section named {tool} in {sections:?}"));
        assert!(!named["body"].as_str().unwrap().is_empty());
        resolved_sections.push(tool.to_string());
    }
    assert_eq!(resolved_sections.len(), 6);
    client.shutdown();
}
