# WO-FIX-5 — M17 #13 PARTIAL → HELD: spine open-path raw/receipt reconciliation

Closes the interrupted-write window in mneme-spine: `Spine::ingest` puts
(and syncs) the raw record *before* appending its `raw_stored` receipt.
A crash between the two left a record that was held, survived reopen,
verified as part of no chain, could be cited by `file_assertion`, and
was flagged by nothing — the observer's raw audit checked content ids
only and `store_findings` performed no raw-vs-chain cross-check
(WO-M17-REPORT §13, verdict PARTIAL).

## Treatment-standard record

### (1) Reproduce — before-evidence preserved

Pre-fix, the pinned M17 test `t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_citable`
**passed** — its assertions are the defect: plant a record directly in
the spine's raw store (the exact crash-window state), reopen, and the
orphan is held, citable (`file_assertion` succeeds), and
`store_findings` returns empty. Captured pre-fix run:
`.tmp/fix-5/before-evidence.txt` (sha256 7873cc42c0afc9c3889a1fcee12b5e7e72bc0c72693d155550167d91a7f850cf) —
2 passed / 0 failed, i.e. the bad behaviour held exactly as M17 pinned it.

### (2) Smallest targeted change — inside `~/workspace/memory-system/` only

**mneme-spine — reconcile on open.** `Spine::open` now cross-checks the
raw layer against the receipt chain after chain/witness verification:
a held raw id with no committing `raw_stored` receipt becomes
UNRECONCILED (in-memory `BTreeSet`, computed deterministically from
store contents).

- **Citations refused.** `assert_internal` (the single gate behind
  `file_assertion` and `supersede`) refuses an unreconciled citation
  with the new typed error `SpineError::Unreconciled(id)` — the message
  names the record and the reason.
- **Reads marked, never hidden.** The record stays in the store and in
  every listing (NO-DELETE is absolute). New read APIs mark it:
  `get_raw_status(id) -> Option<RawCitation::{Reconciled, Unreconciled}(RawRecord)>`,
  `is_reconciled(id)`, `unreconciled_raw() -> Vec<String>`,
  `reconciliation() -> ReconcileReport`. `get_raw` is unchanged store
  access, documented as status-blind.
- **Outcome receipted, no second envelope format.** When the
  unreconciled set differs from the last recorded outcome, open appends
  one ordinary `lucidota-receipt/1` envelope to the spine's own chain
  with payload kind `raw_reconcile` (`{kind, raw_records,
  receipted_records, unreconciled: [ids]}`) — the FIX-2 witness
  pattern's chain discipline, in-chain because this records a state
  transition of the store, not a completeness commitment over the
  chain. Repeated opens of an unchanged store append nothing; a clean
  store never grows a reconcile receipt.
- **Healing.** An `ingest` whose content replays onto a held-but-
  unreconciled record is that record's committing event: the missing
  `raw_stored` receipt is appended and the outcome is `Stored` (the
  chain transition is new even though the record is not). Replay of a
  committed record is unchanged — no receipt, `Replay` outcome, as
  WO-M02 pinned.

**mneme-observer — the audit surface reports it.** New
`audit_raw_reconciliation(dir) -> ReconcileReport` (registered in
`capability_audit` as `verify`): held raw ids vs `raw_stored`-committed
ids, read-only from the two files. `StoreReport` gains `reconcile`;
`StoreReport.ok` now requires it; `store_findings` emits a
`raw_reconcile` finding naming every unreconciled id.

### (3) Attack no longer works

The planted crash-window record, after reopen: named in
`unreconciled_raw()`, marked `RawCitation::Unreconciled` on the read
path, citation refused with `SpineError::Unreconciled` naming the id,
one `raw_reconcile` receipt in the chain recording the outcome, and the
observer reports `reconcile.ok == false` with a `raw_reconcile` finding
naming the id and `report.ok == false`. After a healing ingest the
same record cites normally and the flag is empty.

### (4) Legitimate behaviour intact

