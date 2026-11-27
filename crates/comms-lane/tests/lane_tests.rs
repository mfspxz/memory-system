//! Acceptance 4, 5, 6, 7 — lane isolation, smoothing /
//! anti-starvation, the no-policy grep test + preset
//! reproduction, and store-and-forward restart persistence.

use comms_lane::*;
use comms_receipt_bridge::ReceiptBridge;
use std::path::PathBuf;

fn retry() -> RetryPolicy {
    RetryPolicy {
        max_retries: 3,
        deprioritise_step: 2,
        backoff_ms: 0,
    }
}

fn test_config() -> LaneConfig {
    LaneConfig {
        classes: vec![
            LaneClass {
                name: "fast".into(),
                priority: 0,
                max_in_flight: 64,
                rate: Some(TokenBucket {
                    capacity: 2,
                    refill_per_sec: 1,
                }),
                batch_window_ms: None,
                jitter_ms: None,
                promote_after_ms: None,
                retry: retry(),
            },
            LaneClass {
                name: "slow".into(),
                priority: 5,
                max_in_flight: 64,
                rate: None,
                batch_window_ms: None,
                jitter_ms: None,
                promote_after_ms: Some(1_000),
                retry: retry(),
            },
            LaneClass {
                name: "shadow".into(),
                priority: 9,
                max_in_flight: 64,
                rate: None,
                batch_window_ms: Some(500),
                jitter_ms: Some(500),
                promote_after_ms: None,
                retry: retry(),
            },
        ],
        rules: vec![
            ClassifyRule {
                verdict: Some("hold".into()),
                receipt_state: None,
                trust_min_milli: None,
                trust_max_milli: None,
                deadline_within_ms: None,
                lane: "shadow".into(),
            },
            ClassifyRule {
                verdict: None,
                receipt_state: Some("established".into()),
                trust_min_milli: None,
                trust_max_milli: None,
                deadline_within_ms: None,
                lane: "slow".into(),
            },
            ClassifyRule {
                verdict: None,
                receipt_state: None,
                trust_min_milli: None,
                trust_max_milli: None,
                deadline_within_ms: None,
                lane: "fast".into(),
            },
        ],
        fallback_lane: "slow".into(),
    }
}

fn meta_fast() -> MessageMeta {
    MessageMeta {
        receipt_state: Some("claimed".into()),
        ..Default::default()
    }
}

#[test]
fn lane_isolation_shadow_saturation_does_not_delay_fast() {
    let mut sched = Scheduler::new(test_config());
    // Saturate the shadow class first.
    for i in 0..50 {
        sched.enqueue(
            "mneme",
            format!("shadow-{i}").as_bytes(),
            MessageMeta {
                verdict: Some("hold".into()),
                ..Default::default()
            },
            0,
        );
    }
    let fast = sched.enqueue("mneme", b"urgent", meta_fast(), 0);
    // Shadow items are still inside their batch window; the fast
    // item dispatches immediately, in the very first batch.
    let batch = sched.dispatch(0);
    assert_eq!(batch.len(), 1);
    assert_eq!(
        batch[0].id, fast.id,
        "fast item must dispatch in the first batch despite shadow saturation"
    );
    // After the batch window the shadow class flows on its own.
    let batch2 = sched.dispatch(2_000);
    assert!(batch2.iter().all(|i| i.lane == "shadow"));
    assert_eq!(batch2.len(), 50);
}

#[test]
fn pacing_bucket_bounds_dispatch() {
    // Smoothing: a class's token bucket bounds how much of it
    // dispatches at once, and refills at the config's rate.
    let mut sched = Scheduler::new(test_config());
    for i in 0..5 {
        sched.enqueue("mneme", format!("f{i}").as_bytes(), meta_fast(), 0);
    }
    let batch = sched.dispatch(0);
    assert_eq!(batch.len(), 2, "bucket capacity bounds the first burst");
    for item in &batch {
        sched.complete(&item.id);
    }
    assert_eq!(sched.dispatch(0).len(), 0, "bucket is empty");
    let batch = sched.dispatch(1_000);
    assert_eq!(batch.len(), 1, "one second of refill admits one more");
}

