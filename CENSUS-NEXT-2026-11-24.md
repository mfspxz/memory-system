# CENSUS-NEXT — fresh full BUILD-STATE census of all units (queue order Q0001 CENSUS-NEXT)

- **Order:** Q0001 · CENSUS-NEXT — "Fresh full BUILD-STATE census of all units."
- **Acceptance:** NO-ACCEPTANCE-IN-RECORD — the board record for this row
  carries no `Acceptance:` line; none was invented. The named work (a fresh
  full census) was executed and is this document.
- **Snapshot:** 2026-11-24 ~13:54Z–14:24Z. Sources: `BUILD-STATE.md`
  (census 1 + census 2 + Addendums 1–18, last entry 2026-11-24 ~11:52Z),
  the signed receipts/reports on disk, the local board mirror
  (`~/workspace/notion-board/extract/rows_*.jsonl` — all five Q0001–Q0005
  rows still QUEUED there), and this census's own runs below.
- **Predecessor:** Census 2 (BUILD-STATE.md, 2026-11-23 ~18:30Z) is the
  last full census; this document supersedes its classifications wherever
  they conflict, and retains its per-unit evidence by reference.

## This census's own verification runs

- **Signatures:** `~/workspace/proof-ledger/pl wsign op=verify` run on
  every signed file in `~/workspace/memory-system/` — **43 OK / 0 FAIL**
  (census 2: 40/40; the +3 are DEMONSTRATION-REPORT, WO-FIX-6-RECEIPT,
  WO-FIX-7-RECEIPT).
- **Workspace tests:** `cargo test --workspace -j 1 --offline`
  (RAM gate checked first: 3,677 MB available ≥ 800 MB; TMPDIR on real
  disk). **The run did NOT complete — the tree was being edited
  mid-run by another lane.** Run 1 (started ~13:54Z) failed compiling
  `mneme-gate` tests: `error[E0599]: no variant named GrantExpired` at
  `crates/mneme-gate/tests/gate_acceptance.rs:303`. Run 2 (14:21Z)
  failed compiling the `mneme-gate` lib itself:
  `error[E0308]: mismatched types` at `crates/mneme-gate/src/lib.rs:525`
  (`handle.expires_at_unix_ms` is u64, the new variant field is i64).
  Root cause, from file mtimes: `mneme-gate/src/lib.rs` was edited
  2026-11-24T14:17:53Z and `tests/gate_acceptance.rs` at 14:18:36Z —
  an in-flight implementation of MSX-081 (M17 #3: EXPIRY as a gate
  intrinsic; the new `DenyReason::GrantExpired` variant and the
  pre-policy expiry check are present in the source). The files were
  unchanged from 14:18:36Z to the end of this snapshot (14:24Z), i.e.
  the lane's edit is parked mid-fix. **This census does not touch that
  code.** Consequence: no fresh full-workspace test total exists for
  this snapshot; the last receipted full green runs are 276/0
  (WO-FIX-6) and **278 passed / 0 failed (WO-FIX-7, run by main,
  2026-11-23)**. Census status for the test leg: BLOCKED-BY-IN-FLIGHT-EDIT,
  named here, not smoothed.
- **Crates:** 31 workspace members in `Cargo.toml` (census 2 era: 30 —
  `mneme-demo13` is the addition since the §13 run; `mneme-consolidate`,
  `mneme-redteam`, `mneme-mem0-compare`, `mneme-backfill` all present).
- **Backfill store (read-only check; no backfill process was started
  by this census):** `store/backfill-slice-10000/records.jsonl` =
  **160,000 lines**; slice reports on disk for offsets
  10000–150000 (16 receipted slices, cumulative 160,000 / 1,100,276,
  each exactly reconciled per WO-M16-RECEIPT addendums).
  **Slice 17 (offset 160000) has NOT landed:** no
  `report-offset160000.json` exists and no `mneme-backfill` process
  was alive at 14:2xZ — Addendum 18's relaunched runner (pid 36165,
  ~11:52Z) is gone with no report and no store growth. Slice 17 is
  owed a re-run by its owning lane; this census only records it.

## Ladder table (current; carried from census 2 + post-census-2 receipts)

