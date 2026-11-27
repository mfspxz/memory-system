//! Acceptance 2 + 3 — Channel ordering under a hostile
//! interface; Resource fail-closed. Plus handshake proof
//! verification, retry teardown, and stale teardown.

use comms_identity::Identity;
use comms_link::{Link, LinkConfig, LinkEvent, TeardownReason};
use comms_transport::{Packet, PacketType};

fn config() -> LinkConfig {
    LinkConfig {
        window: 4,
        max_retries: 5,
        rto_ms: 100,
        keepalive_ms: 10_000,
        stale_ms: 60_000,
        resource_part_size: 100,
        resource_max_rounds: 3,
    }
}

struct Pair {
    initiator: Link,
    responder: Link,
    dest_pub: [u8; 64],
}

fn established_pair() -> Pair {
    let dest_id = Identity::generate().unwrap();
    let dest = dest_id.destination("lucidota", &["mneme"]);
    let dest_pub = dest_id.public_bytes();
    let (mut initiator, request) = Link::initiate(config(), dest, 4);
    let (mut responder, proof) =
        Link::accept(config(), &dest_id, dest, &request, 0).expect("accept");
    let follow = initiator.handle_packet(&proof, Some(&dest_pub), 1);
    assert!(initiator.is_established());
    assert_eq!(follow.len(), 1); // the RTT packet
    responder.handle_packet(&follow[0], None, 2);
    assert!(responder.is_established());
    initiator.take_events();
    responder.take_events();
    Pair {
        initiator,
        responder,
        dest_pub,
    }
}

/// A hostile shuttler: drops every 7th packet, duplicates every
/// 5th, and reverses each batch — shuffle, duplication, and loss
/// in one deterministic pattern.
struct Hostile {
    counter: usize,
}

impl Hostile {
    fn new() -> Self {
        Hostile { counter: 0 }
    }
    fn xfer(&mut self, batch: Vec<Packet>) -> Vec<Packet> {
        let mut out = Vec::new();
        for p in batch {
            self.counter += 1;
            if self.counter % 7 == 3 {
                continue; // dropped
            }
            if self.counter % 5 == 0 {
                out.push(p.clone()); // duplicated
            }
            out.push(p);
        }
        out.reverse(); // shuffled
        out
    }
}

#[test]
fn handshake_rejects_a_forged_proof() {
    let dest_id = Identity::generate().unwrap();
    let dest = dest_id.destination("lucidota", &["mneme"]);
    let (mut initiator, request) = Link::initiate(config(), dest, 4);
    let (_responder, mut proof) =
        Link::accept(config(), &dest_id, dest, &request, 0).expect("accept");
    proof.data[40] ^= 1; // corrupt the signature
    let pubk = dest_id.public_bytes();
    initiator.handle_packet(&proof, Some(&pubk), 1);
    assert!(initiator.is_torn_down());
    let events = initiator.take_events();
    assert!(matches!(
        events[0],
        LinkEvent::TornDown(TeardownReason::BadProof)
    ));
}

#[test]
fn channel_delivers_in_order_over_a_hostile_interface() {
    let mut pair = established_pair();
    let messages: Vec<Vec<u8>> = (0..20u32)
        .map(|i| format!("message-{i:02}").into_bytes())
        .collect();
    let mut now = 10u64;
    let mut to_responder: Vec<Packet> = Vec::new();
    for m in &messages {
        to_responder.extend(pair.initiator.send_channel(m, now));
    }
    let mut hostile = Hostile::new();
    let mut received: Vec<Vec<u8>> = Vec::new();
    for _round in 0..300 {
        now += 50;
        // initiator -> responder (hostile)
        let batch = hostile.xfer(std::mem::take(&mut to_responder));
        let mut back: Vec<Packet> = Vec::new();
        for p in &batch {
            back.extend(pair.responder.handle_packet(p, None, now));
        }
        received.extend(pair.responder.poll_delivered());
        // responder -> initiator (hostile): acks
        let batch = hostile.xfer(back);
        let mut fwd: Vec<Packet> = Vec::new();
        for p in &batch {
            fwd.extend(pair.initiator.handle_packet(p, Some(&pair.dest_pub), now));
        }
        to_responder.extend(fwd);
        // retransmission ticks
        let (retry_i, _) = pair.initiator.tick(now);
        to_responder.extend(retry_i);
        let (retry_r, _) = pair.responder.tick(now);
        for p in &retry_r {
            to_responder.extend(pair.initiator.handle_packet(p, Some(&pair.dest_pub), now));
        }
        if received.len() == messages.len() {
            break;
        }
    }
    assert_eq!(received, messages, "channel must deliver strictly in order, no duplicates");
    assert!(!pair.initiator.is_torn_down());
    assert!(!pair.responder.is_torn_down());
}

