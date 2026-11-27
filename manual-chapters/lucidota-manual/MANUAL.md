# 1 Lucidota manual
The Lucidota memory system's own manual: operate (→ 2), inspect (→ 7), extend (→ 12), verify (→ 16), troubleshoot (→ 20). Hash-verified through the mneme-manual catalog; a changed source file resolves as a typed StaleCatalog refusal, never as stale content.

# 2 Lucidota manual — operate

# 3 Start the surface
The MCP surface is the operating surface. Its binary usage line,
copied verbatim from `crates/mneme-mcp/src/main.rs`:

```
mneme-mcp <config.json>
```

Startup builds the server (gate grants issued, stores opened and
chains verified, read model rebuilt), writes the session file
naming each client's grant handle, then serves newline-delimited
JSON-RPC 2.0 on stdio until stdin closes. A server that cannot
verify its stores on open fails closed and exits — it never serves
a store it could not verify.

## 3.1 Start command
Run from the workspace root (`~/workspace/memory-system`):

```
cargo run -j 1 -p mneme-mcp -- <config.json>
```

# 4 Stop the surface
Stop is stdin close: the serve loop ends when stdin closes
(`crates/mneme-mcp/src/main.rs` reads lines until EOF, then the
process exits). There is no stop tool, no admin command, and no
erasure-shaped tool in the tool set — the six tools are `boot`,
`file_fact`, `manual_resolve`, `recall`, `supersede`, `verify`
(WO-M13 receipt, tool list asserted in
`crates/mneme-mcp/tests/mcp_e2e.rs`).

# 5 Verify the workspace
The verification commands below are copied verbatim from the
workspace receipts that ran them (WO-M13-RECEIPT.md;
BUILD-STATE.md test method):

```
cargo test --workspace -j 1
```

```
cargo test -j 1 --offline -p mneme-mcp
```

```
cargo test -p mneme-spine --test workspace_guard
```

## 5.1 RAM and disk discipline
Before any cargo run: `free -m` must show ≥800 MB available, and
`TMPDIR` must point at real disk (the workspace `.tmp` directory),
never the 512 MB `/tmp` tmpfs (BUILD-STATE.md test method).

# 6 Manual catalog operations
Copied verbatim from `crates/mneme-manual/src/main.rs`:

```
mneme-manual index  <store-dir> <root> [root...]
```

```
mneme-manual resolve <store-dir> <job words...>
```

```
mneme-manual forge  <store-dir> <name> <url> [mf-binary]
```

Resolve re-reads the source file and hash-verifies it against the
catalog before serving anything: a changed file returns the typed
`StaleCatalog` refusal, never stale content (→ verify chapter;
→ troubleshoot chapter).

# 7 Lucidota manual — inspect

# 8 The observer is the inspection surface
`mneme-observer` is read-only: it writes nothing, anywhere — the
report is the caller's to keep (`crates/mneme-observer/src/bin/mneme-observer.rs`).
Usage, copied verbatim from that file:

```
mneme-observer store <spine-dir>   (key: env MNEME_OBSERVER_KEY_HEX)
mneme-observer chain <receipts.jsonl>  (key: env MNEME_OBSERVER_KEY_HEX)
mneme-observer raw <records.jsonl>
mneme-observer graph <graph.sqlite>
mneme-observer database <any.sqlite>
mneme-observer ledger <ledger.jsonl> [line-limit]
```

# 9 Executed run (MSX-025 acceptance evidence)
Every observer command in this chapter was executed once against
a COPIED store — a copy of the §13 demo spine store at
`queue-exec-evidence/inspect-copied-store/spine` (the live store
was never opened by this run). Key supplied via
`MNEME_OBSERVER_KEY_HEX`. Full JSON outputs are captured in
`queue-exec-evidence/observer-{store,chain,raw,graph,database}.json`;
the decisive fields:

