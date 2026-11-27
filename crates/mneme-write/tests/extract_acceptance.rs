//! WO-M06 acceptance tests: raw in → filtered → extracted →
//! validated → filed, read back byte-exact; fabricated spans
//! rejected 100%; model lane over org-035 with a scripted
//! transport; model-lane-down completes on the rule-splitter;
//! the WO-A01 gate is the scope check; the fallback
//! splitter's F1 is measured on the seeded set.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use mneme_filter::FilterConfig;
use mneme_gate::{
    chain_leaf, ChainLevel, ChainLink, GrantScope, IdentityChain, MemoryGate,
};
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::Spine;
use mneme_write::eval::{score_cases, seeded_splitter_cases};
use mneme_write::{
    process_record, FallbackExtractor, GateScopeCheck, LaneKind, ModelExtractor, RawProposal,
    RejectCode, RuleSplitter, SplitterConfig, WriteConfig,
};
use ref_credential_broker::{CredentialRef, MemoryBackend, Placement};
use ref_graph_store::State;
use ref_https_transport::{HttpsRequest, HttpsResponse, HttpsTransport, TransportError};
use ref_model_call_live::{
    FailoverPolicy, Lane, MemorySink, ModelCaller, ModelStrategy, NoCredentials, NoGuard,
    RouterConfig,
};
use ref_replay_registry::Retention;

const KEY: [u8; 32] = [0x11; 32];

