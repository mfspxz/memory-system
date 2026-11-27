# RETICULUM FINDINGS — comms layer for organelles

Research date: 2026-11-23. Search order followed: (1) hypertimeline + ledger + idea register, (2) Google Drive (inventory name search over 96,825 rows + live fullText), (3) workspace, (4) web. Conflicts are flagged, not smoothed.

---

## 1. What Zack already wrote

### 1.1 The lane system — his code (March 2026, Drive)

`gift_wrap/pipeline/priority_queue.py` + `gift_wrap/pipeline/lane_router.py`, the federation task dispatch of the March-2026 Lucidota codebase. In Drive as loose files (uploaded 2026-03-18, modified 2026-03-14):

- `lane_router.py` — Drive id `1TKva7L1q75XdVcvialu7cXfZ-nzmERRx`
- `priority_queue.py` — Drive id `1NhNlz6odYigDGzVb8Zi5q-gufNHA6lkE`
- Same code also inside `lucidota-source.zip`, Drive id `1I7qwtWesT2E_gYKwerJWMic_eeW8y3bS`

His lane table (`Lane` IntEnum, lower = higher priority):

| Lane | Value | His definition |
|---|---|---|
| EMERGENCY | 0 | canary hit, severance, filing deadline < 24h |
| FASTLANE | 1 | trusted nodes, active case ops |
| PRIORITY | 2 | above-average trust, time-sensitive but not critical |
| NORMAL | 3 | default lane |
| SLOWLANE | 5 | unverified nodes, background tasks |
| BACKGROUND | 7 | bulk import, routine maintenance |
| SHADOW | 9 | QUARANTINE/CONFIRMED nodes — processed separately, with artificial delay |

His assignment rule (`_auto_lane(trust_score, deadline_ts)`): deadline < 24h → EMERGENCY; trust ≥ 0.75 and deadline < 72h → FASTLANE; trust ≥ 0.75 → NORMAL; trust ≥ 0.50 → SLOWLANE; below → BACKGROUND. Constants in his code: `FASTLANE_TRUST_THRESHOLD = 0.75`, `SLOWLANE_TRUST_THRESHOLD = 0.50`.

His router (`LaneRouter`): TrustScorer verdict decides before the queue — CLEAN → auto-lane; WATCH → SlowLane with extra logging; QUARANTINE / CONFIRMED → shadow queue + poisoned (degraded) response. A deadline registry can promote a task type to EMERGENCY. Failed items requeue deprioritized (+2 priority steps), max 3 retries, then discarded. Sort key is (priority, enqueue_time) — FIFO inside a lane.

### 1.2 The lane semantics — his thesis (Oct 2026, workspace)

`~/workspace/pouw-mesh/THESIS.md` (author Zachary Cameron, scribed 2026-10-09; ledger seq 2174, 3977):

- **fast lane** — `claimed` receipts gossip across the mesh in seconds. Provisional, cheap. "Fast lane settles *claims*."
- **slow lane** — `established` receipts: terminal observations with intact chain linkage, anchored as durable verified evidence. "Slow lane settles *truth*."
- **governance** — `authorized` receipts: a sealing authority endorses. "Governance settles *standing*."
- Three tiers over the same lanes: LOCAL (nothing leaves) / FEDERATED (roots shared with named peers) / MESH (open). Tier is a property of a relationship, not a node.

So "lane" in Zack's writing is two things at once: a **priority class for work** (§1.1) and a **settlement speed for receipts** (§1.2). Both are his; the build spec keeps both mappings.

### 1.3 Reticulum as Lucidota transport — his RFCs (March 2026, Drive)

