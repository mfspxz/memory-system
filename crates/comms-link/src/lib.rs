//! comms-link — links in the Reticulum profile.
//!
//! A link is established in three packets, as in RNS:
//! request → proof → RTT. The request carries fresh ephemeral
//! X25519 + Ed25519 keys (forward secrecy by construction); the
//! proof is an Ed25519 signature by the destination's long-term
//! key over the handshake material, which is what authenticates
//! the peer; the initiator stays anonymous unless it chooses to
//! identify inside the encrypted link. Session keys are derived
//! from the ephemeral agreement via HKDF-SHA256 and traffic is
//! ChaCha20-Poly1305.
//!
//! Above the raw link (unordered, lossy — a lost raw packet is
//! silently lost, exactly as RNS) sit the two ordered layers:
//!
//! * **Channel** — 16-bit sequence numbers; the receiver delivers
//!   only the contiguous run; a sliding window sized by caller
//!   config; bounded retries, then the link is torn down.
//! * **Resource** — chunked, checksummed bulk transfer; fails
//!   closed: a transfer with a permanently lost part concludes
//!   FAILED and zero partial bytes reach the application.
//!
//! There is **no auto-reconnect**: teardown is a typed event and
//! re-establishment is the caller's decision (fail-fast-forward,
//! never a silent stall). All timing is caller-driven (`now_ms`
//! parameters) — the crate owns no clock and no threads, so every
//! behaviour is deterministic under test.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use comms_identity::Identity;
use comms_transport::{Interface, Packet, PacketType};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const K_LINK_REQUEST: u8 = 0x01;
const K_PROOF: u8 = 0x02;
const K_RTT: u8 = 0x03;
const K_DATA: u8 = 0x04;
const K_CHANNEL: u8 = 0x05;
const K_CHANNEL_ACK: u8 = 0x06;
const K_KEEPALIVE: u8 = 0x07;
const K_RESOURCE_HEADER: u8 = 0x08;
const K_RESOURCE_PART: u8 = 0x09;
const K_RESOURCE_ACK: u8 = 0x0A;
const K_RESOURCE_HEADER_ACK: u8 = 0x0B;

/// Caller-supplied link policy. No `Default` — window, retries,
/// and timing are the caller's numbers (RNS's own values — window
/// 2–48 by RTT class, 5 channel retries — are a config the caller
/// may choose, not constants baked in here).
#[derive(Debug, Clone)]
pub struct LinkConfig {
    pub window: usize,
    pub max_retries: u32,
    pub rto_ms: u64,
    pub keepalive_ms: u64,
    pub stale_ms: u64,
    pub resource_part_size: usize,
    pub resource_max_rounds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeardownReason {
    RetriesExhausted,
    Stale,
    BadProof,
    PeerClosed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    Established { link_id: [u8; 16], rtt_ms: Option<u64> },
    TornDown(TeardownReason),
    ResourceReceived(Vec<u8>),
    ResourceFailed { transfer_id: [u8; 8] },
    ResourceSent { transfer_id: [u8; 8] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Initiator,
    Responder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Establishing,
    Established,
    TornDown,
}

struct SentRecord {
    packet: Packet,
    sent_ms: u64,
    retries: u32,
}

struct ResourceSend {
    transfer_id: [u8; 8],
    data: Vec<u8>,
    part_count: u16,
    header_acked: bool,
    acked: Vec<bool>,
    rounds: u32,
    last_progress_ms: u64,
}

struct ResourceRecv {
    transfer_id: [u8; 8],
    total_len: usize,
    part_count: u16,
    sha: [u8; 32],
    parts: BTreeMap<u16, Vec<u8>>,
    done: bool,
}

pub struct Link {
    config: LinkConfig,
    role: Role,
    state: State,
    destination: [u8; 16],
    link_id: [u8; 16],
    // Ephemeral agreement material.
    eph_secret: Option<x25519_dalek::StaticSecret>,
    req_eph_x: [u8; 32],
    req_eph_e: [u8; 32],
    signalling: u8,
    send_key: Option<[u8; 32]>,
    recv_key: Option<[u8; 32]>,
    send_counter: u64,
    // Channel state.
    next_seq_out: u16,
    unacked: BTreeMap<u16, SentRecord>,
    pending_out: std::collections::VecDeque<Vec<u8>>,
    recv_expected: u16,
    recv_buffer: BTreeMap<u16, Vec<u8>>,
    delivered: Vec<Vec<u8>>,
    raw_delivered: Vec<Vec<u8>>,
    // Resource state.
    res_out: Option<ResourceSend>,
    res_in: Option<ResourceRecv>,
    // Timing.
    last_recv_ms: u64,
    last_sent_ms: u64,
    events: Vec<LinkEvent>,
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = Sha256::digest(key);
        k[..32].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let ih = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(ih);
    outer.finalize().into()
}

fn hkdf_sha256(salt: &[u8], ikm: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let prk = hmac_sha256(salt, ikm);
    let mut out = Vec::new();
    let mut t: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while out.len() < len {
        let mut msg = t.clone();
        msg.extend_from_slice(info);
        msg.push(counter);
        t = hmac_sha256(&prk, &msg).to_vec();
        let take = (len - out.len()).min(t.len());
        out.extend_from_slice(&t[..take]);
        counter += 1;
    }
    out
}

fn seal(key: &[u8; 32], counter: u64, plaintext: &[u8]) -> Vec<u8> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce = [0u8; 12];
    nonce[4..].copy_from_slice(&counter.to_be_bytes());
    cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .expect("chacha20poly1305 encrypt")
}

fn open(key: &[u8; 32], counter: u64, ciphertext: &[u8]) -> Option<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce = [0u8; 12];
    nonce[4..].copy_from_slice(&counter.to_be_bytes());
    cipher.decrypt(Nonce::from_slice(&nonce), ciphertext).ok()
}