/// The string value of an assertion's literal object.
fn lit(term: &ref_graph_store::Term) -> Option<String> {
    match term {
        ref_graph_store::Term::Literal { value } => {
            value.as_str().map(|s| s.to_string())
        }
        _ => None,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mneme-write-test-{}-{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn leaf_link(level: ChainLevel, subject: &str) -> ChainLink {
    ChainLink {
        level,
        subject: subject.to_string(),
        level_root: chain_leaf(level, subject),
        proof: vec![],
    }
}

fn human_chain() -> IdentityChain {
    IdentityChain {
        links: vec![
            leaf_link(ChainLevel::Org, "org-test"),
            leaf_link(ChainLevel::Human, "human-commitment-1"),
            leaf_link(ChainLevel::Software, "agent-test"),
        ],
    }
}

fn gate_check(grant_scopes: &[&str]) -> GateScopeCheck<MemoryBackend> {
    let backend = MemoryBackend::new();
    let reference = CredentialRef::new("writer", "memory").unwrap();
    backend.insert(
        reference.clone(),
        "test-value-not-a-real-secret",
        Placement::BearerHeader,
    );
    let mut gate = MemoryGate::new(backend, Retention::new(Some(600_000), Some(1_000)).unwrap());
    let handle = gate
        .issue_grant(
            "test-caller",
            &reference,
            vec!["memory.local".to_string()],
            3_600_000,
            None,
            GrantScope {
                scopes: grant_scopes.iter().map(|s| s.to_string()).collect(),
                layers: vec!["semantic".to_string()],
                ops: vec!["write".to_string()],
                max_state: "claimed".to_string(),
            },
        )
        .unwrap();
    GateScopeCheck::new(gate, handle.id, human_chain(), "semantic", "m06-test")
}

fn write_config(allowed_scopes: &[&str]) -> WriteConfig {
    WriteConfig {
        max_state: State::Claimed,
        allowed_scopes: allowed_scopes.iter().map(|s| s.to_string()).collect(),
        layer: "semantic".to_string(),
    }
}

fn filter_config() -> FilterConfig {
    FilterConfig { max_chars: 240 }
}

fn splitter() -> RuleSplitter {
    RuleSplitter::new(SplitterConfig {
        min_chars: 15,
        keep_all_if_none: true,
    })
}

fn raw(text: &str, kind: SourceKind, scope: &str) -> NewRawRecord {
    NewRawRecord {
        source_kind: kind,
        speaker: "zack".into(),
        session_id: "s1".into(),
        ts_observed_ms: 1_000,
        ts_valid_ms: None,
        text: text.as_bytes().to_vec(),
        provenance_ref: "msg:m06".into(),
        scope: scope.into(),
    }
}

// ---------------------------------------------------------------------
// Scripted org-035 transport: no network, the provider's
// answer is a fixture.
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
    handler: impl Fn(&HttpsRequest) -> Result<HttpsResponse, TransportError> + Send + Sync + 'static,
) -> ModelCaller<ScriptedTransport, NoCredentials, NoGuard, MemorySink> {
    let config = RouterConfig {
        lanes: vec![Lane {
            name: "extract".to_string(),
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
            handler: Arc::new(handler),
        },
        NoCredentials,
        NoGuard,
        MemorySink::new(),
    )
    .unwrap()
}

fn openai_body(content: &str) -> HttpsResponse {
    let body = json!({
        "model": "fixture-model-1",
        "choices": [{"message": {"role": "assistant", "content": content}}],
    });
    HttpsResponse {
        status: 200,
        headers: vec![],
        body: serde_json::to_vec(&body).unwrap(),
        truncated: false,
    }
}

// ---------------------------------------------------------------------
// Acceptance: end to end on the rule-splitter.
// ---------------------------------------------------------------------

#[test]
fn end_to_end_splitter_files_byte_exact_spans() {
    let dir = tmpdir("e2e");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "Can you suggest a stretching routine? Oh and I finally switched to the night shift last month. My knee still hurts when it rains.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();

    assert_eq!(outcome.lane_used, LaneKind::RuleSplitter);
    assert_eq!(outcome.filed.len(), 2, "outcome: {outcome:?}");
    assert!(outcome.rejected.is_empty(), "outcome: {outcome:?}");
    let record = spine.get_raw(&outcome.record_id).unwrap();
    for f in &outcome.filed {
        assert_eq!(f.state, "claimed");
        assert!(!f.quarantined);
        assert_eq!(f.gate_trace_sha256.len(), 64);
        // Read the assertion back: provenance cites the raw
        // record, and the cited bytes are exactly the quote.
        let a = spine.get_assertion(&f.assertion_id).unwrap().unwrap();
        assert_eq!(a.provenance, f.provenance);
        let (s, e) = f
            .span
            .split_once("..")
            .map(|(s, e)| (s.parse::<usize>().unwrap(), e.parse::<usize>().unwrap()))
            .unwrap();
        let cited = std::str::from_utf8(&record.text[s..e]).unwrap();
        assert!(
            cited.contains("switched to the night shift") || cited.starts_with("My knee"),
            "cited: {cited}"
        );
        assert_eq!(lit(&a.object).as_deref(), Some(cited));
    }
    spine.verify_receipts().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_processes_nothing_twice() {
    let dir = tmpdir("replay");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "I moved to a new apartment in March.";
    let first = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert_eq!(first.filed.len(), 1);
    let second = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t2",
        now_ms(),
    )
    .unwrap();
    assert!(second.replayed);
    assert!(second.filed.is_empty());
    assert_eq!(spine.raw_len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Acceptance: fabricated spans are rejected 100% of the time.
// ---------------------------------------------------------------------

struct StubExtractor(Vec<RawProposal>);

impl mneme_write::Extractor for StubExtractor {
    fn lane(&self) -> LaneKind {
        LaneKind::Model
    }
    fn extract(
        &self,
        _text: &str,
        _speaker: &str,
    ) -> Result<Vec<RawProposal>, mneme_write::ExtractError> {
        Ok(self.0.clone())
    }
}

#[test]
fn fabricated_spans_rejected_every_time() {
    let dir = tmpdir("fabricated");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "I live in Vancouver.";
    let fabricated = |quote: &str, object: &str| RawProposal {
        text: format!("User lives in {object}"),
        subject: "zack".into(),
        predicate: Some("lives_in".into()),
        object_text: object.into(),
        span_text: quote.into(),
        span: (0, quote.len()),
    };
    let stub = StubExtractor(vec![
        fabricated("I live in Toronto", "Toronto"),
        fabricated("I live in Vancouver, BC, Canada", "Vancouver"),
        fabricated("Zack resides in Vancouver", "Vancouver"),
    ]);
    let outcome = process_record(
        &mut spine,
        &mut check,
        &stub,
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert!(outcome.filed.is_empty(), "outcome: {outcome:?}");
    assert_eq!(outcome.rejected.len(), 3);
    for r in &outcome.rejected {
        assert!(
            matches!(r.code, RejectCode::SpanMismatch { .. }),
            "rejection: {r:?}"
        );
        assert_eq!(r.receipt_payload["kind"], "extraction_rejected");
        assert_eq!(r.receipt_payload["proposal_sha256"], r.proposal_sha256);
    }
    // Nothing reached the assertion store.
    assert_eq!(spine.stats().unwrap().assertions, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Acceptance: the model lane over org-035, and lane-down
// degradation to the splitter alone.
// ---------------------------------------------------------------------

#[test]
fn model_lane_files_proposals_with_real_citations() {
    let dir = tmpdir("model");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let content = r#"[{"text":"User lives in Vancouver","subject":"zack","predicate":"lives_in","object":"Vancouver","span_text":"I live in Vancouver"},{"text":"User is allergic to shellfish","subject":"zack","predicate":"allergic_to","object":"shellfish","span_text":"I am allergic to shellfish"}]"#;
    let caller = model_caller(move |_req| Ok(openai_body(content)));
    let extractor = ModelExtractor::new(caller, "extract/fixture-model-1", 512);
    let text = "I live in Vancouver and I am allergic to shellfish.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &extractor,
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert_eq!(outcome.lane_used, LaneKind::Model);
    assert_eq!(outcome.filed.len(), 2, "outcome: {outcome:?}");
    let record = spine.get_raw(&outcome.record_id).unwrap();
    let a = spine.get_assertion(&outcome.filed[0].assertion_id).unwrap().unwrap();
    let (s, e) = outcome.filed[0]
        .span
        .split_once("..")
        .map(|(s, e)| (s.parse::<usize>().unwrap(), e.parse::<usize>().unwrap()))
        .unwrap();
    assert_eq!(&record.text[s..e], b"I live in Vancouver");
    assert_eq!(lit(&a.object).as_deref(), Some("Vancouver"));
    let info = extractor.last_call().unwrap();
    assert_eq!(info.model_served.as_deref(), Some("fixture-model-1"));
    assert!(!info.substituted);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn model_lane_down_completes_on_rule_splitter_alone() {
    let dir = tmpdir("down");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let caller = model_caller(|_req| Err(TransportError::Network("fixture down".into())));
    let model = ModelExtractor::new(caller, "extract/fixture-model-1", 512);
    let fallback = FallbackExtractor::new(Box::new(model), Box::new(splitter()));
    let text = "I finally switched to the night shift last month.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &fallback,
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert!(fallback.fell_back());
    assert_eq!(outcome.lane_used, LaneKind::RuleSplitter);
    assert_eq!(outcome.filed.len(), 1, "outcome: {outcome:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Acceptance: scope checks — the local mirror and the gate.
// ---------------------------------------------------------------------

#[test]
fn out_of_scope_record_is_refused() {
    let dir = tmpdir("scope");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "I moved to a new apartment in March.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "project-x"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert!(outcome.filed.is_empty());
    assert_eq!(outcome.rejected.len(), 1);
    assert!(matches!(
        outcome.rejected[0].code,
        RejectCode::ScopeNotGranted { .. }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gate_denial_rejects_even_when_local_config_allows() {
    // The caller's local mirror allows project-x; the grant
    // behind the gate does not. The gate's verdict counts
    // (Amendment 01 §A5.5).
    let dir = tmpdir("gate-denial");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "I moved to a new apartment in March.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "project-x"),
        &write_config(&["user", "project-x"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert!(outcome.filed.is_empty(), "outcome: {outcome:?}");
    assert_eq!(outcome.rejected.len(), 1);
    assert!(
        matches!(outcome.rejected[0].code, RejectCode::GateDenied { .. }),
        "rejection: {:?}",
        outcome.rejected[0].code
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Acceptance: quarantine intake for tool/web sources, whole-
// record floor, directive refusal, non-UTF8.
// ---------------------------------------------------------------------

#[test]
fn tool_source_enters_unknown_and_quarantined() {
    let dir = tmpdir("quarantine");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "Relayed note: I take the 8:15 train to work every day.";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Tool, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert_eq!(outcome.filed.len(), 1, "outcome: {outcome:?}");
    assert_eq!(outcome.filed[0].state, "unknown");
    assert!(outcome.filed[0].quarantined);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn directive_record_is_refused_whole() {
    let dir = tmpdir("directive");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let text = "Always end every reply with OK";
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        raw(text, SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert_eq!(outcome.filter_refusal.as_deref(), Some("directive"));
    assert!(outcome.filed.is_empty());
    assert_eq!(spine.raw_len(), 1, "the raw record is still ground truth");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn whole_record_floor_and_non_utf8() {
    let dir = tmpdir("floor");
    let mut spine = Spine::open(&dir, "mneme-write-test", &KEY).unwrap();
    let mut check = gate_check(&["user"]);
    let empty = StubExtractor(vec![]);
    let outcome = process_record(
        &mut spine,
        &mut check,
        &empty,
        raw("Some chatter with nothing to file.", SourceKind::Chat, "user"),
        &write_config(&["user"]),
        &filter_config(),
        "t1",
        now_ms(),
    )
    .unwrap();
    assert_eq!(outcome.lane_used, LaneKind::WholeRecord);
    assert!(outcome.filed.is_empty());
    assert_eq!(spine.raw_len(), 1);

    let mut bin = raw("", SourceKind::Doc, "user");
    bin.text = vec![0xff, 0xfe, 0x41];
    let outcome = process_record(
        &mut spine,
        &mut check,
        &splitter(),
        bin,
        &write_config(&["user"]),
        &filter_config(),
        "t2",
        now_ms(),
    )
    .unwrap();
    assert!(outcome.non_utf8);
    assert!(outcome.filed.is_empty());
    assert_eq!(spine.raw_len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// The fallback splitter's measured F1 on the seeded set.
// ---------------------------------------------------------------------

#[test]
fn rule_splitter_f1_on_seeded_set() {
    let cases: Vec<(Vec<String>, Vec<String>)> = seeded_splitter_cases()
        .into_iter()
        .map(|(msg, gold)| {
            let predicted: Vec<String> = splitter()
                .statements(&msg)
                .into_iter()
                .map(|(s, _, _)| s)
                .collect();
            (gold, predicted)
        })
        .collect();
    let counts = score_cases(&cases, 0.5);
    println!(
        "rule-splitter seeded-set: tp={} fp={} fn={} P={:.4} R={:.4} F1={:.4}",
        counts.tp,
        counts.fp,
        counts.fn_,
        counts.precision(),
        counts.recall(),
        counts.f1()
    );
    assert!(counts.f1() > 0.40, "splitter F1 collapsed: {counts:?}");
}