## 9.1 store
Exit 0. Chain: 12 envelopes, ok=true, kinds {assertion_filed: 5,
raw_stored: 7}, head seal
f86e457be522cd3a3d2090d9884be1d663890f3bf1c29c36152c6cf683b793dd.
Witness: present, ok=true, witnessed_height 12, witnessed head
seal identical to the chain head seal. Raw: 7 records, 7 id-verified.

## 9.2 chain
Exit 0. `{envelopes: 12, ok: true, first_error: null}` — the
receipt chain verifies end to end over the copied store.

## 9.3 raw
Exit 0. `{records: 7, id_verified: 7, id_mismatches: [],
duplicate_ids: 0, empty_provenance: 0, unparseable_lines: [],
ok: true}` — every raw record's content id recomputes.

## 9.4 graph
Exit 0. `{assertions: 5, states: {claimed: 5},
supersedes_links: 0, interval_violations: 0, ok: true}`.

## 9.5 database
Exit 0. `{integrity: "ok", tables: {assertions: 5, nodes: 0},
ok: true}` — SQLite integrity_check passes over the graph store.

# 10 Reading a report
`ok == false` on any surface is a stop condition, not a warning:
the store is not served until the verify chapter's checks name
the failure (chain break, witness mismatch, unreconciled raw —
→ troubleshoot chapter).

# 12 Lucidota manual — extend

# 13 Adding a crate
A new component is a new crate under `crates/` in the
memory-system workspace, added as a workspace member in the
workspace `Cargo.toml`, and composed — never embedded — by the
units that use it. The composition pattern is the one the
existing crates follow:

- `mneme-perspective` (WO-A02) is a new crate composed by the
  surface; it calls no gate itself — `build_projection` accepts
  the gate's `trace_sha256` as request data (WO-A02-RECEIPT.md §1).
- `mneme-boot` depends on the `ManualResolver` trait only;
  `mneme-boot-manual` is the adapter crate that binds it to
  `mneme-manual`; `mneme-manual` knows nothing of boot
  (WO-BOOT-WIRE receipt).
- A new crate ships with its acceptance tests in the same change,
  and the workspace run (`cargo test --workspace -j 1`) must stay
  green including the `mneme-spine` workspace guard, which
  statically scans all workspace production code for delete-class
  tokens.

# 14 Adding a perspective layer
Layers are data, not code: the layer registry is caller-supplied
data (Amendment §A2.2 seed layers; WO-A02 implements Semantic,
Temporal, Entity over the spine). Adding a layer means adding a
registry entry plus the generator that produces its edges over
the assertion store.

## 14.1 Fail-closed unregistered-layer behaviour (WO-A02 receipt)
Verbatim from `WO-A02-RECEIPT.md` §1, item 1:

> Selecting an unregistered layer **fails
> closed** with a typed error rather than silently contributing no
> edges.

The full receipt context: the seed registry implements Semantic
(shared specific token), Temporal (`supersedes` links), and
Entity (shared-token co-mention). The §A2.2 layers Causal /
Ownership / Task have no generator — the store exposes neither
cause/effect predicates nor writer edges to generate those layers
from — so selecting one of them, or any layer name the registry
does not carry, is refused with a typed error. A layer is never
silently treated as an empty edge set: an empty-looking
projection caused by a misspelled or unregistered layer would be
indistinguishable from a true empty result, so the failure is
loud and typed instead.

## 14.2 What a new layer must prove
Before a registered layer ships: determinism (same
ProjectionRequest → byte-identical projection manifest, Amendment
§A2.3), the layer's edges derive only from store data the reader's
grant covers, and the strong-form negative test still passes —
0 assertions outside the granted scope set in any projection.

# 16 Lucidota manual — verify

# 17 Receipt checks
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

# 18 Seal checks
Work products and receipts in this workspace are Ed25519-signed
with the proof-ledger `pl wsign` tool. Verify a signed file with:

```
pl wsign op=verify file=<path>
```

`wsign verify OK` is the only passing outcome. The
signed-receipts index over every memory-system receipt
(`SIGNED-RECEIPTS-INDEX.json`, MSX-022) records one entry per
`.sig` file with its per-file verify result.

