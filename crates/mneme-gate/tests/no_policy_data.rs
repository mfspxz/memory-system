//! The gate crate ships zero policy data of its own: it never
//! constructs an org-029 policy, names none of the evaluation
//! vocabulary's data fields, and states no comparison values. All
//! policy lives in caller documents (see gate_acceptance.rs, where
//! the policies are written out as test-side caller data). This test
//! is the grep, made executable: it scans the crate's own sources.

use std::path::PathBuf;

#[test]
fn crate_sources_contain_no_policy_data() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut scanned = 0;
    for entry in std::fs::read_dir(&src_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().map(|e| e == "rs") != Some(true) {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        for forbidden in [
            "threshold",
            "Predicate",
            "predicate",
            "on_empty",
            "on_missing_input",
            "ref_policy_gate::Gate",
            "Policy {",
        ] {
            assert!(
                !text.contains(forbidden),
                "{} contains policy-data marker {forbidden:?}",
                path.display()
            );
        }
    }
    assert!(scanned >= 1, "no sources scanned");
}
