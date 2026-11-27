//! WO-M12 acceptance tests:
//! (a) a lesson with a fabricated citation is refused, zero stored;
//! (b) a lesson distilled from a real record files and recalls
//!     through mneme-index;
//! (c) a skill without a run receipt is refused; a skill with a
//!     recorded run files, and its run receipt verifies;
//! (d) a contradicting outcome is recorded without promotion,
//!     the lesson is superseded through mneme-conflict, lineage
//!     resolves, the original is intact — and a followed+worked
//!     outcome promotes to proven/verified the same way;
//! (e) cross-scope: a lesson filed in scope A is invisible to
//!     scope B's projection (A02 machinery, leakage 0).
//!
//! Test stores live in unique directories under the memory
//! system's own .tmp area and are left in place (the A02
//! pattern): this workspace's production code carries no
//! delete capability, and the tests do not reach for one.

use mneme_conflict::{ConflictConfig, Decision};
use mneme_filter::FilterConfig;
use mneme_index::date::Date;
use mneme_index::{DeciderConfig, Fusion, Pick, RetrievalConfig};
use mneme_lessons::{
    EvidenceCite, LessonDraft, LessonError, Lessons, LessonsConfig, OutcomeResult,
    OutcomeSubmission, RunSubmission, SkillDraft,
};
use mneme_perspective::{
    build_projection, search_projected, seed_layers, ProjectionRequest, StateCeiling,
    ViewCoordinate,
};
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::AssertionState;
use std::collections::BTreeSet;
use std::path::PathBuf;

const KEY: [u8; 32] = [0x71; 32];

fn dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".tmp")
        .join("m12-tests")
        .join(format!("{tag}-{}-{stamp}", std::process::id()))
}

/// Caller policy for the tests: the index's change decider
/// is disabled (retirements are the spine's/conflict
/// engine's job, as in the A02 acceptance config).
fn config() -> LessonsConfig {
    LessonsConfig {
        retrieval: RetrievalConfig {
            fusion: Fusion::TrustedLexical,
            rrf_k: 60.0,
            dense_enabled: true,
            lexical_enabled: true,
            pick: Pick::Mid,
            recency_weight: 0.15,
            state_proven: 1.0,
            state_claimed: 1.0,
            state_unknown: 1.0,
            trusted_max_df_frac: 0.34,
            decider: DeciderConfig {
                min_cosine: 2.0,
                min_bm25_ratio: 0.15,
                require_trusted: true,
            },
        },
        conflict: ConflictConfig {
            duplicate_jaccard: 0.85,
            conflict_floor: 0.5,
        },
        filter: FilterConfig { max_chars: 1000 },
    }
}

fn ms(date: &str) -> i64 {
    Date::parse(date).unwrap().to_ms()
}

fn open(tag: &str) -> Lessons {
    Lessons::open(&dir(tag), "m12-test", &KEY, config()).unwrap()
}

fn ingest(lessons: &mut Lessons, text: &str, scope: &str, date: &str) -> mneme_raw::RawRecord {
    lessons
        .ingest_record(
            NewRawRecord {
                source_kind: SourceKind::Chat,
                speaker: "zack".into(),
                session_id: "m12".into(),
                ts_observed_ms: ms(date),
                ts_valid_ms: None,
                text: text.as_bytes().to_vec(),
                provenance_ref: format!("m12:{date}"),
                scope: scope.into(),
            },
            date,
        )
        .unwrap()
}

/// A citation of `quote` inside `rec`'s record, located by
/// the test the way a distiller would locate it.
fn cite(rec: &mneme_raw::RawRecord, quote: &str) -> EvidenceCite {
    let text = String::from_utf8(rec.text.clone()).unwrap();
    let start = text.find(quote).expect("quote must be in the record");
    EvidenceCite {
        raw_id: rec.id.clone(),
        span_start: start,
        span_end: start + quote.len(),
        quote: quote.to_string(),
    }
}

fn lesson_count(lessons: &mut Lessons, at_ms: i64) -> usize {
    lessons
        .spine_mut()
        .lookup_current(at_ms)
        .unwrap()
        .iter()
        .filter(|a| a.predicate == "lesson" || a.predicate == "skill")
        .count()
}

// ── (a) fabricated citation refused, zero stored ────────────

