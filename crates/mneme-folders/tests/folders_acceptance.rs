//! WO-M08 acceptance, end to end:
//!
//! 1. Assignment determinism — same corpus + same defs
//!    derive byte-identical membership, across repeated
//!    runs and across a spine restart.
//! 2. Cross-folder isolation — same-slot facts in disjoint
//!    folders coexist (the folder rule alone blocks the
//!    supersession at unit level; layered end-to-end
//!    through the spine); a shared-slot declaration in the
//!    defs releases it back to normal engine behavior; an
//!    in-folder supersession is untouched.
//! 3. Redefinition — changing the defs re-derives
//!    membership with zero writes to the spine: the
//!    receipt chain gains no entries and its head seal is
//!    unchanged.
//! 4. Blind-Estate v1 — the frozen corpus files into
//!    folders under the SPEC config with zero facts lost:
//!    every filter-accepted statement is in at least one
//!    folder, and every filter rejection is named in the
//!    unfiled report.

use mneme_bench::dataset::{ingest_order, load_set};
use mneme_conflict::{ConflictConfig, ConflictEngine, Decision, FactView, DONOR_CONFLICT_FLOOR, DONOR_DUPLICATE_JACCARD};
use mneme_filter::{filter, Cardinality, FilterConfig, Kind};
use mneme_folders::spine::{file_with_folders, head_facts};
use mneme_folders::{
    assign, decide_scoped, derive_membership, folder_cards, days_index, FolderDefSet, FolderFact,
};
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, AssertionState, IngestOutcome, Spine};
use ref_graph_store::Term;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x07; 32];

fn tmpdir(tag: &str) -> PathBuf {
    // Unique per run and left in place (no cleanup calls:
    // the workspace guard bans the delete-class token, and
    // unique dirs can never be mistaken for a prior run's).
    let d = std::env::temp_dir().join(format!(
        "mneme-folders-test-{}-{}-{}",
        std::process::id(),
        tag,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    d
}

fn engine() -> ConflictEngine {
    ConflictEngine::new(ConflictConfig {
        duplicate_jaccard: DONOR_DUPLICATE_JACCARD,
        conflict_floor: DONOR_CONFLICT_FLOOR,
    })
}

fn fcfg() -> FilterConfig {
    FilterConfig { max_chars: 240 }
}

fn spec_defs() -> FolderDefSet {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/folder-defs.spec.json");
    let text = std::fs::read_to_string(path).expect("spec config file present");
    FolderDefSet::from_json(&text).expect("spec config parses and validates")
}

// ── Spine helpers ───────────────────────────────────────────────────────────

fn raw(text: &str, scope: &str, prov: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: SourceKind::Chat,
        speaker: "zack".into(),
        session_id: "s1".into(),
        ts_observed_ms: 1_000,
        ts_valid_ms: None,
        text: text.as_bytes().to_vec(),
        provenance_ref: prov.into(),
        scope: scope.into(),
    }
}

fn ingest(spine: &mut Spine, text: &str, scope: &str, prov: &str, ts: &str) -> String {
    match spine.ingest(raw(text, scope, prov), ts).unwrap() {
        IngestOutcome::Stored(r) => r.id,
        IngestOutcome::Replay(r) => r.id,
    }
}

fn input(subject: &str, predicate: &str, object: &str, raw_id: &str) -> AssertionInput {
    AssertionInput {
        subject: subject.into(),
        predicate: predicate.into(),
        object: Term::literal(serde_json::json!(object)),
        state: AssertionState::Claimed,
        raw_id: raw_id.into(),
        // The fixture records are single sentences; the
        // citation covers the whole record (post-MSX-088 the
        // successor's span must state its object value).
        span: "0..1000".into(),
        valid_from_ms: Some(1_000),
    }
}

// ── Acceptance 2 (unit level): the folder rule alone decides ────────────────

fn phone_view(id: &str, text: &str, topic: &str) -> FactView {
    FactView {
        id: id.into(),
        text: text.into(),
        subject: Some("zack".into()),
        // Scope/actor unknown: the engine's guards fire only
        // when both sides are known, so here the folder rule
        // is the only layer that can stop the retirement.
        scope: None,
        actor: None,
        topic: Some(topic.into()),
        slot: Some("phone".into()),
        kind: Kind::Fact,
        cardinality: Some(Cardinality::Single),
        safety: false,
        state: AssertionState::Claimed,
        valid_from_ms: Some(1_000),
    }
}

fn split_defs(shared: bool) -> FolderDefSet {
    let shared_slots = if shared { r#","shared_slots":["phone"]"# } else { "" };
    FolderDefSet::from_json(&format!(
        r#"{{"folders":[
            {{"name":"personal-devices","match_any":[{{"topic":"devices"}}]{shared_slots}}},
            {{"name":"work-kit","match_any":[{{"topic":"work"}}]{shared_slots}}}
        ]}}"#
    ))
    .unwrap()
}

