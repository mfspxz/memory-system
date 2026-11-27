//! comms-transport — moving Reticulum-profile packets between
//! organelles.
//!
//! RNS runs over anything half-duplex with MTU ≥ 500; this crate
//! defines the Rust [`Interface`] trait in that shape and ships
//! three implementations: [`LocalInterface`] (UDP loopback —
//! same-box organelle traffic), [`TcpInterface`] (one peer over
//! TCP, length-prefixed frames), and [`MemoryInterface`] (an
//! in-memory cross-connected pair, for tests and embedding).
//! [`RnsInterface`] is the cross-machine RNS engine binding: its
//! addressing is backed by the `rns-core` dependency (never
//! vendored), cross-checked byte-exactly against Python RNS
//! vectors in comms-identity's tests; the full rns-net engine
//! integration is the step-0 remainder named in the receipt.
//!
//! The [`Transport`] holds the path table: paths are learned from
//! verified announces only, unknown paths fall back to broadcast
//! (the path-request shape), and per-destination route health is
//! exposed as telemetry (RFC-013's link health monitor). No node
//! holds a full route — only the next hop, as in RNS.
//!
//! Nothing here decides policy: MTU, path retention, and
//! rebroadcast behaviour are caller-supplied [`TransportConfig`]
//! fields with no defaults.

use comms_identity::{Announce, Identity};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::time::Duration;

pub const DEFAULT_RNS_MTU: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PacketType {
    Data = 0,
    Announce = 1,
    LinkRequest = 2,
    Proof = 3,
    PathRequest = 4,
}

impl PacketType {
    fn from_u8(b: u8) -> Option<Self> {
        Some(match b {
            0 => PacketType::Data,
            1 => PacketType::Announce,
            2 => PacketType::LinkRequest,
            3 => PacketType::Proof,
            4 => PacketType::PathRequest,
            _ => return None,
        })
    }
}

/// One packet on the wire. Header: destination(16) ‖ type(1) ‖
/// context_flag(1) ‖ hops(1) ‖ payload length(2, BE) ‖ payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub destination: [u8; 16],
    pub packet_type: PacketType,
    pub context_flag: bool,
    pub hops: u8,
    pub data: Vec<u8>,
}

impl Packet {
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(21 + self.data.len());
        out.extend_from_slice(&self.destination);
        out.push(self.packet_type as u8);
        out.push(if self.context_flag { 1 } else { 0 });
        out.push(self.hops);
        out.extend_from_slice(&(self.data.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    pub fn parse(raw: &[u8]) -> Option<Packet> {
        if raw.len() < 21 {
            return None;
        }
        let mut destination = [0u8; 16];
        destination.copy_from_slice(&raw[..16]);
        let packet_type = PacketType::from_u8(raw[16])?;
        let context_flag = raw[17] != 0;
        let hops = raw[18];
        let len = u16::from_be_bytes([raw[19], raw[20]]) as usize;
        if raw.len() < 21 + len {
            return None;
        }
        Some(Packet {
            destination,
            packet_type,
            context_flag,
            hops,
            data: raw[21..21 + len].to_vec(),
        })
    }

    /// Dedup identity: hash of destination ‖ type ‖ payload
    /// (hop count excluded — a rebroadcast is the same packet).
    pub fn packet_hash(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(self.destination);
        h.update([self.packet_type as u8]);
        h.update(&self.data);
        h.finalize().into()
    }
}

/// A transport interface: anything that can carry raw packets.
/// Mirrors the RNS interface contract (send / receive / MTU /
/// bitrate) without inheriting its runtime.
pub trait Interface {
    fn send(&mut self, raw: &[u8]);
    /// Drain all immediately available raw packets.
    fn recv(&mut self) -> Vec<Vec<u8>>;
    fn mtu(&self) -> usize;
    fn bitrate(&self) -> Option<u64>;
}

/// UDP loopback interface: same-box organelle traffic.
pub struct LocalInterface {
    socket: UdpSocket,
    peer: std::net::SocketAddr,
    mtu: usize,
}

impl LocalInterface {
    pub fn bind(bind: &str, peer: &str, mtu: usize) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(bind)?;
        socket.set_nonblocking(true)?;
        Ok(LocalInterface {
            socket,
            peer: peer.parse().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::InvalidInput, e)
            })?,
            mtu,
        })
    }

    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.socket.local_addr()
    }
}

