//! Acceptance: the observer verifies a real spine store end to
//! end, detects planted tampering in a copy, passes its own
//! capability audit, and its source carries no mutation tokens.

use mneme_observer::*;
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, Spine};
use ref_graph_store::Term;
use serde_json::json;
use std::path::{Path, PathBuf};

const KEY: &[u8] = b"observer-acceptance-key";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mneme-observer-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_store(dir: &Path) {
    let mut spine = Spine::open(dir, "observer-test", KEY).unwrap();
    let outcome = spine
        .ingest(
            NewRawRecord {
                source_kind: SourceKind::Chat,
                speaker: "zack".into(),
                session_id: "s1".into(),
                ts_observed_ms: 1_000,
                ts_valid_ms: None,
                text: b"Zack lives in New Westminster".to_vec(),
                provenance_ref: "test:1".into(),
                scope: "zack".into(),
            },
            "2026-11-23T00:00:00Z",
        )
        .unwrap();
    let raw_id = match outcome {
        mneme_spine::IngestOutcome::Stored(r) => r.id,
        mneme_spine::IngestOutcome::Replay(r) => r.id,
    };
    let first = spine
        .file_assertion(
            &AssertionInput {
                subject: "zack".into(),
                predicate: "lives_in".into(),
                object: Term::node("new-westminster"),
                state: ref_graph_store::State::Proven,
                raw_id: raw_id.clone(),
                span: "0..31".into(),
                valid_from_ms: Some(1_000),
            },
            "2026-11-23T00:01:00Z",
        )
        .unwrap();
    spine
        .supersede(
            &first.id,
            &AssertionInput {
                subject: "zack".into(),
                predicate: "lives_in".into(),
                object: Term::node("vancouver"),
                state: ref_graph_store::State::Proven,
                raw_id,
                span: "0..31".into(),
                valid_from_ms: Some(2_000),
            },
            2_000,
            "2026-11-23T00:02:00Z",
        )
        .unwrap();
}

fn copy_store(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst.join("raw")).unwrap();
    for (from, to) in [
        (src.join("receipts.jsonl"), dst.join("receipts.jsonl")),
        (
            src.join("raw").join("records.jsonl"),
            dst.join("raw").join("records.jsonl"),
        ),
        (src.join("graph.sqlite"), dst.join("graph.sqlite")),
    ] {
        std::fs::copy(from, to).unwrap();
    }
}