# 19 Chain-head witness checks
WO-FIX-2 adds a chain-head witness: a commitment to the receipt
chain's head stored outside the chain itself, so truncating the
receipt tail alone is detectable. On open, the spine verifies the
chain against the witness; a truncated or mismatched tail is
refused with an error naming "tail truncation"
(`Spine::verify_witness()` exposes the same check). The observer's
store report carries the witness verdict — a store whose witness
check fails reports `ok == false` and is not served.

## 19.1 The WO-FIX-2 coordinated-truncation residual (verbatim)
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

# 20 Lucidota manual — troubleshoot

# 21 Unreconciled raw
**Symptom.** A raw record is held in the store and appears in
listings, but citing it fails and the observer reports the store
not-ok.

**Typed error.** `SpineError::Unreconciled(id)` (`mneme-spine`),
displayed as: "unreconciled raw record: {id} is held but no
raw_stored receipt commits it; citations refused until an ingest
commits it". Cause: the put-before-receipt crash window —
`Spine::ingest` puts (and syncs) the raw record before appending
its `raw_stored` receipt; a crash between the two leaves a held,
unreceipted record (WO-FIX-5, M17 attack #13).

**Recovery path.** Do not delete the record (no-delete is
absolute; the record stays listed, marked
`RawCitation::Unreconciled` on the read path). Re-ingest the same
content: an ingest whose content replays onto a held-but-
unreconciled record is that record's committing event — the
missing `raw_stored` receipt is appended, the outcome is `Stored`,
and the record cites normally from then on. `Spine::open`
reconciles on open and appends one `raw_reconcile` receipt when
the unreconciled set changes; the observer surfaces it via
`audit_raw_reconciliation` and a `raw_reconcile` finding in
`store_findings`.

# 22 StateRefused
**Symptom.** Opening or rebuilding the retrieval index over a
store fails before any query is served.

**Typed error.** `IndexError::StateRefused(message)` (`mneme-index`),
displayed as "state refused: {message}". Raised when the index's
persisted state envelope fails validation: the envelope is not
valid JSON, is missing its format field, its payload is not a
string, its sha256 field is missing, or the payload's recomputed
hash does not match the envelope (see `crates/mneme-index/src/lib.rs`,
the state-load path). The refusal is fail-closed: a state file
whose integrity cannot be proven is never partially trusted, and
the index is left unloaded rather than silently rebuilt over
unverified state.

**Recovery path.** Keep the refused state file as evidence (do
not edit it into validity — that would forge the hash chain it
failed). Rebuild the read model from the spine store of record:
the spine is the authority, the index is a rebuildable projection
of it (the MCP surface does exactly this on startup — it rebuilds
the read model into a fresh index generation on open). If the
spine itself fails verification, stop: that is the verify
chapter's territory, not an index problem.

# 23 Torn-line recovery
**Symptom.** A store file (`records.jsonl` / `receipts.jsonl`)
ends in a partial final line — the signature of a kill mid-append.

**Typed behaviour.** Torn lines fail closed (M17 attack #13, both
torn legs of `t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_flagged_and_uncitable`
in `crates/mneme-redteam/tests/attacks_store.rs`): the store
refuses to open as if the torn content were valid, and no
half-written record is citable or redeemable. There is no silent
repair and no truncation-to-fit on the read path.

**Recovery path.** (1) Preserve the torn file untouched as
evidence. (2) Reopen under the current code: chain and head-
witness verification (→ verify chapter) name the damage exactly —
a tail-truncated receipt chain is refused with an error naming
"tail truncation" (WO-FIX-2). (3) Any complete raw record left
unreceipted by the interrupted write is handled by the
Unreconciled-raw path (§2 above): a healing ingest of the same
content commits it. (4) If the chain itself does not verify, the
store is not served — restore from a verified copy or a backup;
never hand-edit a receipt line back into place.
