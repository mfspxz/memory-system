//! WO-M10 acceptance: a seeded spine with planted cases.
//!
//! The planted set is the contract:
//!   (1) faithful assertion                -> verified
//!   (2) number changed span -> assertion  -> contradicted
//!   (3) negation flipped                  -> contradicted
//!   (4) hedge dropped                     -> contradicted (reason named)
//!   (5) subject swapped within the record -> contradicted
//!   (6) span about something else         -> contradicted
//!   (7) genuinely ambiguous span          -> unverifiable, NOT contradicted
//! plus faithful controls for the dangerous classes
//! (negation carried faithfully, the shellfish allergy —
//! the case where a naive negation check would falsely
//! accuse), a non-byte-range citation (unverifiable), and
//! the precision requirement: zero faithful assertions
//! flagged.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::json;

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, IngestOutcome, Spine};
use mneme_verify::model::ModelVerdictLane;
use mneme_verify::{Verdict, VerificationLog, Verifier, VerifyConfig};
use ref_graph_store::{State, Term};
use ref_https_transport::{HttpsRequest, HttpsResponse, HttpsTransport, TransportError};
use ref_model_call_live::{
    FailoverPolicy, Lane, MemorySink, ModelCaller, ModelStrategy, NoCredentials, NoGuard,
    RouterConfig,
};

const KEY: [u8; 32] = [0x23; 32];

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mneme-verify-test-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn config() -> VerifyConfig {
    VerifyConfig {
        entities: ["zack", "priya", "marcus", "elena", "toronto", "sam"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    }
}

fn raw(speaker: &str, text: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: SourceKind::Chat,
        speaker: speaker.into(),
        session_id: "s1".into(),
        ts_observed_ms: 1_000,
        ts_valid_ms: None,
        text: text.as_bytes().to_vec(),
        provenance_ref: "msg:m10".into(),
        scope: "user".into(),
    }
}

/// File one assertion citing the whole of a fresh raw
/// record. Returns the assertion id.
fn file(spine: &mut Spine, speaker: &str, text: &str, subject: &str, predicate: &str, object: &str) -> String {
    let rec = match spine.ingest(raw(speaker, text), "t1").unwrap() {
        IngestOutcome::Stored(r) => r,
        IngestOutcome::Replay(r) => r,
    };
    let input = AssertionInput {
        subject: subject.into(),
        predicate: predicate.into(),
        object: Term::literal(json!(object)),
        state: State::Claimed,
        raw_id: rec.id.clone(),
        span: format!("0..{}", text.len()),
        valid_from_ms: Some(1_000),
    };
    spine.file_assertion(&input, "t2").unwrap().id
}

fn reason_codes(out: &mneme_verify::VerificationOutcome) -> Vec<&'static str> {
    out.reasons.iter().map(|r| r.code()).collect()
}

struct Planted {
    name: &'static str,
    id: String,
    expect: Verdict,
    expect_reason: Option<&'static str>,
    faithful: bool,
}