Normally-written records cite exactly as before (asserted in the
flipped test and the new spine acceptance test); replay semantics for
committed records unchanged (WO-M02 acceptance test green); torn-line
fail-closed behaviour unchanged (both t13 torn legs green, unmodified);
the SIGKILL leg now additionally asserts every unreceipted record the
kill left behind is named unreconciled after reopen. All pre-existing
spine and observer tests green (below).

### (5) M17 #13 attack test flipped in place

`t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_citable` →
`t13_torn_lines_fail_closed_and_an_unreceipted_raw_is_flagged_and_uncitable`
(`crates/mneme-redteam/tests/attacks_store.rs`): the pinned assertions
(citable, findings empty) are replaced by the fixed behaviour —
flagged by name, citation refused by name, observer finding by name,
healing ingest commits it. **Verdict movement: #13 PARTIAL → HELD.**

### (6) Test evidence (this lane's own runs, `cargo … -j 1 --offline`)

- mneme-spine: lib 11/11 (incl. new
  `reconcile_flags_unreceipted_raw_refuses_citation_and_heals_on_ingest`
  and receipt-level `reconcile_payload_roundtrip_in_chain`),
  workspace guard 2/2.
- mneme-observer: acceptance 8/8 (incl. the end-to-end real-store test
  over the new `StoreReport` shape).
- mneme-redteam `attacks_store`: 13/13, flipped t13 green
  (`.tmp/fix-5/after-evidence.txt`, sha256 ff5b4723988da24285ca8bd969355b801db02ef5c8eb74318eb5139012f37ace).
- Full workspace: `cargo test --workspace -j 1 --offline` →
  **exit 0, 256 passed / 0 failed across 95 suites**
  (`.tmp/fix-5/workspace-run.txt`, sha256 950c60342509ff1f58a733d70b0cfe154521d7de10aa6a53a09f618807aea786).
  Baseline at WO-FIX-2 was 251 passed — net +5, no regressions.

### Files changed

- `crates/mneme-spine/src/receipt.rs` — `RECONCILE_KIND`,
  `reconcile_payload`, `reconcile_unreconciled`, +1 test.
- `crates/mneme-spine/src/lib.rs` — `SpineError::Unreconciled`,
  `RawCitation`, `ReconcileReport`, open-path reconciliation +
  `raw_reconcile` receipting, ingest healing, citation gate,
  marked read APIs, +1 acceptance test.
- `crates/mneme-observer/src/lib.rs` — `ReconcileReport`,
  `audit_raw_reconciliation`, `StoreReport.reconcile` (+ `ok`),
  `raw_reconcile` finding, capability row.
- `crates/mneme-redteam/tests/attacks_store.rs` — t13 flipped in
  place; SIGKILL leg strengthened.

Nothing outside `~/workspace/memory-system/` was touched.

## Named residuals

- **Reconciliation is an open-time (and ingest-time) computation.**
  A second process writing `raw/records.jsonl` directly while a spine
  is open is outside the store's single-writer model; the direct put
  is detected at the next open, not mid-session.
- **Assertions filed before this fix** that cite a record which never
  got a receipt remain in the graph (no-delete); the fix gates *new*
  citations and flags the record on every surface, it does not
  retroactively unfile history. No such assertion is known to exist
  outside the M17 test stores.
- **Coordinated forgery is out of scope, as with FIX-2:** an attacker
  who can rewrite both the raw file and the receipt chain under the
  authority key defeats any same-store check; the estate mitigations
  are the external ones (observer reports, the ledger).

## Ten-state ladder boundary

DISCOVERED ✓ (M17 #13) · SPECIFIED ✓ (this work order) ·
IMPLEMENTED ✓ · BUILD-VERIFIED ✓ · **TEST-VERIFIED ✓ — this is the
state claimed**: defect reproduced pre-fix, attack flipped in place,
full workspace 256/0 by actual execution. INTEGRATION-VERIFIED ✗
(consumers compile and pass in the workspace run, but no consumer was
re-run against a store carrying an unreconciled record end-to-end
outside the redteam/spine suites) · SECURITY-VERIFIED ✗ (the flipped
attack is the security evidence; no independent red-team pass over
this fix) · PERFORMANCE-VERIFIED ✗ · OPERATIONALLY-VERIFIED ✗ (no
production store has opened under the reconciling code) · COMPLETE ✗.
