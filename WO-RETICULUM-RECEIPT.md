# WO-RETICULUM receipt — the Reticulum comms layer

Built per RETICULUM-FINDINGS.md §4. Five new crates in the memory-system workspace; full workspace `cargo test -j 1`: **156 passed, 0 failed** (incl. the workspace source-mutation guard).

## Crates

- `comms-identity` — X25519+Ed25519 identity, destination/name hashes, announce build/parse/verify in the RNS 1.6.1 wire shape, ratchet rotation, explicit key persistence.
- `comms-transport` — `Interface` trait (LocalInterface UDP loopback, TcpInterface, MemoryInterface pair), packet wire shape, path table learned from verified announces only, route-health telemetry, path-request fallback = broadcast. Addressing backed by the **`rns-core` 0.10 dependency** (not vendored; compiles on this box, cross-checked below).
- `comms-link` — 3-packet proof-verified handshake (ephemeral forward secrecy, HKDF-SHA256 → ChaCha20-Poly1305), keepalive/stale, **no auto-reconnect** (typed teardown events), Channel (sequenced, in-order, windowed, bounded retries → teardown), Resource (chunked, checksummed, fail-closed).
- `comms-lane` — lane classes as caller-supplied data only (priority, max_in_flight, token-bucket pacing, batch window, jitter, promote_after aging, retry policy); classification rules as data (trust / deadline / receipt-state / tier / verdict); per-lane destinations `lucidota.<organelle>.lane_<class>`; append-only store-and-forward (delivered items superseded by delivery records — nothing deleted). Zack's Mar-2026 table ships as `crates/comms-lane/presets/zack-2026-03.json`, labelled with which numbers are his (priorities, 750/500, 24h/72h, retry +2/max 3, verdict routing) and which are operational filler.
- `comms-receipt-bridge` — comms events (sent/delivered/torn-down/promoted/requeued/discarded/link/announce) into `lucidota-receipt/1` envelopes via mneme-spine's receipt construction. No second envelope. Chain verified on open, fail-closed.

## Tests — 23 new, all green

- comms-identity 6/6 — **acceptance 1**: identity hash, destination hashes, announce signature, and full announce wire bytes reproduce the Python RNS 1.6.1 vectors byte-exactly (fixed key 0x01..0x40, names `lucidota.mneme.fast`, `lucidota.observer.lane_slow`); X25519 agreement matches Python; rns-core agrees on all hashes.
- comms-transport 3/3 — announce teaches path, data follows it, forged announce teaches nothing, rns-core addressing = profile addressing.
- comms-link 5/5 — forged proof rejected (teardown BadProof); **acceptance 2**: Channel delivers 20/20 strictly in order, no duplicates, over a hostile interface (drop every 7th, duplicate every 5th, batch-reversed); retries exhausted → teardown, never a stall; stale → teardown; **acceptance 3**: Resource 1,000 B intact, and with part 2 permanently lost it concludes FAILED with zero partial bytes delivered.
- comms-lane 7/7 — **acceptance 4**: 50 saturated shadow items do not delay the fast item (first batch); **acceptance 5**: token bucket bounds bursts (2, then 0, then 1 after 1 s refill) and a slow item under a continuous fast burst is served by promotion at the config interval (Promoted event emitted); retry deprioritises by the config step, discards past max — retained, never deleted; **acceptance 6**: no-policy grep over `comms-lane/src` passes (no thresholds, no lane names), and the Zack preset reproduces his `_auto_lane` + TrustScorer decisions on a 13-case table; **acceptance 7**: store-and-forward survives restart (delivered stays delivered via superseding log record, queue log intact, receipt chain verifies across reopen).
- comms-receipt-bridge 1/1 — chain appends + verifies across reopen; wrong key fails closed.
- **Acceptance 8**: full workspace green incl. guard (one guard hit during the build — a `Vec::truncate` token in comms-link's HKDF — was removed, not argued with).

## Dogfood (required) — passed

mneme-boot ↔ the read-only observer, two threads, real handshake (request/proof/RTT), boot request classified + dispatched + receipted through the fast lane's store-and-forward, carried over the Channel, answered with mneme-observer's real `observe_spine_store` report over a real spine store (chain of 2 envelopes, ok=true), delivery receipted. Transcript:

```
DOGFOOD TRANSCRIPT: dest=lucidota.observer.lane_fast link=547d82d657a9704c56f7b2f1193868a5 lane=fast report_ok=true chain_envelopes=2 receipts=2
```

Transport note: the dogfood runs over TcpInterface on loopback because this sandbox refuses UDP sends (`sendto` → EPERM, proven with a raw Python probe 2026-11-23). LocalInterface (UDP) is implemented and compiles; it is not exercisable on this box.

## NOT built — stated plainly

- **Public mesh** — no transport nodes, no cross-machine routing, no RNS network participation. `RnsInterface` is the addressing binding over rns-core only; the full step-0 interop run (Rust engine ↔ Python RNS peer, announce→path→link→Channel→Resource both directions) and the rns-net engine integration are **not done**.
- **LXMF** — not built (no store-and-forward mailbox protocol, no propagation nodes). RFC-013's `MeshStoreAndForwardQueue` exists only as comms-lane's local append-only queue.
- Stamps / proof-of-work costs — not implemented (caller knob exists in the protocol; no organelle here mints or enforces stamps).
- Link identification inside the encrypted link (initiator anonymity is the default and only mode).
- License question (findings §3/§5.7) still Zack's: rns-core is used as a crates.io dependency only, nothing vendored; rsReticulum not used.