impl Interface for LocalInterface {
    fn send(&mut self, raw: &[u8]) {
        let _ = self.socket.send_to(raw, self.peer);
    }
    fn recv(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = [0u8; 65535];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, _)) => out.push(buf[..n].to_vec()),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        out
    }
    fn mtu(&self) -> usize {
        self.mtu
    }
    fn bitrate(&self) -> Option<u64> {
        None
    }
}

/// TCP interface to one peer, length-prefixed (u32 BE) frames.
pub struct TcpInterface {
    stream: TcpStream,
    buf: Vec<u8>,
    mtu: usize,
}

impl TcpInterface {
    pub fn connect(addr: &str, mtu: usize) -> std::io::Result<Self> {
        let stream = TcpStream::connect(addr)?;
        stream.set_nonblocking(true)?;
        Ok(TcpInterface {
            stream,
            buf: Vec::new(),
            mtu,
        })
    }

    pub fn accept(listener: &TcpListener, mtu: usize) -> std::io::Result<Self> {
        listener.set_nonblocking(false)?;
        let (stream, _) = listener.accept()?;
        stream.set_nonblocking(true)?;
        Ok(TcpInterface {
            stream,
            buf: Vec::new(),
            mtu,
        })
    }
}

impl Interface for TcpInterface {
    fn send(&mut self, raw: &[u8]) {
        let mut frame = Vec::with_capacity(4 + raw.len());
        frame.extend_from_slice(&(raw.len() as u32).to_be_bytes());
        frame.extend_from_slice(raw);
        let _ = self.stream.write_all(&frame);
    }
    fn recv(&mut self) -> Vec<Vec<u8>> {
        let mut chunk = [0u8; 65535];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        let mut out = Vec::new();
        loop {
            if self.buf.len() < 4 {
                break;
            }
            let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
            if self.buf.len() < 4 + len {
                break;
            }
            out.push(self.buf[4..4 + len].to_vec());
            self.buf.drain(..4 + len);
        }
        out
    }
    fn mtu(&self) -> usize {
        self.mtu
    }
    fn bitrate(&self) -> Option<u64> {
        None
    }
}

/// In-memory cross-connected pair (tests, embedding, hostile
/// wrappers all build on the same trait).
#[derive(Clone)]
pub struct MemoryInterface {
    inbox: std::rc::Rc<std::cell::RefCell<VecDeque<Vec<u8>>>>,
    outbox: std::rc::Rc<std::cell::RefCell<VecDeque<Vec<u8>>>>,
    mtu: usize,
}

impl MemoryInterface {
    pub fn pair(mtu: usize) -> (MemoryInterface, MemoryInterface) {
        let a2b = std::rc::Rc::new(std::cell::RefCell::new(VecDeque::new()));
        let b2a = std::rc::Rc::new(std::cell::RefCell::new(VecDeque::new()));
        (
            MemoryInterface {
                inbox: b2a.clone(),
                outbox: a2b.clone(),
                mtu,
            },
            MemoryInterface {
                inbox: a2b,
                outbox: b2a,
                mtu,
            },
        )
    }
}

impl Interface for MemoryInterface {
    fn send(&mut self, raw: &[u8]) {
        self.outbox.borrow_mut().push_back(raw.to_vec());
    }
    fn recv(&mut self) -> Vec<Vec<u8>> {
        self.inbox.borrow_mut().drain(..).collect()
    }
    fn mtu(&self) -> usize {
        self.mtu
    }
    fn bitrate(&self) -> Option<u64> {
        None
    }
}

