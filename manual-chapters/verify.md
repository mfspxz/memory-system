# 1 Lucidota manual — verify

# 2 Receipt checks
Every state transition carries one `lucidota-receipt/1` envelope
in a hash-chained `receipts.jsonl`, verified on open, fail-closed
(SPEC §1.3 step 11). The read-only observer verifies a chain
without touching it — usage copied verbatim from
`crates/mneme-observer/src/bin/mneme-observer.rs`:

```
mneme-observer chain <receipts.jsonl>  (key: env MNEME_OBSERVER_KEY_HEX)
```

A chain that does not verify is not served. There is no
repair-by-edit: a receipt line is never hand-edited back into
place (→ troubleshoot chapter, torn-line recovery).

# 3 Seal checks
Work products and receipts in this workspace are Ed25519-signed
with the proof-ledger `pl wsign` tool. Verify a signed file with:

```
pl wsign op=verify file=<path>
```

`wsign verify OK` is the only passing outcome. The
signed-receipts index over every memory-system receipt
(`SIGNED-RECEIPTS-INDEX.json`, MSX-022) records one entry per
`.sig` file with its per-file verify result.

# 4 Chain-head witness checks
WO-FIX-2 adds a chain-head witness: a commitment to the receipt
chain's head stored outside the chain itself, so truncating the
receipt tail alone is detectable. On open, the spine verifies the
chain against the witness; a truncated or mismatched tail is
refused with an error naming "tail truncation"
(`Spine::verify_witness()` exposes the same check). The observer's
store report carries the witness verdict — a store whose witness
check fails reports `ok == false` and is not served.

## 4.1 The WO-FIX-2 coordinated-truncation residual (verbatim)
The text below is copied verbatim from the "Named residual"
section of `WO-FIX-2-RECEIPT.md` — the honest boundary of the
witness construction, carried here exactly as written:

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