- **RFC-LUCIDOTA-013 — Reticulum Native Support.** Drive ids `1q5jGxd9adW4GrXwfGwsogJhT5DcmoxiX` and `1lKGgMWiuaQxHtzH55tgtzTGUHwK7acZ_` (two copies, 2,902 B, content dated 2026-03-14). Status in the RFC: "Core network requirement." Reticulum sits *beneath* the Hydra Mesh wire layer as a first-class substrate, not a plugin. Required components named by him: `ReticulumTransportAdapter`, `LXMFMessageBridge`, `PeerIdentityMapper`, `ReticulumLinkHealthMonitor`, `MeshStoreAndForwardQueue`. Transport contract: peer discovery, identity-bound messaging, signed payload carriage, delayed/queued delivery, route health telemetry, privacy tier tagging. Offline-first rules: local-first writes, deferred sync, bounded replay windows, conflict-aware merges, attestation queue persistence. Large payloads are replaced where possible by summaries, fingerprints, claim deltas, evidence hashes, retrieval pointers.
- **RFC-LUCIDOTA-009 — Hydra Mesh Wire Protocol** (the layer above Reticulum): signed JSON envelope (`message_id`, `message_type`, `sender_node_id`, `sender_pubkey`, `ttl_seconds`, detached signature); message types incl. `signal.publish`, `claim.summary`, `attestation.publish`, `task.assist.request/response`, `mesh.heartbeat`, `mesh.peer.introduce`; per-peer trust scores (identity, historical precision, response reliability, consensus alignment) deciding auto-test / queue-for-review / discard.
- Both RFCs ship inside **`lucidota_native_reticulum_bundle.zip`** — Drive ids `1sFw_uX_krrSM6lhag-hdiIzwVRV7ZxH8`, `1du8G9gZjoyAn7ytQKziVObONh-pgMpna` (12,825 B).
- **LUCIDOTA_MASTER_BLUEPRINT.md**, Blueprint 8 — Drive ids `1BWRVFOyvQUsXQc9I3EwywXYMAaNWgf37`, `1ZmgOwqfJmWYiXzm7qRDrxuCeCtWQAA8M`. Status line for Reticulum Transport: **"NOT YET BUILT — Architecture specified, no implementation."** Three run modes: internet-connected / degraded hybrid / Reticulum-preferred mesh.

### 1.4 Reticulum already touched in the estate (workspace)

- `~/workspace/reticulum-research/` — the 2026-11-20 research wave: `RNS-FACTS.md` (33,379 B, primary-source fact base on RNS 1.6.1), `COMPONENTS.md`, `LUCIDOTA-MAP.md`, `PASTE-2026-11-20.md`, a full `Reticulum-master/` checkout, and the signed 24-page paper (PDF at `~/workspace/your_files/reticulum-transport-routing-2026-11-20.pdf`; ledger seq 15706/15709).
- `scripts/matrix_reticulum_gateway.py` in diogenes (`~/workspace/remote-repos/diogenes/`, copies in remote-migrations and full-take): a Matrix → Reticulum → Postgres gateway bootstrap. Its RNS addressing convention: app name `lucidota`, aspect `lane_<lane_id>` (e.g. `lane_indy_reads_runtime`), `RETICULUM_MTU = 471`. Live transport was blocked when written: RNS not installed in that shell.
- `pt-reticulum` crate in the PALANTOUR repomix (ledger seq 268; span at `~/workspace/palantour-read/map-verification/lanes/crates/spans/pt-reticulum.txt`): Zack's own Rust — but it is a **Kademlia DHT** (XOR distance, k-buckets, FIND_NODE/STORE) for the "QuePaxa mesh," **not** the Reticulum Network Stack protocol. Name collision, flagged in §5.
- Idea register: no reticulum/lane entry exists (checked 2026-11-23). The receipt-envelope entry (`receipt-envelope-v1`) fixes the rule the comms layer inherits: ternary schemas bespoke, transport envelope fixed and boring, no second envelope.

### 1.5 "Golden child" — what the record actually holds

Drive name search and fullText, hypertimeline, and workspace were all searched. Findings:

- The only documented use of the exact phrase is about a spec, not a lane: "SOPHIA SPEC IS THE GOLDEN CHILD" (chat, 2026-04-30; hypertimeline source `2026-04-30_Elevating_specs_to_match_Sophia_standard__dffc754b.md`) — i.e. *the favored one*.
- No lane, queue, or protocol named "golden child" exists anywhere in Drive, the hypertimeline, or the workspace.
- Zack's 2026-11-23 order (ledger seq 17517) pairs it with smoothing: "slow lane / fast lane / golden child smoothing for anything." The build spec therefore treats the golden-child lane as a caller-named lane class whose distinguishing supplied parameters are the smoothing ones (pacing, batching, promotion) — and flags the term as **underdetermined by his prior writing** (§5).

---

## 2. What the real Reticulum protocol does — parts worth translating

All facts from `~/workspace/reticulum-research/RNS-FACTS.md` (verified against RNS 1.6.1 source + manual, file:line cited there).

**Worth translating (the profile):**

- **Identity** — one keyset per entity: X25519 (encryption) + Ed25519 (signing). Identity hash = SHA-256 truncated to 128 bits. An identity is any verifiable entity — person, program, sensor. Fits organelles directly: every organelle already is a verifiable entity.
- **Destination addressing** — address = 16-byte truncated SHA-256 of (name hash + identity hash); name is dotted `app_name.aspect1.aspect2`. Anyone can reuse a name; the key makes the address unique. This is the addressing scheme to translate: `lucidota.<organelle>.<lane>` matches Zack's own gateway convention (§1.4).
- **Announces** — signed broadcasts carrying destination hash, public key, name hash, optional ratchet key, optional app_data. Forwarded by transport nodes with dedup, hop count (max 128), randomised rebroadcast delay, announce bandwidth capped at 2% of interface bandwidth. Path tables are learned from announces; unknown paths trigger a throttled **path request** broadcast. No node ever holds a full route — each knows only the next hop.
- **Links** — 3-packet handshake (request / proof / RTT, 297 bytes total). Fresh ephemeral X25519 + Ed25519 per link → forward secrecy by construction; the proof is an Ed25519 signature by the destination's long-term key, which is what authenticates the peer. The initiator stays anonymous unless it chooses to identify inside the encrypted link. Keepalive adapts to measured RTT; stale links tear down; **no auto-reconnect** — re-establishment is the application's job.
- **Ratchets** — rotating ephemeral keys published in announces give forward secrecy even for single link-less packets.
- **Channel** — the opt-in ordered layer on a link: 16-bit sequence numbers, receiver delivers only the contiguous run, sliding window (2–48 by RTT class), 5 retries then the link is torn down. **Resource** — sequenced, checksummed bulk transfer over a link (windowed, 16 retries/part, fails closed, never delivers partial data silently).
- **Stamps** — proof-of-work attached to link/path requests, cost announced by the destination; generation on, enforcement off by default in 1.6.1. A caller-supplied anti-spam cost knob, in-protocol.
- **Interfaces** — the transport runs over anything half-duplex ≥ 5 bit/s with MTU 500: TCP, UDP, serial, LoRa (RNode), KISS/AX.25, I2P, local. MTU is fixed network-wide (default 500); there is no packet-layer fragmentation — bulk moves up to Resource.

**Not there — must be built above the transport, not expected from it:**