#[test]
fn cross_folder_isolation_folder_rule_alone() {
    let old = phone_view("old", "My phone is the Pixel 8", "devices");
    let new = phone_view("new", "I switched my phone to the Galaxy S23", "work");

    // The engine alone supersedes: same single-valued slot,
    // transition wording, different value.
    let base = engine().decide(&new, &old);
    assert_eq!(base.decision, Decision::Supersede);
    assert_eq!(base.rule, "slot_transition");

    // Disjoint folders, no sharing declared: blocked.
    let blocked = decide_scoped(&engine(), &split_defs(false), &new, &old);
    assert_eq!(blocked.decision.decision, Decision::Supersede); // engine verdict preserved
    assert_eq!(blocked.effective, Decision::Coexist);
    assert_eq!(blocked.blocked_reason.as_deref(), Some("folder_scope_disjoint"));
    assert_eq!(blocked.new_folders, vec!["work-kit"]);
    assert_eq!(blocked.old_folders, vec!["personal-devices"]);
    let p = blocked.payload();
    assert_eq!(p["kind"], "folder_scoped_decision");
    assert_eq!(p["engine_decision"], "supersede");
    assert_eq!(p["effective_decision"], "coexist");

    // Both defs declare the slot shared: normal engine
    // behavior is restored, and the release names the slot.
    let released = decide_scoped(&engine(), &split_defs(true), &new, &old);
    assert_eq!(released.effective, Decision::Supersede);
    assert_eq!(released.shared_slot.as_deref(), Some("phone"));
    assert!(released.blocked_reason.is_none());

    // One folder claiming both: an ordinary in-folder
    // supersession, untouched by the folder rule.
    let one = FolderDefSet::from_json(
        r#"{"folders":[{"name":"everything","match_any":[{}]}]}"#,
    )
    .unwrap();
    let inside = decide_scoped(&engine(), &one, &new, &old);
    assert_eq!(inside.effective, Decision::Supersede);
    assert!(inside.blocked_reason.is_none());
}

// ── Acceptance 2 (spine level) + in-folder control ──────────────────────────

fn scope_defs() -> FolderDefSet {
    FolderDefSet::from_json(
        r#"{"folders":[
            {"name":"personal","match_any":[{"scope":"personal"}]},
            {"name":"work","match_any":[{"scope":"work"}]}
        ]}"#,
    )
    .unwrap()
}