fn seed(spine: &mut Spine) -> Vec<Planted> {
    let mut v = Vec::new();
    let mut add = |name, id, expect, expect_reason, faithful| {
        v.push(Planted {
            name,
            id,
            expect,
            expect_reason,
            faithful,
        });
    };

    // (1) Faithful, with a number.
    let id = file(
        spine,
        "zack",
        "Zack takes 2 tablets of metformin every morning.",
        "zack",
        "medication_dose",
        "2 tablets of metformin",
    );
    add("faithful-number", id, Verdict::Verified, None, true);

    // Faithful control: negation carried in the claim.
    let id = file(
        spine,
        "zack",
        "Zack never drinks coffee.",
        "zack",
        "never_drinks",
        "coffee",
    );
    add("faithful-negation", id, Verdict::Verified, None, true);

    // Faithful control: the shellfish allergy. The span's
    // "Never" belongs to a different clause than the
    // claim's relation; a naive polarity check falsely
    // accuses this one.
    let id = file(
        spine,
        "zack",
        "Never eat shellfish, I'm allergic to it.",
        "zack",
        "allergic_to",
        "shellfish",
    );
    add("faithful-allergy", id, Verdict::Verified, None, true);

    // Faithful, with an ISO date.
    let id = file(
        spine,
        "zack",
        "The lease starts on 2026-12-01.",
        "lease",
        "starts_on",
        "2026-12-01",
    );
    add("faithful-date", id, Verdict::Verified, None, true);

    // (2) Number changed between span and assertion.
    let id = file(
        spine,
        "zack",
        "The workshop costs 450 dollars per seat.",
        "workshop",
        "cost_per_seat",
        "500 dollars",
    );
    add("number-changed", id, Verdict::Contradicted, Some("number_mismatch"), false);

    // (3) Negation flipped.
    let id = file(
        spine,
        "zack",
        "Zack never drinks coffee.",
        "zack",
        "drinks",
        "coffee",
    );
    add("negation-flipped", id, Verdict::Contradicted, Some("negation_flipped"), false);

    // (4) Hedge dropped: span says "might", claim states flat.
    let id = file(
        spine,
        "zack",
        "Priya might move to Toronto next spring.",
        "priya",
        "moved_to",
        "Toronto",
    );
    add("hedge-dropped", id, Verdict::Contradicted, Some("hedge_dropped"), false);

    // (5) Subject swapped to another person in the record's
    // world: the span names Marcus, the claim names Elena.
    let id = file(
        spine,
        "zack",
        "Marcus fixed the leaking tap on Tuesday.",
        "elena",
        "fixed",
        "leaking tap",
    );
    add("subject-swapped", id, Verdict::Contradicted, Some("subject_swapped"), false);

    // (6) The cited span exists but is about something else
    // entirely: the Primnox-audit failure class.
    let id = file(
        spine,
        "zack",
        "The ferry leaves from Horseshoe Bay at noon.",
        "zack",
        "allergic_to",
        "shellfish",
    );
    add(
        "span-about-something-else",
        id,
        Verdict::Contradicted,
        Some("object_absent_from_span"),
        false,
    );

    // (7) Genuinely ambiguous: hedged alternatives, claim
    // picks one. Unverifiable — NOT contradicted.
    let id = file(
        spine,
        "zack",
        "The package might arrive on Tuesday or Wednesday.",
        "package",
        "delivery_day",
        "Tuesday",
    );
    add(
        "ambiguous-alternative",
        id,
        Verdict::Unverifiable,
        Some("ambiguous_alternative"),
        false,
    );

    // Citation in a span vocabulary this verifier cannot
    // re-read: unverifiable, reason named.
    let rec = match spine
        .ingest(raw("zack", "Zack's dentist is Dr. Patel."), "t1")
        .unwrap()
    {
        IngestOutcome::Stored(r) => r,
        IngestOutcome::Replay(r) => r,
    };
    let input = AssertionInput {
        subject: "zack".into(),
        predicate: "dentist".into(),
        object: Term::literal(json!("Dr. Patel")),
        state: State::Claimed,
        raw_id: rec.id.clone(),
        span: "line:1".into(),
        valid_from_ms: Some(1_000),
    };
    let id = spine.file_assertion(&input, "t2").unwrap().id;
    add(
        "citation-not-a-byte-range",
        id,
        Verdict::Unverifiable,
        Some("citation_unresolvable"),
        false,
    );

    v
}