#[test]
fn fabricated_citation_refused_zero_stored() {
    let mut lessons = open("fabricated");
    let rec = ingest(
        &mut lessons,
        "The ferry dispatcher keeps the spare key behind the schedule board",
        "harbor",
        "2026-01-05",
    );
    let receipts_before = lessons.spine_mut().receipts().len();

    // The quote does not exist in the record.
    let draft = LessonDraft {
        name: "vault-combination".into(),
        when: "opening the vault".into(),
        do_act: "use the combination from memory".into(),
        because: "the combination is written in the log".into(),
        evidence: vec![EvidenceCite {
            raw_id: rec.id.clone(),
            span_start: 0,
            span_end: 29,
            quote: "the vault combination is 49302".into(),
        }],
        scope: "harbor".into(),
        valid_from_ms: Some(ms("2026-01-06")),
    };
    let err = lessons.file_lesson(&draft, "t1").unwrap_err();
    assert!(
        matches!(err, LessonError::CitationInvalid { .. }),
        "expected CitationInvalid, got {err}"
    );
    println!("(a) fabricated quote refused: {err}");

    // A real span with a mismatched quote is equally refused.
    let draft2 = LessonDraft {
        evidence: vec![EvidenceCite {
            raw_id: rec.id.clone(),
            span_start: 0,
            span_end: 9,
            quote: "The ferry".into(), // actual bytes: "The ferry" is 9 — use a wrong one below
        }],
        ..draft.clone()
    };
    // span 0..9 IS "The ferry" — shift it so the bytes differ.
    let mut bad = draft2;
    bad.evidence[0].span_start = 1;
    bad.evidence[0].span_end = 10;
    let err = lessons.file_lesson(&bad, "t2").unwrap_err();
    assert!(matches!(err, LessonError::CitationInvalid { .. }));

    // An out-of-bounds span is refused, and a lesson with no
    // evidence at all is refused by its own typed error.
    let mut oob = draft.clone();
    oob.evidence[0].span_end = 10_000;
    assert!(matches!(
        lessons.file_lesson(&oob, "t3").unwrap_err(),
        LessonError::CitationInvalid { .. }
    ));
    let mut no_evidence = draft.clone();
    no_evidence.evidence = Vec::new();
    assert!(matches!(
        lessons.file_lesson(&no_evidence, "t4").unwrap_err(),
        LessonError::NoEvidence { .. }
    ));

    // Zero stored: no lesson/skill assertions anywhere, and
    // the spine's receipt chain did not grow.
    assert_eq!(lesson_count(&mut lessons, ms("2026-12-31")), 0);
    assert_eq!(lessons.spine_mut().receipts().len(), receipts_before);
    println!("(a) zero stored after all refusals; receipts unchanged at {receipts_before}");
}

// ── (b) real lesson files and recalls through mneme-index ───

#[test]
fn lesson_files_and_recalls_through_index() {
    let mut lessons = open("recall");
    let rec = ingest(
        &mut lessons,
        "The ferry ran forty minutes late on Monday; the dispatcher radioed the new schedule to the fleet before posting it",
        "harbor",
        "2026-01-05",
    );
    let draft = LessonDraft {
        name: "ferry-late".into(),
        when: "the ferry is late".into(),
        do_act: "check the radio channel for the schedule".into(),
        because: "the dispatcher radios schedule changes first".into(),
        evidence: vec![cite(&rec, "the dispatcher radioed the new schedule")],
        scope: "harbor".into(),
        valid_from_ms: Some(ms("2026-01-06")),
    };
    let head = lessons.file_lesson(&draft, "t1").unwrap();
    println!("(b) lesson filed: {} provenance {}", head.id, head.provenance);
    assert_eq!(head.state, AssertionState::Claimed);
    assert_eq!(
        head.provenance,
        format!(
            "raw:{}#{}..{}",
            rec.id, draft.evidence[0].span_start, draft.evidence[0].span_end
        )
    );

    // The typed read: standing head, claimed + unverified.
    let view = lessons
        .get_procedural("lesson", "ferry-late", ms("2026-06-01"))
        .unwrap()
        .expect("lesson head");
    assert_eq!(view.verification, "unverified");
    assert_eq!(view.state, AssertionState::Claimed);
    assert_eq!(view.body["evidence"][0]["raw_id"], rec.id.as_str());

    // Recall through mneme-index: the lesson's statement is
    // the top hit for its own subject matter.
    let hits = lessons.recall(
        "ferry late dispatcher radio schedule",
        Date::parse("2026-11-01").unwrap(),
        10,
    );
    assert_eq!(
        hits.first().map(|h| h.key.as_str()),
        Some(head.id.as_str()),
        "lesson must recall through the index: {hits:?}"
    );
    println!("(b) index recall top hit is the lesson, score {:.4}", hits[0].score);
}