#[test]
fn cross_folder_isolation_through_the_spine() {
    let dir = tmpdir("isolation");
    let mut spine = Spine::open(&dir, "mneme-folders-test", &KEY).unwrap();
    let defs = scope_defs();

    // A: the personal primary card.
    let ra = ingest(&mut spine, "My visa is my primary card", "personal", "msg:a", "t1");
    let a = spine
        .file_assertion(&input("zack", "primary_card", "visa", &ra), "t2")
        .unwrap();

    // B: the work-scope switch statement, same slot. It must
    // not retire A: the two live in disjoint folders (and,
    // independently, the engine's own scope guard coexists
    // them — the layers agree; the unit test above is where
    // the folder rule alone carries the decision).
    let rb = ingest(
        &mut spine,
        "I switched to mastercard as my primary card",
        "work",
        "msg:b",
        "t3",
    );
    let out_b = file_with_folders(
        &mut spine,
        &engine(),
        &defs,
        &input("zack", "primary_card", "mastercard", &rb),
        1_500,
        2_000,
        "t4",
        &fcfg(),
    )
    .unwrap();
    assert!(out_b.superseded.is_empty());
    assert!(out_b.filed.is_some());
    let b = out_b.filed.clone().unwrap();
    let heads = spine.lookup_current(2_500).unwrap();
    assert!(heads.iter().any(|h| h.id == a.id), "personal fact retired across folders");
    assert!(heads.iter().any(|h| h.id == b.id));
    assert!(spine
        .receipts()
        .iter()
        .all(|e| e["payload"]["kind"] != "assertion_superseded"));

    // C: the personal-scope switch. In-folder supersession
    // of A proceeds normally; B (work folder) is untouched.
    let rc = ingest(
        &mut spine,
        "I switched to mastercard as my primary card",
        "personal",
        "msg:c",
        "t5",
    );
    let out_c = file_with_folders(
        &mut spine,
        &engine(),
        &defs,
        &input("zack", "primary_card", "mastercard", &rc),
        2_600,
        3_000,
        "t6",
        &fcfg(),
    )
    .unwrap();
    assert_eq!(out_c.superseded, vec![a.id.clone()]);
    let c = out_c.filed.clone().unwrap();
    let heads = spine.lookup_current(3_500).unwrap();
    assert!(!heads.iter().any(|h| h.id == a.id), "in-folder supersession did not retire");
    assert!(heads.iter().any(|h| h.id == c.id));
    assert!(heads.iter().any(|h| h.id == b.id), "work fact disturbed by personal filing");
    // A's history is intact: original + closed + successor.
    assert_eq!(spine.lineage(&a.id).unwrap().len(), 3);
    spine.verify_receipts().unwrap();
}

// ── Acceptance 1 + 3: determinism and redefinition ──────────────────────────

#[test]
fn determinism_across_restarts_and_redefinition_writes_nothing() {
    let dir = tmpdir("redefine");
    let defs_v1 = spec_defs();
    let facts;
    let receipts_len;
    let head_seal;
    {
        let mut spine = Spine::open(&dir, "mneme-folders-test", &KEY).unwrap();
        let r1 = ingest(&mut spine, "My visa is my primary card", "user", "msg:1", "t1");
        spine
            .file_assertion(&input("zack", "primary_card", "visa", &r1), "t2")
            .unwrap();
        let r2 = ingest(&mut spine, "My doctor is Dr Chen at the clinic", "user", "msg:2", "t3");
        spine
            .file_assertion(&input("zack", "doctor", "chen", &r2), "t4")
            .unwrap();
        facts = head_facts(&mut spine, 2_500, &fcfg()).unwrap();
        receipts_len = spine.receipts().len();
        head_seal = spine.receipts().last().unwrap()["seal"]
            .as_str()
            .unwrap()
            .to_string();
        spine.verify_receipts().unwrap();
    }
    assert_eq!(facts.len(), 2);

    // Determinism in-process: derive twice, byte-identical.
    let m1 = derive_membership(&defs_v1, &facts);
    let m1_again = derive_membership(&defs_v1, &facts);
    assert_eq!(m1.canonical_json(), m1_again.canonical_json());
    assert_eq!(m1.sha256(), m1_again.sha256());

    // Redefinition: rename the money folder and narrow the
    // health folder to the doctor slot. Membership must
    // re-derive differently — with zero spine writes.
    let defs_v2 = FolderDefSet::from_json(
        r#"{"folders":[
            {"name":"finance","match_any":[{"topic":"money"}]},
            {"name":"care-team","match_any":[{"topic":"health","slot":"doctor"}]},
            {"name":"unfiled","catch_all":true}
        ]}"#,
    )
    .unwrap();
    let m2 = derive_membership(&defs_v2, &facts);
    assert_ne!(m1.sha256(), m2.sha256());
    assert!(m2.by_folder.contains_key("finance"));
    assert!(!m2.by_folder.contains_key("money"));
    assert!(m1.by_folder["money"].len() == 1 && m2.by_folder["finance"].len() == 1);

    // Restart: facts re-derived from the reopened spine are
    // the same facts, membership under the original defs is
    // byte-identical to the pre-restart derivation, and the
    // receipt chain is exactly where the filings left it —
    // derivation and redefinition appended nothing.
    let mut spine = Spine::open(&dir, "mneme-folders-test", &KEY).unwrap();
    let facts_after = head_facts(&mut spine, 2_500, &fcfg()).unwrap();
    assert_eq!(facts, facts_after);
    let m1_after = derive_membership(&defs_v1, &facts_after);
    assert_eq!(m1.canonical_json(), m1_after.canonical_json());
    assert_eq!(spine.receipts().len(), receipts_len);
    assert_eq!(
        spine.receipts().last().unwrap()["seal"].as_str().unwrap(),
        head_seal
    );
    spine.verify_receipts().unwrap();
}