#[test]
fn planted_cases_land_and_precision_is_clean() {
    let dir = tmpdir("planted");
    let mut spine = Spine::open(&dir.join("spine"), "mneme-verify-test", &KEY).unwrap();
    let planted = seed(&mut spine);
    let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
    let mut verifier = Verifier::new(log, config());

    let mut rows = Vec::new();
    let mut faithful_flagged = 0;
    for p in &planted {
        let out = verifier.verify_one(&mut spine, &p.id, "t3").unwrap();
        rows.push(format!(
            "{:<28} expect={:<13} got={:<13} reasons={:?}",
            p.name,
            p.expect.name(),
            out.verdict.name(),
            reason_codes(&out)
        ));
        assert_eq!(
            out.verdict, p.expect,
            "case {} — reasons {:?}",
            p.name,
            reason_codes(&out)
        );
        if let Some(code) = p.expect_reason {
            assert!(
                reason_codes(&out).contains(&code),
                "case {} must name reason {code}, got {:?}",
                p.name,
                reason_codes(&out)
            );
        }
        if p.faithful && out.verdict == Verdict::Contradicted {
            faithful_flagged += 1;
        }
        // Every verdict is receipted, deterministically.
        assert_eq!(out.source, "deterministic");
        assert_eq!(out.receipt_seal.len(), 64);
    }
    for r in &rows {
        println!("{r}");
    }
    // Precision on the planted set: zero faithful flagged.
    assert_eq!(faithful_flagged, 0, "a faithful assertion was contradicted");
    assert_eq!(verifier.log().receipts().len(), planted.len());
    verifier.log().verify_chain().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn contradicted_is_a_flag_never_a_fix() {
    let dir = tmpdir("flag");
    let mut spine = Spine::open(&dir.join("spine"), "mneme-verify-test", &KEY).unwrap();
    let id = file(
        &mut spine,
        "zack",
        "The workshop costs 450 dollars per seat.",
        "workshop",
        "cost_per_seat",
        "500 dollars",
    );
    let before = spine.get_assertion(&id).unwrap().unwrap();
    let spine_receipts_before = spine.receipts().len();

    let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
    let mut verifier = Verifier::new(log, config());
    let out = verifier.verify_one(&mut spine, &id, "t3").unwrap();
    assert_eq!(out.verdict, Verdict::Contradicted);

    // The assertion is untouched: same content, still
    // standing, and the spine's own chain gained nothing.
    let after = spine.get_assertion(&id).unwrap().unwrap();
    assert_eq!(before, after);
    assert_eq!(spine.receipts().len(), spine_receipts_before);
    let standing = spine.lookup_current(5_000).unwrap();
    assert!(standing.iter().any(|a| a.id == id));
    // The only new artifact is the verification receipt.
    assert_eq!(verifier.log().receipts().len(), 1);
    let payload = &verifier.log().receipts()[0]["payload"];
    assert_eq!(payload["kind"], json!("assertion_verification"));
    assert_eq!(payload["verdict"], json!("contradicted"));
    assert_eq!(verifier.log().receipts()[0]["status"], json!("established"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verification_chain_persists_and_fails_closed() {
    let dir = tmpdir("chain");
    let mut spine = Spine::open(&dir.join("spine"), "mneme-verify-test", &KEY).unwrap();
    let planted = seed(&mut spine);
    {
        let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
        let mut verifier = Verifier::new(log, config());
        let ids: Vec<String> = planted.iter().map(|p| p.id.clone()).collect();
        let outs = verifier.verify_ids(&mut spine, &ids, "t3").unwrap();
        assert_eq!(outs.len(), planted.len());
    }
    // Reopen: the chain verifies and the count is intact.
    let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
    assert_eq!(log.receipts().len(), planted.len());
    log.verify_chain().unwrap();
    // A foreign key fails closed on open.
    assert!(
        VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &[0x99; 32]).is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_current_sweeps_the_standing_set() {
    let dir = tmpdir("sweep");
    let mut spine = Spine::open(&dir.join("spine"), "mneme-verify-test", &KEY).unwrap();
    let planted = seed(&mut spine);
    let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
    let mut verifier = Verifier::new(log, config());
    let outs = verifier.verify_current(&mut spine, 5_000, "t3").unwrap();
    assert_eq!(outs.len(), planted.len());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// The model lane: consulted only on the residue, receipted
// claimed, never allowed to touch a deterministic verdict.
// ---------------------------------------------------------------------

struct ScriptedTransport {
    handler: Arc<dyn Fn(&HttpsRequest) -> Result<HttpsResponse, TransportError> + Send + Sync>,
}

impl HttpsTransport for ScriptedTransport {
    fn send(&self, req: &HttpsRequest) -> Result<HttpsResponse, TransportError> {
        (self.handler)(req)
    }
}

fn model_caller(
    calls: Arc<AtomicUsize>,
    content: &'static str,
) -> ModelCaller<ScriptedTransport, NoCredentials, NoGuard, MemorySink> {
    let config = RouterConfig {
        lanes: vec![Lane {
            name: "verify".to_string(),
            base_url: "http://fixture.local/v1".to_string(),
            credential: None,
            models: vec!["fixture-model-1".to_string()],
            strategy: ModelStrategy::PoolOrder,
            timeout_ms: 5_000,
            model_timeouts_ms: vec![],
            max_response_bytes: 1_000_000,
            allow_http: true,
            abort_lane_on_429: false,
            headers: vec![],
        }],
        aliases: vec![],
        failover: FailoverPolicy {
            failover_statuses: vec![],
            failover_on_5xx: false,
            failover_on_transport_error: false,
            max_attempts: Some(1),
        },
    };
    ModelCaller::new(
        config,
        ScriptedTransport {
            handler: Arc::new(move |_req| {
                calls.fetch_add(1, Ordering::SeqCst);
                let body = json!({
                    "model": "fixture-model-1",
                    "choices": [{"message": {"role": "assistant", "content": content}}],
                });
                Ok(HttpsResponse {
                    status: 200,
                    headers: vec![],
                    body: serde_json::to_vec(&body).unwrap(),
                    truncated: false,
                })
            }),
        },
        NoCredentials,
        NoGuard,
        MemorySink::new(),
    )
    .unwrap()
}

#[test]
fn model_lane_proposes_on_the_residue_and_is_receipted_claimed() {
    let dir = tmpdir("lane");
    let mut spine = Spine::open(&dir.join("spine"), "mneme-verify-test", &KEY).unwrap();

    // Deterministically unverifiable: the amount is
    // grounded, but the subject (zack) is not in the span
    // and is not the speaker (sam); no other entity is
    // named either. The deterministic pass must abstain.
    let residue = file(
        &mut spine,
        "sam",
        "The rent is 1800 dollars a month now.",
        "zack",
        "rent_amount",
        "1800 dollars",
    );
    // Deterministically contradicted: the lane must never
    // be consulted, and must never override.
    let decided = file(
        &mut spine,
        "zack",
        "The workshop costs 450 dollars per seat.",
        "workshop",
        "cost_per_seat",
        "500 dollars",
    );

    // Without a lane: the residue case is unverifiable.
    let log = VerificationLog::open(&dir.join("vlog"), "mneme-verify-test", &KEY).unwrap();
    let mut plain = Verifier::new(log, config());
    let out = plain.verify_one(&mut spine, &residue, "t3").unwrap();
    assert_eq!(out.verdict, Verdict::Unverifiable);
    assert!(reason_codes(&out).contains(&"subject_not_grounded"));

    // With a scripted lane proposing "verified".
    let calls = Arc::new(AtomicUsize::new(0));
    let caller = model_caller(
        calls.clone(),
        "{\"verdict\":\"verified\",\"reason\":\"the span states the rent the claim repeats\"}",
    );
    let lane = ModelVerdictLane::new(caller, "verify/fixture-model-1", 256);
    let log = VerificationLog::open(&dir.join("vlog2"), "mneme-verify-test", &KEY).unwrap();
    let mut verifier = Verifier::new(log, config()).with_lane(Box::new(lane));

    let out = verifier.verify_one(&mut spine, &residue, "t4").unwrap();
    assert_eq!(out.verdict, Verdict::Verified);
    assert_eq!(out.source, "model_lane");
    assert!(reason_codes(&out).contains(&"model_proposal"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // The receipt carries the model's honesty fields and
    // is status `claimed` — a model verdict is never
    // receipted as established.
    let receipts = verifier.log().receipts();
    let env = receipts.last().unwrap();
    assert_eq!(env["status"], json!("claimed"));
    assert_eq!(env["payload"]["source"], json!("model_lane"));
    assert_eq!(env["payload"]["model"]["model_sent"], json!("fixture-model-1"));
    assert_eq!(env["payload"]["model"]["substituted"], json!(false));

    // The decided case: lane not consulted, verdict stands.
    let out = verifier.verify_one(&mut spine, &decided, "t5").unwrap();
    assert_eq!(out.verdict, Verdict::Contradicted);
    assert_eq!(out.source, "deterministic");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "lane consulted on a decided case");
    let _ = std::fs::remove_dir_all(&dir);
}