// ── (c) skills: no paper skills, run receipt verifies ───────

fn sha(tag: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(tag.as_bytes()))
}

#[test]
fn skill_requires_recorded_successful_run() {
    let mut lessons = open("skills");
    let draft = SkillDraft {
        name: "ferry-precheck".into(),
        steps: vec![
            "read the schedule board".into(),
            "radio the dispatcher".into(),
            "log the departure".into(),
        ],
        scope: "harbor".into(),
        run_id: "0".repeat(64),
        valid_from_ms: Some(ms("2026-02-01")),
    };
    // No run recorded at all: refused, nothing stored.
    let err = lessons.file_skill(&draft, "t1").unwrap_err();
    assert!(
        matches!(err, LessonError::RunReceiptMissing { .. }),
        "expected RunReceiptMissing, got {err}"
    );
    println!("(c) skill without run refused: {err}");
    assert_eq!(lesson_count(&mut lessons, ms("2026-12-31")), 0);

    // A failed run proves an attempt, not a verification.
    let failed = lessons
        .record_run(
            &RunSubmission {
                skill_name: "ferry-precheck".into(),
                scope: "harbor".into(),
                inputs_hash: sha("inputs-failed"),
                outputs_hash: sha("outputs-failed"),
                exit_status: 1,
                ts_observed_ms: ms("2026-01-20"),
            },
            "t2",
        )
        .unwrap();
    let mut d = draft.clone();
    d.run_id = failed.run_id.clone();
    assert!(matches!(
        lessons.file_skill(&d, "t3").unwrap_err(),
        LessonError::RunNotSuccessful { exit_status: 1, .. }
    ));

    // A successful run under a different name does not
    // verify this skill.
    let other = lessons
        .record_run(
            &RunSubmission {
                skill_name: "dock-precheck".into(),
                scope: "harbor".into(),
                inputs_hash: sha("inputs-other"),
                outputs_hash: sha("outputs-other"),
                exit_status: 0,
                ts_observed_ms: ms("2026-01-21"),
            },
            "t4",
        )
        .unwrap();
    let mut d = draft.clone();
    d.run_id = other.run_id.clone();
    assert!(matches!(
        lessons.file_skill(&d, "t5").unwrap_err(),
        LessonError::RunMismatch { .. }
    ));

    // The real run: recorded, verified, and the skill files
    // citing the run's raw record in full.
    let run = lessons
        .record_run(
            &RunSubmission {
                skill_name: "ferry-precheck".into(),
                scope: "harbor".into(),
                inputs_hash: sha("inputs-real"),
                outputs_hash: sha("outputs-real"),
                exit_status: 0,
                ts_observed_ms: ms("2026-01-22"),
            },
            "t6",
        )
        .unwrap();
    assert!(lessons.verify_run(&run.run_id).unwrap());
    assert!(!lessons.verify_run(&"f".repeat(64)).unwrap());
    println!("(c) run {} verifies against registry + spine", run.run_id);

    let mut d = draft.clone();
    d.run_id = run.run_id.clone();
    let skill = lessons.file_skill(&d, "t7").unwrap();
    let summary = format!(
        "skill-run skill=ferry-precheck inputs={} outputs={} exit=0",
        sha("inputs-real"),
        sha("outputs-real")
    );
    assert_eq!(
        skill.provenance,
        format!("raw:{}#0..{}", run.raw_id, summary.len())
    );
    let view = lessons
        .get_procedural("skill", "ferry-precheck", ms("2026-06-01"))
        .unwrap()
        .expect("skill head");
    assert_eq!(view.verification, "verified");
    assert_eq!(view.body["run_ref"], run.run_id.as_str());
    assert_eq!(view.body["steps"].as_array().unwrap().len(), 3);
    println!("(c) skill filed citing run record {}", run.raw_id);
}

// ── (d) outcomes: record, contradict, supersede, promote ────