- **No priority, no QoS, no lanes.** RNS traffic is "completely priority-agnostic… first-come, first-serve" (manual, via RNS-FACTS §5). Zack's lanes cannot come from Reticulum; they are a scheduling layer at the sender, expressed on the wire as separate destinations (§3).
- **No ordering on raw link packets** — no sequence numbers, no retransmission; a lost raw packet is silently lost. Ordering exists only in Channel/Resource. (The Nov-20 paste's claim of native strict ordering on raw links is FALSE — paper verdict, ledger 15706.)
- **No PubSub, no store-and-forward mailbox** in the core stack. RFC-013's `MeshStoreAndForwardQueue` is ours to build.
- **No congestion control** beyond fixed windows.

---

## 3. Rust state of the art (web, checked 2026-11-23)

Three independent Rust implementations exist. Zack does not need to port RNS from Python.

| Implementation | State | License | Notes |
|---|---|---|---|
| **rns-rs** (lelloman) | Active; crates.io releases through Oct 2026 (`rns-cli` 0.7.1, 2026-10-23) | Custom license (per lib.rs listing) | Faithful port tracking upstream commit-by-commit; Python-generated conformance vectors + live Python/Rust interop tests (project claims 900+). Crates: `rns-crypto` + `rns-core` are `no_std`; `rns-net` (TCP/UDP/Serial/KISS/AX.25/RNode/Backbone/Auto/I2P + Direct Link NAT hole-punching, an extension not in Python RNS); `rns-server`, `rns-cli`, `rns-git`, WASM/native hook system. Baseline pinned to Python 1.5.6 in current docs while upstream is at 1.6.x. |
| **rsReticulum** (Ratspeak) | Release 1.5.0, follows Python Reticulum 1.6.0 | Reticulum License | Full tool suite (`rnsd-rs`, `rnpath-rs`, `rnid-rs`, `rnprobe-rs`, `rncp-rs`, `rnsh-rs`…); embeddable via `rns_runtime` crate family. Project calls itself experimental: wire compatibility ≠ full API parity. |
| **LXMF-rs / reticulum-rs** (Coyote fork: `coyote-rns-transport`) | Release train v0.12.0, RNS 1.5.4-dev features on a 1.5.2-pinned tested base | Eclipse Public License 2.0 | The only one that also implements **LXMF** (the messaging layer RFC-013 names: `LXMFMessageBridge`) in Rust, with published Rust/Python interop scenarios. |

**License flag (open since 2026-11-20, ledger 15709):** the Reticulum License (carried by rsReticulum, and by the protocol's reference implementation) contains a clause forbidding use that contributes to AI/ML training datasets; whether agent-lane use trips it is **Zack's decision, still open**. rns-rs's custom license and LXMF-rs's EPL-2.0 need the same one-time read before any is vendored. No implementation is adopted by this spec until that read happens; the spec's own crates (§4) depend only on the *profile* (wire shapes), which keeps the choice reversible.

**Interop claims are the projects' own.** None of the three has been run on this box. First build step is a conformance spike, not adoption (§4, step 0).

---

## 4. Build spec — the organelle set

All Rust. New crates in the memory-system workspace, following the estate organelle pattern (caller-supplied config, no `Default`, no baked policy — the org-029 / WO-A01 discipline). Working names below are descriptive, not doctrine.

**Step 0 — conformance spike (before any crate):** build rns-rs `rns-core` and rsReticulum from source on this box; run each against the local Python RNS 1.6.1 checkout (`~/workspace/reticulum-research/Reticulum-master/`) over a TCP interface: announce → path → link → Channel message → Resource transfer, both directions. Record which passes. This decides the transport dependency; everything above it is ours either way.

### Crates

1. **`comms-identity`** — Identity (X25519 + Ed25519), destination hash derivation from `app_name + aspects + identity`, announce build/sign/verify, ratchet key rotation. Interfaces: `Identity::generate/load`, `destination(app, aspects) -> DestinationHash`, `sign(bytes)`, `verify(peer, bytes, sig)`. Identity persistence is explicit (`to_file`/`from_file`) — RNS does not persist identities automatically, and an organelle that restarts with a fresh identity is unreachable at its old address (RNS-FACTS §3).
2. **`comms-transport`** — a Rust `Interface` trait (`send(packet)`, `recv()`, `mtu()`, `bitrate()`) with implementations: `LocalInterface` (Unix socket / loopback UDP — same-box organelle traffic), `TcpInterface`, and `RnsInterface` (backed by whichever Rust RNS passes step 0 — cross-machine / degraded links). Holds the path table and announce cache (learned from announces, path-request fallback, 7-day path retention as caller config). Exposes route health telemetry (RFC-013's `ReticulumLinkHealthMonitor`): per-destination next hop, hop count, last announce, link RTT.
3. **`comms-link`** — link handshake (3-packet, proof-verified), keepalive/stale handling, **Channel** (sequenced, in-order, windowed, bounded retries, teardown on exhaustion) and **Resource** (chunked bulk, checksummed, fail-closed). No auto-reconnect: teardown emits a typed event; re-establishment is the caller's decision (fail-fast-forward, never a silent stall).
4. **`comms-lane`** — the lane layer, and the actual translation of Zack's concept. A **lane class is caller-supplied data**, never code:

```rust
struct LaneClass {
    name: String,              // caller's word: "fast", "slow", "golden child", anything
    priority: i64,             // sort weight; lower serves first (Zack's Mar-2026 table is one config)
    max_in_flight: u64,
    rate: Option<TokenBucket>, // pacing — the smoothing knob
    batch_window_ms: Option<u64>, // smoothing: coalesce small sends
    jitter_ms: Option<u64>,    // smoothing: de-synchronise retries / shadow delay
    promote_after_ms: Option<u64>, // aging: a waiting item is promoted so slow traffic never starves
    retry: RetryPolicy,        // max retries + deprioritisation step (his code: +2, max 3)
}
```

   Classification inputs are also caller-supplied per message: trust score, deadline, receipt state (`claimed` / `established` / `authorized`), privacy tier (LOCAL / FEDERATED / MESH). The crate ships **no thresholds and no lane names**. Zack's March-2026 table (EMERGENCY 0 … SHADOW 9, thresholds 0.75 / 0.50, <24h → EMERGENCY) ships as a *config file the caller may load*, byte-faithful to `priority_queue.py`, clearly labelled as his preset — data, not code.
   On the wire, each lane class maps to its own destination aspect — `lucidota.<organelle>.<lane-class>` — following Zack's gateway convention (`lucidota`, `lane_<id>`, §1.4). Lane separation is therefore per-destination encrypted and independently announced; a shadow-class destination can be paced/delayed without touching the fast class's link.
   Store-and-forward (RFC-013's `MeshStoreAndForwardQueue`): outbound messages for unreachable destinations persist in an append-only queue inside the memory system's own store, replayed in bounded windows on path discovery. Nothing in this crate deletes: delivered entries are superseded by a delivery receipt, per the standing no-delete boundary.
5. **`comms-receipt-bridge`** — every send, delivery, teardown, and promotion emits a `lucidota-receipt/1` envelope into the caller's chain (no second envelope — idea register rule). Receipt-state routing per THESIS §1.2 is a caller policy expressed through `comms-lane` config: `claimed` → fast class gossip, `established` → slow class anchor, `authorized` → governance class.

### Dogfood target

The memory system eats it first: **mneme-boot ↔ the memory-system observer** exchange boot bundles and recall traffic over `comms-link` Channel on `LocalInterface` — two processes, real handshakes, receipt per message. Second stage: the same exchange over `TcpInterface` between two nodes, then over `RnsInterface` against a Python RNS peer (the step-0 survivor's network). The observer is the right first peer: it already reads everything and sends nothing back but reports, so lane behaviour is measurable against real memory traffic, not a synthetic chat.

### Acceptance tests

1. **Interop vectors** — announce signature + destination hash for a fixed identity/name reproduce the Python RNS 1.6.1 values byte-exactly (vectors generated from the local checkout).
2. **Channel ordering under a hostile interface** — a test interface that shuffles, duplicates, and drops packets: Channel delivers strictly in order or tears down; it never delivers out of order and never delivers a duplicate.
3. **Resource fail-closed** — a transfer with a permanently lost part concludes FAILED; zero partial bytes reach the application.
4. **Lane isolation** — shadow-class traffic saturated: fast-class message latency stays within the bound set by its LaneClass config.
5. **Smoothing / anti-starvation** — a bulk slow-class burst does not starve the fast class (pacing), and a slow-class item past `promote_after_ms` is promoted and delivered (aging). Both bounds come from the test's own config, not from crate constants.
6. **No-policy grep test** — `comms-lane/src` contains no threshold constants and no lane names (same grep-provable pattern as the WO-A01 gate's zero-policy test). Loading Zack's Mar-2026 preset config reproduces his `_auto_lane` decisions on a fixed case table derived from `priority_queue.py`.
7. **Restart persistence** — store-and-forward queue survives process restart; queued messages deliver on re-announce; delivered entries carry delivery receipts; nothing is deleted.
8. **Boundary** — the workspace guard still passes: comms crates write only inside the memory system's own store; ledger / hypertimeline / evidence are read-only inputs, never targets.

---

## 5. Conflicts — flagged, not smoothed

1. **Nov-20 paper vs Nov-23 order.** The signed 2026-11-20 paper's verdict was ADAPT: take RNS's ideas (crypto-identity model, Channel semantics), **reject RNS as Lucidota's service transport**, bound any RNS work to a spike (ledger 15709). Zack's 2026-11-23 order makes the Reticulum layer "the real connection and blending layer for comms between organelles" (ledger 17517). The order is newer and governs this spec; the paper's *technical* findings (no ordering on raw links, no PubSub, no QoS) are not contradicted by the order and are load-bearing in §2/§4. The paper's *scope* verdict is superseded for organelle comms; it was written about service transport generally.
2. **"Golden child" has no prior definition as a lane.** §1.5. The spec treats it as a caller-named class with smoothing parameters because Zack's order pairs the words; his archive does not. If he meant something specific, the config absorbs it without a code change — that is why lane classes are data.
3. **Two lane meanings.** Priority-of-work (Mar-2026 code) vs settlement-speed-of-receipts (Oct-2026 thesis). The spec keeps both (classification inputs include both trust/deadline and receipt state) rather than picking one.
4. **Hardcoded thresholds vs no-hardcoded-policy doctrine.** Zack's code hardcodes 0.75 / 0.50 / 24h / 72h. The standing policy doctrine (Nov 21: every policy value is a caller-supplied knob, no presets in code) conflicts with porting them as constants. Resolution used here: his numbers ship as a loadable config preset, verbatim; the crate contains none of them.
5. **`pt-reticulum` is not Reticulum.** Zack's PALANTOUR crate of that name is a Kademlia DHT. Any future "use pt-reticulum" instruction is ambiguous until he says which one he means.
6. **RNS itself has no lanes.** Anyone expecting the protocol to provide fast/slow behaviour will not find it; lanes are sender-side scheduling + per-lane destinations (§2). The pasted plan's "Rust rewrite of Reticulum's routing logic as the nervous system" is buildable — as `comms-transport` + `comms-lane` — but the lane behaviour is Lucidota's layer, not Reticulum's.
7. **License.** Reticulum License AI-clause question (§3) is open and is Zack's call; it gates vendoring rsReticulum and any use of the reference implementation beyond reading. It does not gate rns-rs / LXMF-rs until their licenses get the same read.
8. **RFC-013 vs the memory-system boundary.** RFC-013 (Mar 2026) predates the Nov-23 no-delete order; its "bounded replay windows" and queue language must be read under the current boundary (supersede-by-receipt, never delete), as §4.4 does.

---

## Coverage statement

Searched: ledger (full grep: reticulum, lane terms — 7 reticulum hits, all read); idea register (no reticulum/lane entry); hypertimeline FTS (`state-2026-11-18.sqlite`: reticulum 20 sources, "golden child" 1, "slow lane" 14, "fast lane" 19 — lane hits reconciled to the gift_wrap code and the OSINT corpus, which uses the words about roads, not queues); Drive inventory name field (96,825 rows: exact + fuzzy reticulum = 4 files; token searches golden child / slow lane / fast lane = 0 name hits); Drive live fullText (reticulum, golden child, slow lane, fast lane, lane smoothing, mesh comms — reticulum set fully reconciled to RFC-013 + bundle + blueprint; phrase sets reconciled above); workspace (`reticulum-research/` read, diogenes gateway, pt-reticulum span, pouw-mesh thesis + crate); web (Rust implementations only — RNS protocol facts were taken from the local primary-source fact base, not re-derived). Not searched: the contents of large Drive archives beyond `lucidota_native_reticulum_bundle.zip` (opened, 7 files, all read) — `lucidota-source.zip` was reconciled by name and by its fullText lane hits to the same gift_wrap code, not extracted in full.