#[test]
fn channel_retries_exhausted_tears_down_never_stalls() {
    let mut pair = established_pair();
    let _ = pair.initiator.send_channel(b"unreachable", 10);
    let mut now = 10u64;
    let mut torn = false;
    for _ in 0..50 {
        now += 100;
        let (_pkts, events) = pair.initiator.tick(now);
        if events
            .iter()
            .any(|e| matches!(e, LinkEvent::TornDown(TeardownReason::RetriesExhausted)))
        {
            torn = true;
            break;
        }
    }
    assert!(torn, "link must tear down after bounded retries");
    assert!(pair.initiator.is_torn_down());
}

#[test]
fn stale_link_tears_down() {
    let mut pair = established_pair();
    let (_pkts, events) = pair.initiator.tick(10 + 60_001);
    assert!(events
        .iter()
        .any(|e| matches!(e, LinkEvent::TornDown(TeardownReason::Stale))));
}

#[test]
fn resource_transfers_intact_and_fails_closed() {
    // Happy path.
    let mut pair = established_pair();
    let payload: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
    let header = pair.initiator.send_resource(&payload, [9u8; 8], 10).unwrap();
    let mut now = 20u64;
    let mut to_resp = vec![header];
    let mut got: Option<Vec<u8>> = None;
    let mut sent_event = false;
    for _ in 0..100 {
        now += 10;
        let mut back = Vec::new();
        for p in &to_resp {
            back.extend(pair.responder.handle_packet(p, None, now));
        }
        for e in pair.responder.take_events() {
            if let LinkEvent::ResourceReceived(data) = e {
                got = Some(data);
            }
        }
        let mut fwd = Vec::new();
        for p in &back {
            fwd.extend(pair.initiator.handle_packet(p, Some(&pair.dest_pub), now));
        }
        for e in pair.initiator.take_events() {
            if matches!(e, LinkEvent::ResourceSent { .. }) {
                sent_event = true;
            }
        }
        to_resp = fwd;
        if got.is_some() && sent_event {
            break;
        }
    }
    assert_eq!(got.expect("resource delivered"), payload);
    assert!(sent_event);

    // Fail-closed: part index 2 is permanently lost.
    let mut pair = established_pair();
    let header = pair.initiator.send_resource(&payload, [7u8; 8], 10).unwrap();
    let mut to_resp = vec![header];
    let mut now = 20u64;
    let mut failed = false;
    for _ in 0..200 {
        now += 100;
        let mut back = Vec::new();
        for p in &to_resp {
            // Hostile filter: drop every part with index 2.
            if p.packet_type == PacketType::Data
                && p.data.len() > 11
                && p.data[0] == 0x09
                && u16::from_be_bytes([p.data[9], p.data[10]]) == 2
            {
                continue;
            }
            back.extend(pair.responder.handle_packet(p, None, now));
        }
        assert!(
            !pair
                .responder
                .take_events()
                .iter()
                .any(|e| matches!(e, LinkEvent::ResourceReceived(_))),
            "partial data must never reach the application"
        );
        let mut fwd = Vec::new();
        for p in &back {
            fwd.extend(pair.initiator.handle_packet(p, Some(&pair.dest_pub), now));
        }
        let (tick_pkts, events) = pair.initiator.tick(now);
        if events
            .iter()
            .any(|e| matches!(e, LinkEvent::ResourceFailed { .. }))
        {
            failed = true;
        }
        fwd.extend(tick_pkts);
        to_resp = fwd;
        if failed {
            break;
        }
    }
    assert!(failed, "transfer with a permanently lost part must conclude FAILED");
}