fn packet(destination: [u8; 16], ty: PacketType, data: Vec<u8>) -> Packet {
    Packet {
        destination,
        packet_type: ty,
        context_flag: false,
        hops: 0,
        data,
    }
}

impl Link {
    /// Begin a link to `destination`. Returns the link and the
    /// LinkRequest packet to send. The link_id is the truncated
    /// SHA-256 of destination ‖ request material, as RNS derives
    /// link ids from the request packet hash.
    pub fn initiate(config: LinkConfig, destination: [u8; 16], window_signal: u8) -> (Link, Packet) {
        let eph = x25519_dalek::StaticSecret::from(
            <[u8; 32]>::try_from(&comms_identity::random_bytes(32).expect("urandom")[..]).unwrap(),
        );
        let eph_x = *x25519_dalek::PublicKey::from(&eph).as_bytes();
        let eph_e_key = ed25519_dalek::SigningKey::from_bytes(
            &<[u8; 32]>::try_from(&comms_identity::random_bytes(32).expect("urandom")[..]).unwrap(),
        );
        let eph_e = eph_e_key.verifying_key().to_bytes();
        let mut data = vec![K_LINK_REQUEST];
        data.extend_from_slice(&eph_x);
        data.extend_from_slice(&eph_e);
        data.push(window_signal);
        let mut h = Sha256::new();
        h.update(destination);
        h.update(&data);
        let fh: [u8; 32] = h.finalize().into();
        let mut link_id = [0u8; 16];
        link_id.copy_from_slice(&fh[..16]);
        let link = Link {
            config,
            role: Role::Initiator,
            state: State::Establishing,
            destination,
            link_id,
            eph_secret: Some(eph),
            req_eph_x: eph_x,
            req_eph_e: eph_e,
            signalling: window_signal,
            send_key: None,
            recv_key: None,
            send_counter: 0,
            next_seq_out: 0,
            unacked: BTreeMap::new(),
            pending_out: std::collections::VecDeque::new(),
            recv_expected: 0,
            recv_buffer: BTreeMap::new(),
            delivered: Vec::new(),
            raw_delivered: Vec::new(),
            res_out: None,
            res_in: None,
            last_recv_ms: 0,
            last_sent_ms: 0,
            events: Vec::new(),
        };
        (link, packet(destination, PacketType::LinkRequest, data))
    }