/// Addressing backed by the `rns-core` dependency: destination
/// hashes computed by the Rust RNS implementation itself, so the
/// estate's addressing is shared code, not a private copy. (Its
/// results are cross-checked against Python RNS vectors in
/// comms-identity's test suite.)
pub struct RnsAddressing;

impl RnsAddressing {
    pub fn destination_hash(
        app_name: &str,
        aspects: &[&str],
        identity: &Identity,
    ) -> [u8; 16] {
        let ih = identity.hash();
        rns_core::destination::destination_hash(app_name, aspects, Some(&ih))
    }

    pub fn name_hash(app_name: &str, aspects: &[&str]) -> [u8; 10] {
        rns_core::destination::name_hash(app_name, aspects)
    }
}

/// Caller-supplied transport policy. No `Default`: retention and
/// rebroadcast behaviour are the caller's numbers.
#[derive(Debug, Clone)]
pub struct TransportConfig {
    /// How long a learned path is retained (RNS: 7 days).
    pub path_retention_ms: u64,
    /// Whether verified announces for other destinations are
    /// rebroadcast (transport-node behaviour).
    pub rebroadcast_announces: bool,
    /// Max hops an announce may claim before it is ignored.
    pub max_announce_hops: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct PathEntry {
    #[serde(serialize_with = "hexs")]
    pub destination: [u8; 16],
    pub interface_id: usize,
    pub hops: u8,
    pub learned_ms: u64,
    pub expires_ms: u64,
    #[serde(serialize_with = "hexs")]
    pub identity_public: [u8; 64],
    pub last_link_rtt_ms: Option<u64>,
}

fn hexs<S: serde::Serializer>(b: &[u8], s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(&hex::encode(b))
}

/// Route-health telemetry for one destination (RFC-013's
/// ReticulumLinkHealthMonitor surface).
#[derive(Debug, Clone, Serialize)]
pub struct RouteHealth {
    #[serde(serialize_with = "hexs")]
    pub destination: [u8; 16],
    pub interface_id: usize,
    pub hops: u8,
    pub last_announce_ms: u64,
    pub age_ms: u64,
    pub link_rtt_ms: Option<u64>,
}

/// The transport: interfaces + path table + announce handling.
pub struct Transport {
    config: TransportConfig,
    interfaces: Vec<Box<dyn Interface>>,
    paths: HashMap<[u8; 16], PathEntry>,
    seen: HashSet<[u8; 32]>,
    local: HashSet<[u8; 16]>,
    /// Full names for local + learned destinations, so announces
    /// can be verified (verification needs the name).
    names: HashMap<[u8; 16], String>,
}

impl Transport {
    pub fn new(config: TransportConfig) -> Self {
        Transport {
            config,
            interfaces: Vec::new(),
            paths: HashMap::new(),
            seen: HashSet::new(),
            local: HashSet::new(),
            names: HashMap::new(),
        }
    }

    pub fn add_interface(&mut self, iface: Box<dyn Interface>) -> usize {
        self.interfaces.push(iface);
        self.interfaces.len() - 1
    }

    pub fn interface_count(&self) -> usize {
        self.interfaces.len()
    }

    /// Register a destination as local (delivered to the caller,
    /// never forwarded) under its full name.
    pub fn register_local(&mut self, destination: [u8; 16], full_name: &str) {
        self.local.insert(destination);
        self.names.insert(destination, full_name.to_string());
    }

    /// Remember the full name of a remote destination so its
    /// announces can be verified when they arrive.
    pub fn register_name(&mut self, destination: [u8; 16], full_name: &str) {
        self.names.insert(destination, full_name.to_string());
    }

    /// Build and broadcast an announce for a local destination.
    pub fn announce(
        &mut self,
        identity: &Identity,
        full_name: &str,
        random_hash: [u8; 10],
        app_data: &[u8],
    ) {
        let ann = Announce::build(identity, full_name, random_hash, None, app_data);
        let pkt = Packet {
            destination: ann.destination_hash,
            packet_type: PacketType::Announce,
            context_flag: false,
            hops: 0,
            data: ann.to_bytes(),
        };
        self.broadcast(&pkt);
    }