// ── Acceptance 4: Blind-Estate v1 files with zero facts lost ────────────────

fn date_ms(s: &str) -> i64 {
    let y: i64 = s[0..4].parse().unwrap();
    let m: i64 = s[5..7].parse().unwrap();
    let d: i64 = s[8..10].parse().unwrap();
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400_000
}

#[test]
fn blind_estate_corpus_files_with_zero_facts_lost() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../blind-estate/v1/test.json"
    );
    let scenarios = load_set(path).expect("load Blind-Estate v1");
    let defs = spec_defs();
    let cap = FilterConfig { max_chars: 4096 };

    let mut facts: Vec<FolderFact> = Vec::new();
    let mut rejected: Vec<(String, String)> = Vec::new();
    let mut total = 0usize;
    for sc in &scenarios {
        for stmt in ingest_order(sc) {
            total += 1;
            let id = format!("{}#{}", sc.scenario, stmt.id);
            match filter(&stmt.text, &cap) {
                mneme_filter::Verdict::Accepted(a) => facts.push(FolderFact::from_labels(
                    &id,
                    &a.labels,
                    Some(sc.scenario.clone()),
                    Some("user".into()),
                    Some(date_ms(&stmt.date)),
                )),
                mneme_filter::Verdict::Rejected(r) => {
                    rejected.push((id, r.reason.code().to_string()))
                }
            }
        }
    }
    assert_eq!(total, 343, "frozen corpus size");

    let membership = derive_membership(&defs, &facts);
    // Determinism on the real corpus.
    let again = derive_membership(&defs, &facts);
    assert_eq!(membership.sha256(), again.sha256());

    // Zero facts lost: every accepted statement is filed in
    // at least one folder; the only statements not filed
    // are the filter's rejections, each named here.
    assert!(
        membership.unfiled().is_empty(),
        "accepted statements filed nowhere: {:?}",
        membership.unfiled()
    );
    assert_eq!(facts.len() + rejected.len(), total);
    for (id, _) in &rejected {
        assert!(!membership.by_fact.contains_key(id));
    }

    // Cards + days index cover the whole filed corpus.
    let cards = folder_cards(&defs, &facts, &membership);
    assert_eq!(cards.len(), defs.folders.len());
    let days = days_index(&facts);
    let dated: usize = days.days.values().map(|v| v.len()).sum();
    assert_eq!(dated, facts.len());
    assert!(days.undated.is_empty());

    // The filing report (quoted in the receipt).
    eprintln!("BLIND-ESTATE FILING REPORT");
    eprintln!("statements={total} accepted={} rejected={}", facts.len(), rejected.len());
    for (id, code) in &rejected {
        eprintln!("  rejected {id} reason={code}");
    }
    for (folder, ids) in &membership.by_folder {
        eprintln!("  folder {folder}: {}", ids.len());
    }
    let cao = membership.catch_all_only(&defs);
    eprintln!("  catch-all-only (unfiled folder): {}", cao.len());
    for id in &cao {
        eprintln!("    catch-all-only {id}");
    }
    eprintln!("  membership_sha256={}", membership.sha256());
    // Sanity on the report itself: folder counts overlap by
    // design (a fact sits in every folder it touches), but
    // every fact is counted at least once.
    let _ = assign(&defs, &facts[0]);
}