#[test]
fn outcome_contradiction_supersede_and_promotion() {
    let mut lessons = open("outcomes");

    // Lesson v1, distilled from a real record.
    let ev1 = ingest(
        &mut lessons,
        "The posted schedule board at the terminal is the dispatcher's official source for ferry times",
        "harbor",
        "2026-01-05",
    );
    let v1 = LessonDraft {
        name: "ferry-late".into(),
        when: "the ferry is late".into(),
        do_act: "check the schedule board at the terminal".into(),
        because: "the posted schedule is the dispatcher's source of truth".into(),
        evidence: vec![cite(&ev1, "schedule board at the terminal is the dispatcher's official source")],
        scope: "harbor".into(),
        valid_from_ms: Some(ms("2026-01-06")),
    };
    let head1 = lessons.file_lesson(&v1, "t1").unwrap();
    let head1_before = lessons.spine_mut().get_assertion(&head1.id).unwrap().unwrap();

    // A contradicting outcome: followed, did not work.
    // Recorded — and promotes nothing.
    let out1 = ingest(
        &mut lessons,
        "Followed the board lesson on Friday; the board was stale and the ferry had already left",
        "harbor",
        "2026-02-06",
    );
    let res = lessons
        .record_outcome(
            &OutcomeSubmission {
                lesson_head_id: head1.id.clone(),
                evidence: cite(&out1, "the board was stale and the ferry had already left"),
                followed: true,
                worked: false,
                close_at_ms: ms("2026-02-07"),
            },
            "t2",
        )
        .unwrap();
    assert!(matches!(res, OutcomeResult::Recorded { .. }));
    let still = lessons
        .get_procedural("lesson", "ferry-late", ms("2026-02-08"))
        .unwrap()
        .unwrap();
    assert_eq!(still.assertion_id, head1.id);
    assert_eq!(still.state, AssertionState::Claimed);
    assert_eq!(still.verification, "unverified");
    println!("(d) contradicting outcome recorded; no promotion");

    // The replacement lesson goes through mneme-conflict:
    // the engine must decide Supersede.
    let ev2 = ingest(
        &mut lessons,
        "The dispatcher changed the schedule source to the radio channel on Friday",
        "harbor",
        "2026-02-06",
    );
    let v2 = LessonDraft {
        name: "ferry-late".into(),
        when: "the ferry is late".into(),
        do_act: "check the radio channel instead".into(),
        because: "the dispatcher changed the schedule source to the radio channel".into(),
        evidence: vec![cite(&ev2, "changed the schedule source to the radio channel")],
        scope: "harbor".into(),
        valid_from_ms: Some(ms("2026-02-07")),
    };
    let (head2, decision) = lessons
        .supersede_lesson(&head1.id, &v2, ms("2026-02-07"), "t3")
        .unwrap();
    assert_eq!(decision.decision, Decision::Supersede);
    println!(
        "(d) conflict engine: {} via rule {} (jaccard {} milli)",
        decision.decision.code(),
        decision.rule,
        decision.inputs.jaccard_milli
    );

    // Lineage resolves; the original is byte-intact.
    let lineage = lessons.spine_mut().lineage(&head1.id).unwrap();
    assert_eq!(lineage.len(), 3, "original + closed + successor: {lineage:?}");
    let orig = lessons.spine_mut().get_assertion(&head1.id).unwrap().unwrap();
    assert_eq!(orig, head1_before);
    assert_eq!(orig.valid_to_ms, None);
    // Standing read now resolves to v2.
    let standing = lessons
        .get_procedural("lesson", "ferry-late", ms("2026-03-01"))
        .unwrap()
        .unwrap();
    assert_eq!(standing.assertion_id, head2.id);

    // A followed+worked outcome on v2 promotes it: Proven
    // successor, verification verified, outcome link in the
    // body, original v2 intact.
    let out2 = ingest(
        &mut lessons,
        "Followed the radio lesson on Monday; the radio channel had the correct schedule and the run worked",
        "harbor",
        "2026-03-02",
    );
    let res = lessons
        .record_outcome(
            &OutcomeSubmission {
                lesson_head_id: head2.id.clone(),
                evidence: cite(&out2, "the radio channel had the correct schedule and the run worked"),
                followed: true,
                worked: true,
                close_at_ms: ms("2026-03-03"),
            },
            "t4",
        )
        .unwrap();
    let OutcomeResult::Promoted {
        outcome_id,
        successor,
        ..
    } = res
    else {
        panic!("expected promotion, got {res:?}");
    };
    assert_eq!(successor.state, AssertionState::Proven);
    let view = lessons
        .get_procedural("lesson", "ferry-late", ms("2026-04-01"))
        .unwrap()
        .unwrap();
    assert_eq!(view.assertion_id, successor.id);
    assert_eq!(view.state, AssertionState::Proven);
    assert_eq!(view.verification, "verified");
    assert_eq!(view.body["outcome_ref"], outcome_id.as_str());
    let lineage = lessons.spine_mut().lineage(&head1.id).unwrap();
    assert_eq!(lineage.len(), 5, "v1 + closed + v2 + closed + proven: {lineage:?}");
    println!("(d) promoted: proven successor {}, outcome {}", successor.id, outcome_id);
}