    fn broadcast(&mut self, pkt: &Packet) {
        let raw = pkt.serialize();
        for iface in self.interfaces.iter_mut() {
            iface.send(&raw);
        }
    }

    /// Send a packet: direct interface if a path is known,
    /// broadcast otherwise (the path-request fallback shape).
    pub fn send(&mut self, pkt: &Packet) {
        if let Some(entry) = self.paths.get(&pkt.destination) {
            let id = entry.interface_id;
            if id < self.interfaces.len() {
                let raw = pkt.serialize();
                self.interfaces[id].send(&raw);
                return;
            }
        }
        if self.local.contains(&pkt.destination) {
            return; // Loopback delivery is poll()'s job via interfaces.
        }
        self.broadcast(pkt);
    }

    /// Record a measured link RTT for telemetry.
    pub fn note_link_rtt(&mut self, destination: &[u8; 16], rtt_ms: u64) {
        if let Some(e) = self.paths.get_mut(destination) {
            e.last_link_rtt_ms = Some(rtt_ms);
        }
    }

    /// Poll all interfaces once. Returns packets addressed to
    /// local destinations. Side effects: verified announces teach
    /// the path table (and are rebroadcast per config); packets
    /// for known remote paths are forwarded with hops + 1.
    pub fn poll(&mut self, now_ms: u64) -> Vec<Packet> {
        let mut delivered = Vec::new();
        for iface_id in 0..self.interfaces.len() {
            let raws = self.interfaces[iface_id].recv();
            for raw in raws {
                let Some(pkt) = Packet::parse(&raw) else {
                    continue;
                };
                let hash = pkt.packet_hash();
                if pkt.packet_type == PacketType::Announce {
                    if !self.seen.insert(hash) {
                        continue; // Duplicate announce: dedup, as RNS does.
                    }
                    self.handle_announce(&pkt, iface_id, now_ms);
                    if self.local.contains(&pkt.destination) {
                        delivered.push(pkt);
                    }
                    continue;
                }
                if self.local.contains(&pkt.destination) {
                    delivered.push(pkt);
                    continue;
                }
                // Forward toward a known path.
                if let Some(entry) = self.paths.get(&pkt.destination) {
                    let out_id = entry.interface_id;
                    if out_id != iface_id && out_id < self.interfaces.len() {
                        let mut fwd = pkt.clone();
                        fwd.hops = fwd.hops.saturating_add(1);
                        let raw = fwd.serialize();
                        self.interfaces[out_id].send(&raw);
                    }
                }
            }
        }
        delivered
    }

    fn handle_announce(&mut self, pkt: &Packet, iface_id: usize, now_ms: u64) {
        if pkt.hops > self.config.max_announce_hops {
            return;
        }
        let Some(name) = self.names.get(&pkt.destination).cloned() else {
            return; // Cannot verify an announce for an unknown name.
        };
        let Ok(ann) = Announce::parse(pkt.destination, &pkt.data, pkt.context_flag) else {
            return;
        };
        if ann.verify(&name).is_err() {
            return; // Unverified announces teach nothing.
        }
        self.paths.insert(
            pkt.destination,
            PathEntry {
                destination: pkt.destination,
                interface_id: iface_id,
                hops: pkt.hops,
                learned_ms: now_ms,
                expires_ms: now_ms.saturating_add(self.config.path_retention_ms),
                identity_public: ann.public_key,
                last_link_rtt_ms: None,
            },
        );
        if self.config.rebroadcast_announces && !self.local.contains(&pkt.destination) {
            let mut fwd = pkt.clone();
            fwd.hops = fwd.hops.saturating_add(1);
            let raw = fwd.serialize();
            for (i, iface) in self.interfaces.iter_mut().enumerate() {
                if i != iface_id {
                    iface.send(&raw);
                }
            }
        }
    }

