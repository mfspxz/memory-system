//! DOGFOOD — the memory system eats the comms layer first.
//!
//! mneme-boot ↔ the read-only observer, two threads on UDP
//! loopback: a real Reticulum-profile handshake (request / proof
//! / RTT), a real boot request carried over the Channel *through
//! a lane* (classified, dispatched, receipted by the
//! store-and-forward queue), and a real verification report —
//! produced by mneme-observer's `observe_spine_store` over a real
//! spine store — carried back. Every message is receipted in
//! `lucidota-receipt/1` envelopes.

use comms_identity::Identity;
use comms_lane::*;
use comms_link::{Link, LinkConfig};
use comms_receipt_bridge::ReceiptBridge;
use comms_transport::{Interface, Packet, TcpInterface};
use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, Spine};
use ref_graph_store::{State, Term};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEY: [u8; 32] = [0x2a; 32];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn link_config() -> LinkConfig {
    LinkConfig {
        window: 8,
        max_retries: 5,
        rto_ms: 200,
        keepalive_ms: 5_000,
        stale_ms: 30_000,
        resource_part_size: 256,
        resource_max_rounds: 3,
    }
}

fn lane_config() -> LaneConfig {
    LaneConfig {
        classes: vec![LaneClass {
            name: "fast".into(),
            priority: 0,
            max_in_flight: 4,
            rate: None,
            batch_window_ms: None,
            jitter_ms: None,
            promote_after_ms: None,
            retry: RetryPolicy {
                max_retries: 3,
                deprioritise_step: 2,
                backoff_ms: 10,
            },
        }],
        rules: vec![ClassifyRule {
            verdict: None,
            receipt_state: None,
            trust_min_milli: None,
            trust_max_milli: None,
            deadline_within_ms: None,
            lane: "fast".into(),
        }],
        fallback_lane: "fast".into(),
    }
}

