# WO-FIX-2 — Receipt-Chain Head Witness (M17 attack #12: tail truncation)

**Status: DONE — attack #12 verdict moves PARTIAL → HELD (with one named residual, below).**

## Problem (M17 #12, ledger seq 17539)

The `lucidota-receipt/1` hash chain proves any of its own prefixes: drop the
LAST receipt from `receipts.jsonl` and the shorter chain still verifies
cleanly, the store still opens, and the graph state the dropped receipt
recorded (in the repro: a supersession) keeps resolving — recorded history
silently rewritten. The M17 report named the missing piece exactly:
"detection requires an external head or count commitment, which nothing in
the system currently keeps."

## Design

**A chain-head witness: a signed commitment to (height, head seal), kept
outside the chain it witnesses.**

- Every receipt append in `mneme-spine` now also appends a **witness
  envelope** committing to the chain's new height and head seal.
- The witness is an ordinary `lucidota-receipt/1` envelope — same shape,
  same authority key, same sig/seal construction; its payload is
  `{kind: "chain_head_witness", chain_height, head_seal, chain_file}`.
  **No second envelope was invented** — the witness is data in the
  existing envelope shape, exactly as `raw_stored` / `assertion_filed`
  are payload kinds in the chain.
- Witness envelopes live in their **own append-only file**,
  `head-witness.jsonl`, beside `receipts.jsonl`, and chain among
  themselves via `prev_hash`. Placement justification: a commitment
  inside the receipt chain would be dropped by the same tail truncation
  it exists to detect; a spine-level record in a separate file is the
  minimal external position, and the witness chain's own linkage makes
  witness tampering independently detectable.
- Write order inside one transition: receipt line + `sync_data` first,
  witness line + `sync_data` second. A crash between the two leaves the
  chain **ahead** of its witness — the benign direction. `Spine::open`
  detects that state and appends a catch-up witness for the current
  head (timestamped with the head receipt's own `ts`; the store never
  reads a clock). A pre-FIX-2 store with no witness file gains its
  first witness on first open under the new code.
- Verification (`receipt::verify_against_witness`): the receipt chain
  must verify; the witness chain must verify; witnessed heights must
  never decrease; then the receipt chain must reach at least the
  witnessed height and carry the witnessed seal at that height.
  - Chain **shorter** than witnessed height → error naming it:
    `chain tail truncation: the head witness commits to height H
    (head seal …) but the chain holds only N envelope(s) — K
    receipt(s) missing from the tail`.
  - Different seal at the witnessed height → `chain head mismatch
    at witnessed height H …`.
  - Chain longer than witnessed → passes (crash window, above).
- Consumers wired:
  - `Spine::open` verifies chain-against-witness and **fails closed**
    on truncation/mismatch; `Spine::verify_witness()` exposes the same
    check on the in-memory chains.
  - `mneme-observer` (sees everything, no hands — it writes nothing):
    new `verify_chain_head_witness(receipts, witness, key)` returning a
    `WitnessReport`; `observe_spine_store` runs it on every store,
    `StoreReport` carries it, `StoreReport.ok` requires it, and
    `store_findings` emits a `chain_head_witness` finding whose detail
    names the tail truncation. Registered in `capability_audit` as a
    `verify` capability. A non-empty chain with **no** witness file is
    a witness failure (completeness unwitnessed); an empty chain with
    no witness file passes (nothing committed, nothing to lose).

## Proof

New tests (all passing):

- `mneme-spine` receipt unit tests:
  - `witness_roundtrip_and_tail_truncation_named` — untampered chain
    passes against its witness; no-witness chain verifies at the chain
    layer; tail-dropped chain still verifies **as a chain** and the
    witness check rejects it with an error containing "tail truncation"
    and the witnessed height; mid-chain drop rejected.
  - `witness_head_mismatch_and_forged_witness_rejected` — a validly
    chained witness committing to a foreign head is rejected as a head
    mismatch; a post-sealing edited witness fails its own chain
    verification; a witness under a foreign key is refused. (One
    construction note from the first run: a witness over a strict
    prefix of the same deterministic chain legitimately matches at
    that height — the mismatch case therefore uses an independently
    built chain.)
- `mneme-spine` store test `head_witness_detects_tail_truncation_on_open`:
  one witness per receipt (2 receipts → 2 witnesses); untampered copy
  opens and verifies; **tail-dropped copy refuses to open, error names
  "tail truncation"**; mid-chain-dropped copy refuses; witness-lagged
  copy (crash window) opens and re-witnesses the head.
- M17 attack test, updated in place and renamed:
  `t12_edits_and_resigns_are_caught_and_tail_truncation_is_detected`
  (redteam `copy_store` now copies `head-witness.jsonl` — the witness
  file is part of the store under attack). The tail case now asserts:
  chain still verifies as a prefix (that layer unchanged), witness
  report not ok with `witnessed_height = 4` vs `chain_envelopes = 3`,
  a `chain_head_witness` finding whose detail names the tail
  truncation, `report.ok == false`, and `Spine::open` refusing the
  truncated store by name.

Full workspace run (this session, `cargo test --workspace -j 1
--offline`, TMPDIR on real disk under the project `.tmp`):

```
94 test binaries · 251 passed · 0 failed · exit 0
```

(Includes the workspace guard — the no-delete / no-source-mutation
static scan — green over the new production code, and the t13 SIGKILL
test, whose store still either opens verified or refuses fail-closed
with the witness writes in the append path.)

## Named residual (honest boundary of the fix)

The witness defeats truncation of the receipt tail **alone**, witness
tampering, and witness-tail drops (re-witnessed from the true head on
open). An attacker who truncates **both** files to a mutually
consistent earlier prefix defeats any commitment stored in the same
store — that is a property of same-host commitments, not of this
construction. The estate's mitigations for that class are external
witness copies: observer reports returned to callers, the rail's
cross-scope receipt chains (WO-A03), and the ledger. Rolling a whole
store back consistently is rollback of the store, and is out of
scope for FIX-2; it is recorded here rather than smoothed over.

A second boundary: truncation that happened **before** a store's
first witnessed open is undetectable — the first witness commits to
the head as found. Pre-FIX-2 stores are protected from their first
open under the new code forward.

## Four-state row

| Component | SPECIFIED | IMPLEMENTED | TEST-VERIFIED | OPERATIONALLY VERIFIED |
|---|---|---|---|---|
| Chain-head witness (FIX-2) | yes — this WO + M17 #12 named weakness | yes — mneme-spine (receipt.rs, lib.rs), mneme-observer (verify path + findings) | yes — 251/251 workspace, incl. 3 new witness tests + flipped t12 | **NO** — no production store has run under the witnessed code in production yet; existing stores gain witnesses on first open |

## Files changed

- `crates/mneme-spine/src/receipt.rs` — `WITNESS_KIND`,
  `witness_payload`, `witnessed_head`, `verify_against_witness`, +2 tests.
- `crates/mneme-spine/src/lib.rs` — witness load/append/catch-up,
  open-time cross-check, `witnesses()`, `verify_witness()`, +1 test.
- `crates/mneme-observer/src/lib.rs` — `WitnessReport`,
  `verify_chain_head_witness`, `StoreReport.witness`, findings,
  capability registration.
- `crates/mneme-redteam/tests/attacks_store.rs` — `copy_store` carries
  the witness file; t12 flipped from pinned-PARTIAL to detected.