    /// Accept a LinkRequest addressed to a destination we hold.
    /// Returns the responder link and the Proof packet to send.
    /// The proof signature — by the destination's long-term key
    /// over link_id ‖ initiator ephemeral keys ‖ signalling ‖
    /// responder ephemeral X25519 — is what authenticates us.
    pub fn accept(
        config: LinkConfig,
        identity: &Identity,
        destination: [u8; 16],
        request: &Packet,
        now_ms: u64,
    ) -> Option<(Link, Packet)> {
        if request.packet_type != PacketType::LinkRequest
            || request.destination != destination
            || request.data.len() != 66
            || request.data[0] != K_LINK_REQUEST
        {
            return None;
        }
        let mut req_eph_x = [0u8; 32];
        req_eph_x.copy_from_slice(&request.data[1..33]);
        let mut req_eph_e = [0u8; 32];
        req_eph_e.copy_from_slice(&request.data[33..65]);
        let signalling = request.data[65];
        let mut h = Sha256::new();
        h.update(destination);
        h.update(&request.data);
        let fh: [u8; 32] = h.finalize().into();
        let mut link_id = [0u8; 16];
        link_id.copy_from_slice(&fh[..16]);

        let eph = x25519_dalek::StaticSecret::from(
            <[u8; 32]>::try_from(&comms_identity::random_bytes(32).expect("urandom")[..]).unwrap(),
        );
        let resp_eph_x = *x25519_dalek::PublicKey::from(&eph).as_bytes();
        let mut signed = Vec::new();
        signed.extend_from_slice(&link_id);
        signed.extend_from_slice(&req_eph_x);
        signed.extend_from_slice(&req_eph_e);
        signed.push(signalling);
        signed.extend_from_slice(&resp_eph_x);
        let signature = identity.sign(&signed);

        let shared = eph.diffie_hellman(&x25519_dalek::PublicKey::from(req_eph_x));
        let keys = hkdf_sha256(&link_id, shared.as_bytes(), b"lucidota-link-v1", 64);
        let mut send_key = [0u8; 32];
        send_key.copy_from_slice(&keys[32..]);
        let mut recv_key = [0u8; 32];
        recv_key.copy_from_slice(&keys[..32]);

        let mut data = vec![K_PROOF];
        data.extend_from_slice(&resp_eph_x);
        data.extend_from_slice(&signature);
        let proof = packet(link_id, PacketType::Proof, data);
        let link = Link {
            config,
            role: Role::Responder,
            state: State::Establishing,
            destination,
            link_id,
            eph_secret: None,
            req_eph_x,
            req_eph_e,
            signalling,
            send_key: Some(send_key),
            recv_key: Some(recv_key),
            send_counter: 0,
            next_seq_out: 0,
            unacked: BTreeMap::new(),
            pending_out: std::collections::VecDeque::new(),
            recv_expected: 0,
            recv_buffer: BTreeMap::new(),
            delivered: Vec::new(),
            raw_delivered: Vec::new(),
            res_out: None,
            res_in: None,
            last_recv_ms: now_ms,
            last_sent_ms: now_ms,
            events: Vec::new(),
        };
        Some((link, proof))
    }

    pub fn link_id(&self) -> [u8; 16] {
        self.link_id
    }

    pub fn is_established(&self) -> bool {
        self.state == State::Established
    }

    pub fn is_torn_down(&self) -> bool {
        self.state == State::TornDown
    }