| Unit | Ladder position | Delta since census 2 |
|---|---|---|
| WO-M01 | TEST-VERIFIED | — |
| WO-M02 (+M02-FIX) | TEST-VERIFIED | — |
| WO-M03 | TEST-VERIFIED | — |
| WO-M04 | TEST-VERIFIED | — |
| WO-M04B | TEST-VERIFIED | exercised live in §13 demo steps 14–15 |
| WO-M04C | TEST-VERIFIED | — |
| WO-M05 | TEST-VERIFIED | — |
| WO-M06 (+M06B) | TEST-VERIFIED (M06B derivative-bounded) | — |
| WO-M07 | TEST-VERIFIED as a measured negative (gate FAILED; default OFF) | — |
| WO-M08 | TEST-VERIFIED | — |
| WO-M09 / WO-M09B | TEST-VERIFIED (head v2: 35.7% / 92.7% / 3 wrong on frozen v2) | — |
| WO-M10 | TEST-VERIFIED | — |
| WO-M11 | TEST-VERIFIED | — |
| WO-M12 | TEST-VERIFIED | — |
| WO-M13 | INTEGRATION-VERIFIED (bounded to its scripted session) | §13 demo extends the composition evidence (below) |
| WO-M14 | TEST-VERIFIED | #18 consolidation leg tested + HELD here (see Q0005) |
| WO-M15 | TEST-VERIFIED (comparator leg; mirror leg not done) | — |
| WO-M16 | IMPLEMENTED; slice-level TEST-VERIFIED | slices 5–16 landed since census 2: cumulative **160,000 / 1,100,276**; slice 17 not landed (above); promotion, ≥200-assertion span audit, unpromotable listing still not done |
| WO-M17 | TEST-VERIFIED (as an audit) | re-verdicts: #5's cause (#1) removed by FIX-1 — formal re-verdict still owed; #18 consolidation leg → HELD via WO-M14; remaining PARTIALs **#3, #7, #8, #9** (+ #18 direct-spine Proven-mint leg) — fix WOs cut as MSX-081…MSX-089 (see Q0004); #3 fix (MSX-081) in flight at this snapshot |
| WO-A01 | TEST-VERIFIED | expiry behaviour changing in flight (MSX-081, mneme-gate) |
| WO-A02 | TEST-VERIFIED | — |
| WO-A03 | TEST-VERIFIED (local mode; FHE leg EXPLICITLY UNBUILT; live leg BLOCKED BY DECISION) | — |
| WO-BOOT / WO-BOOT-WIRE | TEST-VERIFIED | — |
| WO-MANUAL | TEST-VERIFIED | Lucidota manual authored under Q0002 (this takeover); catalog registration is MSX-100, still QUEUED |
| WO-OBSERVER | TEST-VERIFIED | — |
| WO-RETICULUM | TEST-VERIFIED (local scope; network interop still owed) | — |
| WO-FIX-1 | TEST-VERIFIED | — |
| WO-FIX-2 | TEST-VERIFIED | — |
| WO-FIX-4 | SECURITY-VERIFIED (scoped to the #17 property) | — |
| WO-FIX-5 | TEST-VERIFIED | — |
| WO-FIX-6 | TEST-VERIFIED | NEW since census 2 — §13 demo defects §3.1/§3.2 treated; demo attempt 3: **15/15 PASS**; workspace 276/0 |
| WO-FIX-7 | TEST-VERIFIED | NEW since census 2 — FIX-6's untreated twin in mneme-conflict treated; workspace **278/0** |

## §13 demonstration — current statement

`DEMONSTRATION-REPORT.md` (signed, wsign OK this census; sha256
`97ece5e489c45c5211a3d44f44ada42a74c78d254bc51d12783849995358c8c5`):
attempt 2 = 14/15 PASS (step 10 FAIL, read-model divergence §3.2).
WO-FIX-6 treated both defects; **attempt 3 re-run = 15/15 PASS**
(step log `results/demo13-attempt3-step-log.jsonl`). WO-FIX-7 closed
the twin defect. The §13 demonstration has therefore RUN and PASSED;
per the demonstration report's own ladder statement this is
integration-level evidence, and **OPERATIONALLY-VERIFIED still
requires real-world operation — no unit is promoted past the table
above on demo evidence alone.**

## Open-items register (current)

1. **mneme-gate does not compile at this snapshot** (in-flight
   MSX-081 edit, E0308 at lib.rs:525, parked since 14:18:36Z). Owning
   lane to finish; a full workspace re-run is owed the moment it lands.
2. **WO-M16 slice 17** — runner gone, no report, store at 160,000.
   Re-run owed (idempotent; slices are replay-safe). ~940,276 rows,
   promotion, span audit, unpromotable listing remain for M16 overall.
3. **D13 — change-detection recall** 35.7% vs ~55% donor class;
   frozen v3 authoring is the named next lever (v2 spent).
4. **SPEC §5.4 "best" bar — NOT MET** on every condition (unchanged
   from census 2, §5.4 (a)–(e)). The claim is not made.
5. **WO-M17 re-verdicts** — #5 formal re-verdict owed; #3/#7/#8/#9
   fixes cut as MSX-081…089 and QUEUED (MSX-081 in flight);
   MSX-090 re-runs the suite after they land.
6. **Hypertimeline full `integrity_check`** — still owed (observer
   run terminated at ~50 min in census-2 era; bounded counts instead).
7. **WO-M07 real cross-encoder** — still owed behind the seam.
8. **Decisions still Zack's** — rail custody / contract fork / token
   form / stdio transport; Reticulum license clause; golden-child
   lane definition. This census takes no position.
9. **Embedding backlog** — 489,744 blocked at the WO-019 closeout
   count (2026-11-23 23:59Z, per BUILD-STATE Addendum 16); the drain
   is another lane's.

*Unsigned — the coordinator signs. Census executed under queue order
Q0001 (factory takeover 2026-11-24); NO-ACCEPTANCE-IN-RECORD.*