#[test]
fn anti_starvation_pacing_and_promotion() {
    // No pacing on fast here: fast is always eligible and always
    // ahead — the only thing that can serve the slow item is
    // aging/promotion. (Pacing is covered separately above; when
    // fast is paced off, slow flowing is idle-capacity use, not
    // starvation.)
    let mut cfg = test_config();
    cfg.classes[0].rate = None;
    let mut sched = Scheduler::new(cfg);
    let slow = sched.enqueue(
        "mneme",
        b"bulk",
        MessageMeta {
            receipt_state: Some("established".into()),
            ..Default::default()
        },
        0,
    );
    assert_eq!(slow.lane, "slow");
    // A continuous fast burst, one new item every 100 ms; the
    // caller can send only one item per round.
    let mut now = 0u64;
    let mut slow_sent_at: Option<u64> = None;
    for round in 0..40 {
        now = round * 100;
        sched.enqueue("mneme", format!("fast-{round}").as_bytes(), meta_fast(), now);
        let batch = sched.dispatch(now);
        if let Some(first) = batch.first() {
            let first_id = first.id.clone();
            for item in batch.iter().skip(1) {
                sched.release(&item.id);
            }
            sched.complete(&first_id);
            if first_id == slow.id {
                slow_sent_at = Some(now);
                break;
            }
        }
    }
    let sent = slow_sent_at.expect("slow item must eventually be served");
    assert!(
        sent >= 1_000,
        "promotion is what serves it, at/after the promote interval (got {sent})"
    );
    assert!(sent <= 1_500, "promoted item is served promptly (got {sent})");
    let events = sched.take_events();
    assert!(events
        .iter()
        .any(|e| matches!(e, LaneEvent::Promoted { id, .. } if *id == slow.id)));
}

#[test]
fn retry_deprioritises_then_discards_but_never_deletes() {
    let mut cfg = test_config();
    cfg.classes[0].rate = None;
    let mut sched = Scheduler::new(cfg);
    let a = sched.enqueue("mneme", b"a", meta_fast(), 0);
    let b = sched.enqueue("mneme", b"b", meta_fast(), 0);
    let batch = sched.dispatch(0);
    assert_eq!(batch.len(), 2);
    // Fail a: offset grows by the config's step. b goes back to
    // the queue untouched so the next dispatch shows the order.
    let mut item = sched.fail(&a.id, 0).unwrap();
    assert_eq!(item.priority_offset, 2);
    sched.release(&b.id);
    let batch = sched.dispatch(0);
    assert_eq!(batch.len(), 2);
    let pos_a = batch.iter().position(|i| i.id == a.id).unwrap();
    let pos_b = batch.iter().position(|i| i.id == b.id).unwrap();
    assert!(pos_b < pos_a, "deprioritised item serves after its peer");
    sched.complete(&b.id);
    for _ in 0..3 {
        item = sched.fail(&a.id, 0).unwrap();
        if item.retries <= 3 {
            let batch = sched.dispatch(0);
            assert!(batch.iter().any(|i| i.id == a.id));
        }
    }
    assert_eq!(item.retries, 4);
    assert_eq!(sched.discarded().len(), 1);
    assert_eq!(sched.discarded()[0].id, a.id, "discarded items are retained, not deleted");
}

#[test]
fn no_policy_in_lane_source() {
    // Acceptance 6: comms-lane/src ships no thresholds and no
    // lane names. Scan production code (comments stripped, the
    // workspace-guard pattern).
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for e in std::fs::read_dir(&src_dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x == "rs").unwrap_or(false) {
            files.push(p);
        }
    }
    assert!(!files.is_empty());
    let banned = [
        "EMERGENCY",
        "FASTLANE",
        "PRIORITY",
        "SLOWLANE",
        "BACKGROUND",
        "SHADOW",
        "750",
        "86400",
        "259200",
        "0.75",
        "golden",
    ];
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for tok in banned {
            assert!(
                !code.contains(tok),
                "{}: policy token {tok:?} found in comms-lane production code",
                f.display()
            );
        }
    }
}