    pub fn path(&self, destination: &[u8; 16]) -> Option<&PathEntry> {
        self.paths.get(destination)
    }

    /// Telemetry for every unexpired learned path.
    pub fn telemetry(&self, now_ms: u64) -> Vec<RouteHealth> {
        self.paths
            .values()
            .filter(|e| e.expires_ms > now_ms)
            .map(|e| RouteHealth {
                destination: e.destination,
                interface_id: e.interface_id,
                hops: e.hops,
                last_announce_ms: e.learned_ms,
                age_ms: now_ms.saturating_sub(e.learned_ms),
                link_rtt_ms: e.last_link_rtt_ms,
            })
            .collect()
    }

    /// Drop expired paths (caller-driven; retention is config).
    pub fn sweep_expired(&mut self, now_ms: u64) {
        self.paths.retain(|_, e| e.expires_ms > now_ms);
    }
}

/// Small sleep helper for poll loops in binaries/tests.
pub fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> TransportConfig {
        TransportConfig {
            path_retention_ms: 60_000,
            rebroadcast_announces: false,
            max_announce_hops: 128,
        }
    }

    #[test]
    fn announce_teaches_path_and_data_follows_it() {
        let (a, b) = MemoryInterface::pair(500);
        let mut ta = Transport::new(cfg());
        let mut tb = Transport::new(cfg());
        let ia = ta.add_interface(Box::new(a));
        tb.add_interface(Box::new(b));
        let _ = ia;

        let id_b = Identity::generate().unwrap();
        let dest_b = id_b.destination("lucidota", &["observer"]);
        tb.register_local(dest_b, "lucidota.observer");
        ta.register_name(dest_b, "lucidota.observer");

        tb.announce(&id_b, "lucidota.observer", [3u8; 10], b"obs");
        let got = ta.poll(1_000);
        assert_eq!(got.len(), 0); // Remote announce: learned, not delivered.
        let entry = ta.path(&dest_b).expect("path learned");
        assert_eq!(entry.identity_public, id_b.public_bytes());

        // Data from A reaches B over the pair.
        let pkt = Packet {
            destination: dest_b,
            packet_type: PacketType::Data,
            context_flag: false,
            hops: 0,
            data: b"hello".to_vec(),
        };
        ta.send(&pkt);
        let delivered = tb.poll(1_001);
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].data, b"hello");

        // Telemetry reports the path.
        let health = ta.telemetry(2_000);
        assert_eq!(health.len(), 1);
        assert_eq!(health[0].destination, dest_b);
    }

    #[test]
    fn unverified_announce_teaches_nothing() {
        let (a, b) = MemoryInterface::pair(500);
        let mut ta = Transport::new(cfg());
        let mut tb = Transport::new(cfg());
        ta.add_interface(Box::new(a));
        tb.add_interface(Box::new(b));
        let id_b = Identity::generate().unwrap();
        let dest_b = id_b.destination("lucidota", &["observer"]);
        ta.register_name(dest_b, "lucidota.observer");
        // Forge an announce with a corrupted signature.
        let mut ann = Announce::build(&id_b, "lucidota.observer", [4u8; 10], None, &[]);
        ann.signature[0] ^= 1;
        let pkt = Packet {
            destination: dest_b,
            packet_type: PacketType::Announce,
            context_flag: false,
            hops: 0,
            data: ann.to_bytes(),
        };
        tb.send(&pkt);
        let _ = ta.poll(1_000);
        assert!(ta.path(&dest_b).is_none());
    }

    #[test]
    fn rns_addressing_matches_profile() {
        let id = Identity::generate().unwrap();
        let via_rns = RnsAddressing::destination_hash("lucidota", &["mneme", "fast"], &id);
        let via_profile = id.destination("lucidota", &["mneme", "fast"]);
        assert_eq!(via_rns, via_profile);
        assert_eq!(
            RnsAddressing::name_hash("lucidota", &["mneme", "fast"]),
            comms_identity::name_hash("lucidota.mneme.fast")
        );
    }
}