#[test]
fn boot_and_observer_exchange_over_lane_and_channel() {
    // A real spine store for the observer to verify.
    let base = std::env::temp_dir().join(format!("comms-dogfood-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store_dir = base.join("store");
    {
        let mut spine = Spine::open(&store_dir, "dogfood", &KEY).unwrap();
        let rec = match spine
            .ingest(
                NewRawRecord {
                    source_kind: SourceKind::Chat,
                    speaker: "zack".into(),
                    session_id: "dogfood".into(),
                    ts_observed_ms: 1_000,
                    ts_valid_ms: None,
                    text: b"Zack is allergic to shellfish".to_vec(),
                    provenance_ref: "msg:dogfood".into(),
                    scope: "user".into(),
                },
                "2026-11-23T00:00:00Z",
            )
            .unwrap()
        {
            mneme_spine::IngestOutcome::Stored(r) => r,
            _ => panic!("first ingest must store"),
        };
        spine
            .file_assertion(
                &AssertionInput {
                    subject: "zack".into(),
                    predicate: "allergic_to".into(),
                    object: Term::literal(serde_json::json!("shellfish")),
                    state: State::Claimed,
                    raw_id: rec.id.clone(),
                    span: "21..30".into(),
                    valid_from_ms: Some(1_000),
                },
                "2026-11-23T00:00:01Z",
            )
            .unwrap();
    }

    // Addressing: the observer's fast-lane destination, per the
    // lane destination convention.
    let observer_id = Identity::generate().unwrap();
    let dest_name = lane_destination_name("observer", "fast");
    assert_eq!(dest_name, "lucidota.observer.lane_fast");
    let dest = observer_id.destination("lucidota", &["observer", "lane_fast"]);
    let dest_pub = observer_id.public_bytes();

    let port_base = 20_000 + (std::process::id() % 9_000) as u16;
    let boot_addr = format!("127.0.0.1:{port_base}");
    let obs_addr = format!("127.0.0.1:{}", port_base + 1);

    // Observer thread: accepts the link, answers boot requests
    // with verification reports. It has no hands — it reads the
    // store and reports; it writes nothing.
    // (Loopback transport here is TCP: this sandbox refuses UDP
    // sends with EPERM — proven 2026-11-23 — so the dogfood runs
    // the Channel over TcpInterface on loopback. LocalInterface
    // remains the same-box UDP interface where UDP is permitted.)
    let listener = std::net::TcpListener::bind(&obs_addr).expect("observer listen");
    let store_dir_obs = store_dir.clone();
    let obs_thread = std::thread::spawn(move || {
        let mut iface = TcpInterface::accept(&listener, 500).expect("observer accept");
        let mut link: Option<Link> = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            for raw in iface.recv() {
                let Some(pkt) = Packet::parse(&raw) else {
                    continue;
                };
                if link.is_none() {
                    if let Some((l, proof)) =
                        Link::accept(link_config(), &observer_id, dest, &pkt, now_ms())
                    {
                        iface.send(&proof.serialize());
                        link = Some(l);
                    }
                    continue;
                }
                let l = link.as_mut().unwrap();
                let follow = l.handle_packet(&pkt, None, now_ms());
                for p in &follow {
                    iface.send(&p.serialize());
                }
                for msg in l.poll_delivered() {
                    let req: serde_json::Value =
                        serde_json::from_slice(&msg).expect("boot request json");
                    assert_eq!(req["kind"], "boot_request");
                    let report = mneme_observer::observe_spine_store(&store_dir_obs, &KEY);
                    let report_json = serde_json::to_vec(&report).unwrap();
                    let out = l.send_channel(&report_json, now_ms());
                    for p in &out {
                        iface.send(&p.serialize());
                    }
                    return report;
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("observer: no boot request arrived");
    });

    // Boot side: the request goes through a lane first.
    let lane_dir = base.join("lane");
    let bridge = ReceiptBridge::open(&lane_dir, b"dogfood-bridge-key", "mneme-boot").unwrap();
    let mut sf = StoreAndForward::open(&lane_dir, lane_config(), Some(bridge)).unwrap();
    let boot_request = serde_json::json!({
        "kind": "boot_request",
        "requester": "mneme-boot",
        "job": "verify_store",
        "destination": dest_name,
        "anchors": ["zack"],
    });
    let item = sf
        .enqueue(
            "observer",
            &serde_json::to_vec(&boot_request).unwrap(),
            MessageMeta {
                receipt_state: Some("claimed".into()),
                ..Default::default()
            },
            now_ms(),
            "2026-11-23T00:00:02Z",
        )
        .unwrap();
    assert_eq!(item.lane, "fast");
    assert_eq!(item.destination_name, dest_name);
    let dispatched = sf.dispatch(now_ms());
    assert_eq!(dispatched.len(), 1);
    let payload = dispatched[0].payload();

    // Boot side link over TCP loopback.
    let _ = boot_addr;
    let mut iface = {
        let mut attempt = None;
        for _ in 0..100 {
            match TcpInterface::connect(&obs_addr, 500) {
                Ok(i) => {
                    attempt = Some(i);
                    break;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        attempt.expect("boot connect")
    };
    let (mut link, request) = Link::initiate(link_config(), dest, 8);
    iface.send(&request.serialize());
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let mut last_request_ms = now_ms();
    let mut sent_payload = false;
    let mut report_json: Option<serde_json::Value> = None;
    while std::time::Instant::now() < deadline {
        // No auto-reconnect in the link layer — but the initial
        // request is the caller's to resend until the proof lands
        // (the peer may not have bound its socket yet).
        if !link.is_established() && now_ms().saturating_sub(last_request_ms) >= 100 {
            iface.send(&request.serialize());
            last_request_ms = now_ms();
        }
        for raw in iface.recv() {
            let Some(pkt) = Packet::parse(&raw) else {
                continue;
            };
            let follow = link.handle_packet(&pkt, Some(&dest_pub), now_ms());
            for p in &follow {
                iface.send(&p.serialize());
            }
            if link.is_established() && !sent_payload {
                let out = link.send_channel(&payload, now_ms());
                for p in &out {
                    iface.send(&p.serialize());
                }
                sent_payload = true;
            }
            for msg in link.poll_delivered() {
                report_json = Some(serde_json::from_slice(&msg).expect("report json"));
            }
        }
        if report_json.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let report = report_json.expect("verification report must arrive over the channel");
    let observer_report = obs_thread.join().expect("observer thread");

    // The report is the observer's real verdict on the real store.
    assert_eq!(report["ok"], true);
    assert_eq!(report["chain"]["ok"], true);
    assert_eq!(report["chain"]["envelopes"], 2);
    assert_eq!(observer_report.ok, true);
    assert!(link.is_established());

    // Lane bookkeeping: delivery recorded + receipted.
    sf.complete(&item.id, "2026-11-23T00:00:03Z").unwrap();
    assert_eq!(sf.bridge_count(), Some(2)); // sent (claimed) + delivered (established)
    let bridge2 = ReceiptBridge::open(&lane_dir, b"dogfood-bridge-key", "mneme-boot").unwrap();
    assert_eq!(bridge2.verify_on_disk().unwrap(), 2);

    println!(
        "DOGFOOD TRANSCRIPT: dest={} link={} lane={} report_ok={} chain_envelopes={} receipts={}",
        dest_name,
        hex::encode(link.link_id()),
        item.lane,
        report["ok"],
        report["chain"]["envelopes"],
        sf.bridge_count().unwrap(),
    );
    std::fs::remove_dir_all(&base).unwrap();
}