#[test]
fn verifies_a_real_spine_store_end_to_end() {
    let dir = temp_dir("real");
    build_store(&dir);
    let report = observe_spine_store(&dir, KEY);
    assert!(report.ok, "store report not ok: {report:?}");
    assert_eq!(report.chain.envelopes, 3);
    assert!(report.chain.ok);
    assert_eq!(report.chain.kinds.get("raw_stored"), Some(&1));
    assert_eq!(report.chain.kinds.get("assertion_filed"), Some(&1));
    assert_eq!(report.chain.kinds.get("assertion_superseded"), Some(&1));
    assert_eq!(report.raw.records, 1);
    assert_eq!(report.raw.id_verified, 1);
    // original + closed + successor + supersedes link
    assert_eq!(report.graph.assertions, 4);
    assert_eq!(report.graph.supersedes_links, 1);
    assert!(store_findings(&report).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detects_a_tampered_receipt_chain_copy() {
    let dir = temp_dir("orig");
    build_store(&dir);
    let copy = temp_dir("tampered");
    copy_store(&dir, &copy);
    // Tamper: rewrite one payload value inside the copied chain.
    let chain_path = copy.join("receipts.jsonl");
    let text = std::fs::read_to_string(&chain_path).unwrap();
    let tampered = text.replacen("assertion_filed", "assertion_forged", 1);
    assert_ne!(text, tampered);
    std::fs::write(&chain_path, tampered).unwrap();
    let report = observe_spine_store(&copy, KEY);
    assert!(!report.chain.ok, "tampered chain verified as ok");
    assert!(report.chain.first_error.is_some());
    assert!(!report.ok);
    assert!(!store_findings(&report).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&copy);
}

#[test]
fn detects_a_tampered_raw_record_copy() {
    let dir = temp_dir("raworig");
    build_store(&dir);
    let copy = temp_dir("rawtampered");
    copy_store(&dir, &copy);
    let raw_path = copy.join("raw").join("records.jsonl");
    let text = std::fs::read_to_string(&raw_path).unwrap();
    // Flip the speaker inside the copied record: its content id
    // no longer recomputes.
    let tampered = text.replacen("\"zack\"", "\"mallory\"", 1);
    assert_ne!(text, tampered);
    std::fs::write(&raw_path, tampered).unwrap();
    let audit = audit_raw_records(&raw_path);
    assert!(!audit.ok);
    assert_eq!(audit.id_mismatches.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&copy);
}

#[test]
fn ledger_structure_spot_and_full() {
    let dir = temp_dir("ledger");
    let path = dir.join("ledger.jsonl");
    std::fs::write(
        &path,
        "{\"seq\":1,\"actor\":\"a\"}\n{\"seq\":2,\"actor\":\"b\"}\n{\"seq\":3,\"actor\":\"c\"}\n",
    )
    .unwrap();
    let full = verify_ledger_file(&path, None);
    assert!(full.ok, "{full:?}");
    assert_eq!(full.lines, 3);
    assert_eq!(full.seq_present, 3);
    let spot = verify_ledger_file(&path, Some(2));
    assert_eq!(spot.lines, 2);
    assert!(spot.truncated_view);
    // A sequence that disagrees with its line is reported.
    std::fs::write(&path, "{\"seq\":1}\n{\"seq\":7}\n").unwrap();
    let bad = verify_ledger_file(&path, None);
    assert!(!bad.ok);
    assert_eq!(bad.seq_line_mismatches, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn projection_manifest_audit() {
    let request = json!({
        "reader": "agent-1",
        "task": "recall housing facts",
        "anchors": ["zack"],
        "layers": ["semantic"],
        "depth": 2,
        "as_of_ms": 2000,
        "max_state": "proven"
    });
    let hash = mneme_spine::receipt::hash_record(&request).unwrap();
    let manifest = json!({ "request": request, "request_hash": hash });
    let audit = audit_projection_manifest(&manifest);
    assert!(audit.ok, "{audit:?}");
    assert_eq!(audit.hash_matches_canonical, Some(true));
    let thin = json!({ "request": { "task": "x" } });
    let audit = audit_projection_manifest(&thin);
    assert!(!audit.ok);
    assert!(audit.fields_missing.contains(&"layers".to_string()));
}

#[test]
fn capability_surface_is_read_verify_report_only() {
    let caps = capability_audit();
    assert!(caps.len() >= 9);
    for c in &caps {
        assert!(
            ["read", "verify", "report"].contains(&c.kind),
            "capability {} has hands: {}",
            c.function,
            c.kind
        );
    }
    let names: Vec<&str> = caps.iter().map(|c| c.function).collect();
    for expected in [
        "verify_receipt_chain",
        "audit_raw_records",
        "audit_graph_database",
        "inspect_database",
        "verify_ledger_file",
        "audit_projection_manifest",
        "observe_spine_store",
    ] {
        assert!(names.contains(&expected), "missing {expected}");
    }
}

#[test]
fn role_is_the_canon_auditor() {
    // RFC-003 v2 Security Kernel, section 2.3: the auditor role
    // is frozen in canon — read everything, write anything
    // (never). This crate is that role as a component.
    let role = role_attestation();
    assert_eq!(role.role, "auditor");
    assert_eq!(role.may_do, "read everything");
    assert_eq!(role.may_never_do, "write anything");
    assert!(capability_audit()
        .iter()
        .any(|c| c.function == "role_attestation" && c.kind == "report"));
}

#[test]
fn own_source_has_no_mutation_tokens() {
    // The workspace guard scans every crate; this is the same
    // check scoped to this crate, so the receipt can cite it.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    let bin = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/bin/mneme-observer.rs"
    ))
    .unwrap();
    for (name, text) in [("lib.rs", src), ("mneme-observer.rs", bin)] {
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        for token in [
            "delete from",
            "drop table",
            "drop database",
            "remove_file",
            "remove_dir",
            "truncate(",
            "set_len(0",
            "tombston",
            "fs::write",
            "file::create",
            ".write(true",
            ".append(true",
            ".create(true",
        ] {
            assert!(!code.contains(token), "{name} contains banned token {token:?}");
        }
    }
}