#[test]
fn zack_preset_reproduces_his_auto_lane_decisions() {
    // Acceptance 6, second half: loading Zack's March-2026
    // preset config reproduces his _auto_lane decisions on a
    // fixed case table derived from priority_queue.py.
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("presets/zack-2026-03.json"),
    )
    .unwrap();
    let cfg = LaneConfig::from_json(&text).unwrap();
    let case = |trust: Option<i64>, deadline_h: Option<u64>, verdict: Option<&str>| {
        cfg.classify(&MessageMeta {
            trust_milli: trust,
            deadline_within_ms: deadline_h.map(|h| h * 3_600_000),
            receipt_state: None,
            privacy_tier: None,
            verdict: verdict.map(|s| s.to_string()),
        })
    };
    // His _auto_lane (CLEAN verdicts):
    assert_eq!(case(Some(900), Some(12), Some("CLEAN")), "EMERGENCY");
    assert_eq!(case(Some(100), Some(1), Some("CLEAN")), "EMERGENCY");
    assert_eq!(case(Some(900), Some(48), Some("CLEAN")), "FASTLANE");
    assert_eq!(case(Some(900), Some(100), Some("CLEAN")), "NORMAL");
    assert_eq!(case(Some(800), None, Some("CLEAN")), "NORMAL");
    assert_eq!(case(Some(600), None, Some("CLEAN")), "SLOWLANE");
    assert_eq!(case(Some(300), None, Some("CLEAN")), "BACKGROUND");
    assert_eq!(case(Some(499), None, Some("CLEAN")), "BACKGROUND");
    assert_eq!(case(Some(750), None, Some("CLEAN")), "NORMAL");
    assert_eq!(case(Some(500), None, Some("CLEAN")), "SLOWLANE");
    // His TrustScorer routing (decided before the queue):
    assert_eq!(case(Some(900), Some(1), Some("WATCH")), "SLOWLANE");
    assert_eq!(case(Some(900), Some(1), Some("QUARANTINE")), "SHADOW");
    assert_eq!(case(Some(900), None, Some("CONFIRMED")), "SHADOW");
    // Destination naming follows his gateway convention.
    assert_eq!(
        lane_destination_name("mneme", "FASTLANE"),
        "lucidota.mneme.lane_fastlane"
    );
}

#[test]
fn store_and_forward_survives_restart_with_receipts() {
    // Acceptance 7.
    let dir = std::env::temp_dir().join(format!("comms-lane-sf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let key = b"lane-test-key";
    let mut cfg = test_config();
    cfg.classes[0].rate = None;
    {
        let bridge = ReceiptBridge::open(&dir, key, "comms-lane-test").unwrap();
        let mut sf = StoreAndForward::open(&dir, cfg.clone(), Some(bridge)).unwrap();
        let one = sf
            .enqueue("mneme", b"one", meta_fast(), 0, "2026-11-23T00:00:00Z")
            .unwrap();
        let _two = sf
            .enqueue("mneme", b"two", meta_fast(), 0, "2026-11-23T00:00:01Z")
            .unwrap();
        let batch = sf.dispatch(0);
        assert_eq!(batch.len(), 2);
        sf.complete(&one.id, "2026-11-23T00:00:02Z").unwrap();
        assert_eq!(sf.bridge_count(), Some(3)); // 2 sent + 1 delivered
    }
    // Restart: the delivered item stays delivered (superseded in
    // the log), the queued one is still queued, nothing deleted.
    {
        let bridge = ReceiptBridge::open(&dir, key, "comms-lane-test").unwrap();
        assert_eq!(bridge.verify_on_disk().unwrap(), 3);
        let sf = StoreAndForward::open(&dir, cfg.clone(), Some(bridge)).unwrap();
        assert_eq!(sf.scheduler().queued_len(), 1);
        assert_eq!(sf.scheduler().discarded().len(), 0);
        let mut sf = sf;
        let batch = sf.dispatch(0);
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].payload(), b"two");
    }
    // The log itself still holds every record.
    let log = std::fs::read_to_string(dir.join("queue.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 3); // queued, queued, delivered
    std::fs::remove_dir_all(&dir).unwrap();
}