    fn derive_initiator_keys(&mut self, resp_eph_x: &[u8; 32]) {
        let secret = self.eph_secret.take().expect("initiator ephemeral");
        let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from(*resp_eph_x));
        let keys = hkdf_sha256(&self.link_id, shared.as_bytes(), b"lucidota-link-v1", 64);
        let mut send_key = [0u8; 32];
        send_key.copy_from_slice(&keys[..32]);
        let mut recv_key = [0u8; 32];
        recv_key.copy_from_slice(&keys[32..]);
        self.send_key = Some(send_key);
        self.recv_key = Some(recv_key);
    }

    /// Feed one received packet. Returns packets to send back.
    /// `destination_public` is the destination's 64-byte public
    /// key (from its announce) — required for the initiator to
    /// verify the proof; ignored otherwise.
    pub fn handle_packet(
        &mut self,
        pkt: &Packet,
        destination_public: Option<&[u8; 64]>,
        now_ms: u64,
    ) -> Vec<Packet> {
        if self.state == State::TornDown {
            return Vec::new();
        }
        self.last_recv_ms = now_ms;
        let mut out = Vec::new();
        if pkt.data.is_empty() {
            return out;
        }
        match pkt.data[0] {
            K_PROOF if self.role == Role::Initiator && self.state == State::Establishing => {
                if pkt.destination != self.link_id || pkt.data.len() != 97 {
                    return out;
                }
                let mut resp_eph_x = [0u8; 32];
                resp_eph_x.copy_from_slice(&pkt.data[1..33]);
                let signature = &pkt.data[33..97];
                let Some(pubkey) = destination_public else {
                    return out;
                };
                let mut signed = Vec::new();
                signed.extend_from_slice(&self.link_id);
                signed.extend_from_slice(&self.req_eph_x);
                signed.extend_from_slice(&self.req_eph_e);
                signed.push(self.signalling);
                signed.extend_from_slice(&resp_eph_x);
                if Identity::verify(pubkey, &signed, signature).is_err() {
                    self.state = State::TornDown;
                    self.events.push(LinkEvent::TornDown(TeardownReason::BadProof));
                    return out;
                }
                self.derive_initiator_keys(&resp_eph_x);
                // Third packet: encrypted RTT report.
                let key = self.send_key.unwrap();
                let mut plain = Vec::new();
                plain.extend_from_slice(&0u32.to_be_bytes()); // rtt filled by caller's measurement if known
                plain.extend_from_slice(b"rtt");
                let ct = seal(&key, self.send_counter, &plain);
                self.send_counter += 1;
                let mut data = vec![K_RTT];
                data.extend_from_slice(&ct);
                out.push(packet(self.link_id, PacketType::Data, data));
                self.state = State::Established;
                self.events.push(LinkEvent::Established {
                    link_id: self.link_id,
                    rtt_ms: None,
                });
            }
            K_RTT if self.role == Role::Responder && self.state == State::Establishing => {
                let key = self.recv_key.unwrap();
                if open(&key, 0, &pkt.data[1..]).is_some() {
                    self.state = State::Established;
                    self.events.push(LinkEvent::Established {
                        link_id: self.link_id,
                        rtt_ms: None,
                    });
                }
            }
            K_DATA if self.state == State::Established => {
                // Raw link data: unordered, lossy, no delivery promise.
                if pkt.destination == self.link_id && pkt.data.len() > 9 {
                    let counter = u64::from_be_bytes(pkt.data[1..9].try_into().unwrap());
                    if let Some(pt) = open(&self.recv_key.unwrap(), counter, &pkt.data[9..]) {
                        self.raw_delivered.push(pt);
                    }
                }
            }
            K_CHANNEL if self.state == State::Established => {
                if pkt.destination == self.link_id && pkt.data.len() > 3 {
                    let seq = u16::from_be_bytes([pkt.data[1], pkt.data[2]]);
                    if let Some(pt) = open(&self.recv_key.unwrap(), seq as u64, &pkt.data[3..]) {
                        if seq == self.recv_expected {
                            self.delivered.push(pt);
                            self.recv_expected = self.recv_expected.wrapping_add(1);
                            while let Some(buffered) = self.recv_buffer.remove(&self.recv_expected) {
                                self.delivered.push(buffered);
                                self.recv_expected = self.recv_expected.wrapping_add(1);
                            }
                        } else if (seq.wrapping_sub(self.recv_expected) as i16) > 0 {
                            // Ahead of the contiguous run: buffer (dedup).
                            self.recv_buffer.entry(seq).or_insert(pt);
                        }
                        // Behind the run: a duplicate — dropped.
                        let ack_seq = self.recv_expected.wrapping_sub(1);
                        let mut data = vec![K_CHANNEL_ACK];
                        data.extend_from_slice(&ack_seq.to_be_bytes());
                        out.push(packet(self.link_id, PacketType::Data, data));
                    }
                }
            }
            K_CHANNEL_ACK if self.state == State::Established => {
                if pkt.data.len() == 3 {
                    let seq = u16::from_be_bytes([pkt.data[1], pkt.data[2]]);
                    // Cumulative ack: keep only seqs strictly
                    // "after" the acked one in wrap arithmetic.
                    self.unacked.retain(|s, _| {
                        let diff = s.wrapping_sub(seq);
                        diff != 0 && diff < 32768
                    });
                    out.extend(self.flush_pending(now_ms));
                }
            }
            K_RESOURCE_HEADER if self.state == State::Established => {
                if pkt.data.len() == 51 {
                    let mut transfer_id = [0u8; 8];
                    transfer_id.copy_from_slice(&pkt.data[1..9]);
                    let total_len = u32::from_be_bytes(pkt.data[9..13].try_into().unwrap()) as usize;
                    let part_count = u16::from_be_bytes([pkt.data[13], pkt.data[14]]);
                    let mut sha = [0u8; 32];
                    sha.copy_from_slice(&pkt.data[15..47]);
                    // data[47..51] reserved.
                    if self.res_in.as_ref().map(|r| r.transfer_id) != Some(transfer_id) {
                        self.res_in = Some(ResourceRecv {
                            transfer_id,
                            total_len,
                            part_count,
                            sha,
                            parts: BTreeMap::new(),
                            done: false,
                        });
                    }
                    let mut data = vec![K_RESOURCE_HEADER_ACK];
                    data.extend_from_slice(&transfer_id);
                    out.push(packet(self.link_id, PacketType::Data, data));
                }
            }
            K_RESOURCE_PART if self.state == State::Established => {
                if pkt.data.len() > 11 {
                    let mut transfer_id = [0u8; 8];
                    transfer_id.copy_from_slice(&pkt.data[1..9]);
                    let index = u16::from_be_bytes([pkt.data[9], pkt.data[10]]);
                    let bytes = pkt.data[11..].to_vec();
                    let mut complete: Option<Vec<u8>> = None;
                    if let Some(recv) = self.res_in.as_mut() {
                        if recv.transfer_id == transfer_id && !recv.done {
                            recv.parts.insert(index, bytes);
                            if recv.parts.len() == recv.part_count as usize {
                                let mut all = Vec::with_capacity(recv.total_len);
                                let mut ok = true;
                                for i in 0..recv.part_count {
                                    match recv.parts.get(&i) {
                                        Some(p) => all.extend_from_slice(p),
                                        None => {
                                            ok = false;
                                            break;
                                        }
                                    }
                                }
                                if ok && all.len() == recv.total_len {
                                    let digest: [u8; 32] = Sha256::digest(&all).into();
                                    if digest == recv.sha {
                                        recv.done = true;
                                        complete = Some(all);
                                    }
                                }
                            }
                        }
                    }
                    // Ack with the current bitmap.
                    if let Some(recv) = self.res_in.as_ref() {
                        if recv.transfer_id == transfer_id {
                            let mut data = vec![K_RESOURCE_ACK];
                            data.extend_from_slice(&transfer_id);
                            let bitmap_len = (recv.part_count as usize + 7) / 8;
                            let mut bitmap = vec![0u8; bitmap_len];
                            for i in recv.parts.keys() {
                                bitmap[*i as usize / 8] |= 1 << (*i as usize % 8);
                            }
                            data.extend_from_slice(&bitmap);
                            out.push(packet(self.link_id, PacketType::Data, data));
                        }
                    }
                    if let Some(all) = complete {
                        self.events.push(LinkEvent::ResourceReceived(all));
                    }
                }
            }
            K_RESOURCE_ACK if self.state == State::Established => {
                if pkt.data.len() > 9 {
                    let mut transfer_id = [0u8; 8];
                    transfer_id.copy_from_slice(&pkt.data[1..9]);
                    let bitmap = &pkt.data[9..];
                    let mut all_acked = false;
                    if let Some(send) = self.res_out.as_mut() {
                        if send.transfer_id == transfer_id {
                            // Progress means the acked set GREW;
                            // a repeated bitmap for the same parts
                            // must not reset the failure clock.
                            let mut grew = false;
                            for (i, bit) in send.acked.iter_mut().enumerate() {
                                if !*bit
                                    && bitmap.get(i / 8).map(|b| (b >> (i % 8)) & 1 == 1).unwrap_or(false)
                                {
                                    *bit = true;
                                    grew = true;
                                }
                            }
                            if grew {
                                send.last_progress_ms = now_ms;
                            }
                            all_acked = send.acked.iter().all(|a| *a);
                        }
                    }
                    if all_acked {
                        self.res_out = None;
                        self.events.push(LinkEvent::ResourceSent { transfer_id });
                    }
                }
            }
            K_RESOURCE_HEADER_ACK if self.state == State::Established => {
                if pkt.data.len() == 9 {
                    let mut transfer_id = [0u8; 8];
                    transfer_id.copy_from_slice(&pkt.data[1..9]);
                    let mut initial: Vec<Packet> = Vec::new();
                    if let Some(send) = self.res_out.as_mut() {
                        if send.transfer_id == transfer_id && !send.header_acked {
                            send.header_acked = true;
                            send.last_progress_ms = now_ms;
                            initial = self.resource_part_packets();
                        }
                    }
                    out.extend(initial);
                }
            }
            K_KEEPALIVE => {}
            _ => {}
        }
        out
    }

    fn resource_part_packets(&self) -> Vec<Packet> {
        let Some(send) = self.res_out.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, acked) in send.acked.iter().enumerate() {
            if *acked {
                continue;
            }
            let start = i * self.config.resource_part_size;
            let end = usize::min(start + self.config.resource_part_size, send.data.len());
            let mut data = vec![K_RESOURCE_PART];
            data.extend_from_slice(&send.transfer_id);
            data.extend_from_slice(&(i as u16).to_be_bytes());
            data.extend_from_slice(&send.data[start..end]);
            out.push(packet(self.link_id, PacketType::Data, data));
        }
        out
    }

    /// Send one raw (unordered, unacknowledged) encrypted payload.
    pub fn send_data(&mut self, payload: &[u8], now_ms: u64) -> Option<Packet> {
        if self.state != State::Established {
            return None;
        }
        let key = self.send_key?;
        let counter = self.send_counter;
        self.send_counter += 1;
        let ct = seal(&key, counter, payload);
        let mut data = vec![K_DATA];
        data.extend_from_slice(&counter.to_be_bytes());
        data.extend_from_slice(&ct);
        self.last_sent_ms = now_ms;
        Some(packet(self.link_id, PacketType::Data, data))
    }

    /// Queue one Channel message. Returns packets to transmit now
    /// (window permitting); the rest flush as acks arrive.
    pub fn send_channel(&mut self, payload: &[u8], now_ms: u64) -> Vec<Packet> {
        if self.state != State::Established {
            return Vec::new();
        }
        self.pending_out.push_back(payload.to_vec());
        self.flush_pending(now_ms)
    }

    fn flush_pending(&mut self, now_ms: u64) -> Vec<Packet> {
        let mut out = Vec::new();
        while self.unacked.len() < self.config.window {
            let Some(payload) = self.pending_out.pop_front() else {
                break;
            };
            let seq = self.next_seq_out;
            self.next_seq_out = self.next_seq_out.wrapping_add(1);
            let key = self.send_key.unwrap();
            let ct = seal(&key, seq as u64, &payload);
            let mut data = vec![K_CHANNEL];
            data.extend_from_slice(&seq.to_be_bytes());
            data.extend_from_slice(&ct);
            let pkt = packet(self.link_id, PacketType::Data, data);
            self.unacked.insert(
                seq,
                SentRecord {
                    packet: pkt.clone(),
                    sent_ms: now_ms,
                    retries: 0,
                },
            );
            self.last_sent_ms = now_ms;
            out.push(pkt);
        }
        out
    }

    /// Begin a Resource transfer. Returns the header packet;
    /// parts follow once the header is acked.
    pub fn send_resource(&mut self, payload: &[u8], transfer_id: [u8; 8], now_ms: u64) -> Option<Packet> {
        if self.state != State::Established || self.res_out.is_some() {
            return None;
        }
        let part_count = payload
            .len()
            .div_ceil(self.config.resource_part_size) as u16;
        let sha: [u8; 32] = Sha256::digest(payload).into();
        self.res_out = Some(ResourceSend {
            transfer_id,
            data: payload.to_vec(),
            part_count,
            header_acked: false,
            acked: vec![false; part_count as usize],
            rounds: 0,
            last_progress_ms: now_ms,
        });
        let mut data = vec![K_RESOURCE_HEADER];
        data.extend_from_slice(&transfer_id);
        data.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        data.extend_from_slice(&part_count.to_be_bytes());
        data.extend_from_slice(&sha);
        data.extend_from_slice(&[0u8; 4]);
        Some(packet(self.link_id, PacketType::Data, data))
    }

    /// Caller-driven clock: retransmissions, keepalives, stale
    /// teardown, resource rounds. Returns (packets to send, events).
    pub fn tick(&mut self, now_ms: u64) -> (Vec<Packet>, Vec<LinkEvent>) {
        let mut out = Vec::new();
        if self.state == State::TornDown {
            return (out, self.take_events());
        }
        if self.state == State::Established {
            // Stale: nothing heard for too long.
            if now_ms.saturating_sub(self.last_recv_ms) > self.config.stale_ms {
                self.state = State::TornDown;
                self.events.push(LinkEvent::TornDown(TeardownReason::Stale));
                return (out, self.take_events());
            }
            // Channel retransmission.
            let mut teardown = false;
            for rec in self.unacked.values_mut() {
                if now_ms.saturating_sub(rec.sent_ms) >= self.config.rto_ms {
                    if rec.retries >= self.config.max_retries {
                        teardown = true;
                        break;
                    }
                    rec.retries += 1;
                    rec.sent_ms = now_ms;
                    out.push(rec.packet.clone());
                }
            }
            if teardown {
                self.state = State::TornDown;
                self.events.push(LinkEvent::TornDown(TeardownReason::RetriesExhausted));
                return (out, self.take_events());
            }
            // Resource retransmission rounds.
            let mut res_fail: Option<[u8; 8]> = None;
            let mut res_packets = Vec::new();
            if let Some(send) = self.res_out.as_mut() {
                if now_ms.saturating_sub(send.last_progress_ms) >= self.config.rto_ms {
                    if send.rounds >= self.config.resource_max_rounds {
                        res_fail = Some(send.transfer_id);
                    } else {
                        send.rounds += 1;
                        send.last_progress_ms = now_ms;
                        if !send.header_acked {
                            // Resend header.
                            let sha: [u8; 32] = Sha256::digest(&send.data).into();
                            let mut data = vec![K_RESOURCE_HEADER];
                            data.extend_from_slice(&send.transfer_id);
                            data.extend_from_slice(&(send.data.len() as u32).to_be_bytes());
                            data.extend_from_slice(&send.part_count.to_be_bytes());
                            data.extend_from_slice(&sha);
                            data.extend_from_slice(&[0u8; 4]);
                            res_packets.push(packet(self.link_id, PacketType::Data, data));
                        } else {
                            res_packets = self.resource_part_packets();
                        }
                    }
                }
            }
            if let Some(tid) = res_fail {
                self.res_out = None;
                self.events.push(LinkEvent::ResourceFailed { transfer_id: tid });
            }
            out.extend(res_packets);
            // Keepalive.
            if now_ms.saturating_sub(self.last_sent_ms) >= self.config.keepalive_ms
                && out.is_empty()
            {
                out.push(packet(
                    self.link_id,
                    PacketType::Data,
                    vec![K_KEEPALIVE],
                ));
                self.last_sent_ms = now_ms;
            }
        }
        (out, self.take_events())
    }

    pub fn take_events(&mut self) -> Vec<LinkEvent> {
        std::mem::take(&mut self.events)
    }

    /// Channel messages delivered in order since the last call.
    pub fn poll_delivered(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.delivered)
    }

    /// Raw link payloads received since the last call.
    pub fn poll_raw(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.raw_delivered)
    }

    /// Drive a link over an interface: send `packets`, then drain
    /// the interface into the link, returning follow-up packets.
    /// Convenience for binaries and tests; the state machine above
    /// is the real API.
    pub fn pump(
        &mut self,
        iface: &mut dyn Interface,
        to_send: Vec<Packet>,
        destination_public: Option<&[u8; 64]>,
        now_ms: u64,
    ) -> Vec<Packet> {
        for p in &to_send {
            iface.send(&p.serialize());
        }
        let mut follow = Vec::new();
        for raw in iface.recv() {
            if let Some(pkt) = Packet::parse(&raw) {
                if pkt.destination == self.link_id || pkt.destination == self.destination {
                    follow.extend(self.handle_packet(&pkt, destination_public, now_ms));
                }
            }
        }
        for p in &follow {
            iface.send(&p.serialize());
        }
        follow
    }
}