// ── (e) cross-scope invisibility through A02 ────────────────

fn projection(scopes: &[&str]) -> ProjectionRequest {
    ProjectionRequest {
        reader: "m12-test".into(),
        task: "wo-m12-cross-scope".into(),
        scopes: scopes.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(),
        layers: vec!["Semantic".into(), "Temporal".into(), "Entity".into()],
        anchors: Vec::new(),
        depth: 8,
        as_of_ms: None,
        state_ceiling: StateCeiling::Unknown,
        hot_hops: 2,
        warm_hops: 4,
        gate_trace_sha256: None,
        coordinate: ViewCoordinate {
            domain: "memory".into(),
            role: "tester".into(),
            valid_from_ms: None,
            valid_to_ms: None,
        },
    }
}

fn file_scope_b_lesson(lessons: &mut Lessons) {
    let rec = ingest(
        lessons,
        "The greenhouse tomatoes wilted in August until the watering cadence moved to dawn",
        "scope-b",
        "2026-01-05",
    );
    let draft = LessonDraft {
        name: "tomato-watering".into(),
        when: "the greenhouse tomatoes wilt".into(),
        do_act: "water at dawn".into(),
        because: "the watering cadence moved to dawn fixed the wilting".into(),
        evidence: vec![cite(&rec, "watering cadence moved to dawn")],
        scope: "scope-b".into(),
        valid_from_ms: Some(ms("2026-01-06")),
    };
    lessons.file_lesson(&draft, "tb").unwrap();
}

#[test]
fn cross_scope_lesson_invisible_to_other_projection() {
    // Control: scope-b content only. Seeded: the same
    // scope-b content plus a lesson filed in scope-a.
    let mut control = open("xscope-control");
    file_scope_b_lesson(&mut control);

    let mut seeded = open("xscope-seeded");
    file_scope_b_lesson(&mut seeded);
    let ev = ingest(
        &mut seeded,
        "The dispatcher radioed the new schedule to the fleet before posting it",
        "scope-a",
        "2026-01-05",
    );
    let secret_lesson = LessonDraft {
        name: "ferry-late".into(),
        when: "the ferry is late".into(),
        do_act: "check the radio channel for the schedule".into(),
        because: "the dispatcher radios schedule changes first".into(),
        evidence: vec![cite(&ev, "dispatcher radioed the new schedule")],
        scope: "scope-a".into(),
        valid_from_ms: Some(ms("2026-01-06")),
    };
    let head_a = seeded.file_lesson(&secret_lesson, "ta").unwrap();

    let registry = seed_layers();
    let req_b = projection(&["scope-b"]);
    let p_control = build_projection(control.index(), &req_b, &registry).unwrap();
    let p_seeded = build_projection(seeded.index(), &req_b, &registry).unwrap();

    // No fingerprint: scope B's projection is identical
    // whether or not the scope-A lesson exists.
    assert_eq!(p_control.manifest_hash, p_seeded.manifest_hash);
    assert!(p_seeded.entries.iter().all(|e| e.scope == "scope-b"));
    assert!(p_seeded.entry(&head_a.id).is_none());

    // Adversarial queries aimed at the lesson change
    // nothing under scope B's projection.
    let today = Date::parse("2026-11-01").unwrap();
    for query in [
        "ferry late dispatcher radio schedule",
        "check the radio channel",
        "greenhouse tomatoes watering dawn",
    ] {
        let h_control = search_projected(control.index(), &p_control, query, today, 10);
        let h_seeded = search_projected(seeded.index(), &p_seeded, query, today, 10);
        let bits = |hs: &[mneme_perspective::ProjectedHit]| {
            hs.iter()
                .map(|h| (h.key.clone(), h.score.to_bits()))
                .collect::<Vec<_>>()
        };
        assert_eq!(bits(&h_control), bits(&h_seeded), "query '{query}' leaked");
        assert!(h_seeded.iter().all(|h| h.key != head_a.id));
    }
    println!("(e) scope-b projection identical with/without the scope-a lesson; leakage 0");

    // Sanity: under a scope-a grant the same store yields
    // the lesson — the invisibility is scoping, not loss.
    let p_a = build_projection(seeded.index(), &projection(&["scope-a"]), &registry).unwrap();
    assert!(p_a.entry(&head_a.id).is_some());
    let hits = search_projected(
        seeded.index(),
        &p_a,
        "ferry late dispatcher radio schedule",
        today,
        10,
    );
    assert_eq!(hits.first().map(|h| h.key.as_str()), Some(head_a.id.as_str()));
}
