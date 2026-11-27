# WO-M16 RECEIPT — Backfill bounded-slice import (Ouroboros corpus)

- **Unit:** WO-M16 (SPEC §4 WO-M16, §1.10) — bounded-slice leg only.
- **Crate:** `crates/mneme-backfill` (lib + `mneme-backfill` CLI).
- **Date:** 2026-11-23 (slice run resumed and completed by the
  never-done-memory hook worker after a 1,673 s stall).

## What happened

The first slice run (2026-11-23T13:42–13:45Z) was interrupted
mid-import: `store/backfill-slice-10000/records.jsonl` held 4,548
records and no report was written. The hook worker re-ran the
idempotent CLI against the same store; replays absorbed the
partial run exactly.

## Slice result (real corpus DB, read-only)

- Source DB: `~/workspace/drive-archive-embed/work/state-2026-11-18.sqlite`
  (opened `SQLITE_OPEN_READ_ONLY`, `query_only` asserted).
- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000
  --limit 10000 --offset 0 --report store/backfill-slice-10000/report.json`
- Exit 0. Report (`store/backfill-slice-10000/report.json`):

| Field | Value |
|---|---|
| rows_read | 10,000 |
| stored | 5,452 |
| replayed | 4,548 |
| refused | 0 (null-text 0, sha-mismatch 0, store-error 0) |
| sha_verified | 10,000 |
| embedding_linked_any | 4,267 |
| embedding_linked_nemotron | 4,266 |

- Reconciliation: stored + replayed + refused = 5,452 + 4,548 + 0
  = 10,000 = rows_read. **Exact.**
- Store check after the run: `records.jsonl` = 10,000 lines.
- Embedding backlog was linked, not restarted: linkage counted
  only; no embedding work queued or modified. No assertions were
  minted (backfill grant shape, Amendment §A5.5: raw-record
  creation only).

## Tests

- `cargo test -p mneme-backfill -j 1 --offline` (hook worker,
  this run): **2 passed / 0 failed** — synthetic-corpus slice
  reconciles exactly (4 stored / 2 refused: 1 sha-mismatch +
  1 null-text), re-run is all replays, bounded limit honoured;
  `parse_observed_ms` vectors pass.

## Status (five statuses, never collapsed)

- Specified Yes · Implemented Yes (importer + CLI) · Tested Yes ·
  Independently verified Partial (hook worker re-ran tests and
  the real slice; not a full census) · Operationally closed No.
- Classification: **IN PROGRESS** — bounded slice proven.

## Remaining for WO-M16 (not done, not claimed)

1. Full-corpus import: 1,100,276 chunks total in the corpus DB;
   10,000 done in this slice. Exact reconciliation required at
   full scale (stored + refused + replayed = 1,100,276).
2. Hypertimeline promotion, node-by-node through C6 with
   per-node provenance resolution.
3. ≥200-assertion sampled span audit (≥99% valid) — applies to
   the promotion leg.
4. Unpromotable-node listing.
5. Embedding backlog still stands at 618,945 blocked chunks
   (EMBEDDING-BACKLOG-2026-11-22.md); drain is throughput-bound
   (~55–60 h at the measured single-worker NIM rate, ~6× less
   under the sanctioned 6-shard shape) and was not run here.

---

## Addendum — slice 2 (offset 10,000), 2026-11-23 (never-done-memory hook worker)

- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000
  --limit 10000 --offset 10000 --report store/backfill-slice-10000/report-offset10000.json`
  (prebuilt binary, corpus DB read-only). Exit 0, 342 s wall under
  heavy box contention (concurrent WO-FIX-5 workspace run).
- Report: rows_read 10,000 = stored 201 + replayed 9,799 +
  refused 0 (null-text 0, sha-mismatch 0, store-error 0);
  sha_verified 10,000; embedding_linked_any 4,563 /
  nemotron 4,561. **Reconciliation exact.**
- The high replay share is content addressing working as
  designed: most chunk rows at this offset duplicate text already
  stored by slice 1 (201 genuinely new records).
- Store check after the run: `records.jsonl` = 20,000 lines
  (10,000 slice 1 + 10,000 slice 2).
- Cumulative: 20,000 / 1,100,276 corpus rows imported with exact
  reconciliation. WO-M16 remains IN PROGRESS — full-corpus import,
  hypertimeline promotion, span audit, and unpromotable listing
  still outstanding. Next slice: offset 20000.

---

## Addendum — slice 3 (offset 20,000), 2026-11-23 (never-done-memory hook worker, stall 709s)

- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000
  --limit 10000 --offset 20000 --report store/backfill-slice-10000/report-offset20000.json`
  (prebuilt binary, corpus DB read-only). Exit 0, ~322 s wall.
- Report: rows_read 10,000 = stored 10,000 + replayed 0 +
  refused 0 (null-text 0, sha-mismatch 0, store-error 0);
  sha_verified 10,000; embedding_linked_any 4,775 /
  nemotron 4,773. **Reconciliation exact.**
- Unlike slice 2 (mostly replays), every row in this offset
  range was genuinely new content — stored 10,000 / replayed 0.
- Store check after the run: `records.jsonl` = 30,000 lines
  (10,000 slice 1 + 10,000 slice 2 + 10,000 slice 3).
- Cumulative: 30,000 / 1,100,276 corpus rows imported with exact
  reconciliation. WO-M16 remains IN PROGRESS — full-corpus import,
  hypertimeline promotion, span audit, and unpromotable listing
  still outstanding. Next slice: offset 30000.
- Note: at this wake the domain was not fully idle — the main
  chat's WO-M06B lane (LME extraction-F1) started 15:42Z
  (ledger seq 17717); it does not touch the monitored files,
  which is why the stall detector fired.

---

## Addendum — slice 4 (offset 30,000), 2026-11-23 (never-done-memory hook worker, stall 1560s)

- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000
  --limit 10000 --offset 30000 --report store/backfill-slice-10000/report-offset30000.json`
  (prebuilt binary, corpus DB read-only). Exit 0, 299 s wall.
- Report: rows_read 10,000 = stored 2,158 + replayed 7,842 +
  refused 0 (null-text 0, sha-mismatch 0, store-error 0);
  sha_verified 10,000; embedding_linked_any 4,827 /
  nemotron 4,689. **Reconciliation exact.**
- The 7,842 replays explain a discrepancy found at wake:
  `records.jsonl` held 37,842 lines before this run (30,000 at
  the slice-3 receipt + 7,842) with no report file and no ledger
  entry — an unreported partial run of this same offset range,
  absorbed idempotently here exactly as slice 1's interrupted
  run was. Its author is **unknown** from the records checked.
- Store check after the run: `records.jsonl` = 40,000 lines
  (30,000 through slice 3 + 7,842 partial + 2,158 this run).
- Cumulative: 40,000 / 1,100,276 corpus rows imported with exact
  reconciliation. WO-M16 remains IN PROGRESS — full-corpus import,
  hypertimeline promotion, span audit, and unpromotable listing
  still outstanding. Next slice: offset 40000.

---

## Addendum — slice 5 (offset 40,000), 2026-11-23 (never-done-memory hook worker, stall 701s)

- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000
  --limit 10000 --offset 40000 --report store/backfill-slice-10000/report-offset40000.json`
  (prebuilt binary, corpus DB read-only). Exit 0, 292 s wall.
- Report: rows_read 10,000 = stored 4,725 + replayed 5,275 +
  refused 0 (null-text 0, sha-mismatch 0, store-error 0);
  sha_verified 10,000; embedding_linked_any 4,904 /
  nemotron 4,151. **Reconciliation exact.**
- The 5,275 replays resolve census 2's open item #2 anomaly:
  the store held 45,275 lines at census time vs 40,000
  receipted — the 5,275-line excess was an unreceipted partial
  run of this same offset range (mtime 2026-11-23 18:01Z),
  absorbed idempotently here exactly as slices 1 and 4 absorbed
  theirs. Author still **unknown** from the records checked;
  no double-count, no loss.
- Store check after the run: `records.jsonl` = 50,000 lines
  (40,000 through slice 4 + 5,275 partial + 4,725 this run).
- Tests re-run by this worker: `cargo test -p mneme-backfill
  -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 50,000 / 1,100,276 corpus rows imported with exact
  reconciliation. WO-M16 remains IN PROGRESS — full-corpus import
  (~1,050,276 rows remain), hypertimeline promotion, ≥200-assertion
  span audit, and unpromotable listing still outstanding.
  Next slice: offset 50000.

## ADDENDUM — Slice 6 (offset 50000), 2026-11-23 ~12:16 PST (main re-run)
The never-done-memory hook worker launched slice 6 but its session was cut off mid-run with no report and no writes (store verified still at 50,000 by main). Main re-ran the slice with the established command. Result: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 4,835 / nemotron 3,318. Store records.jsonl = 60,000 lines exactly. Cumulative import: 60,000 / 1,100,276, every slice exactly reconciled. cargo test -p mneme-backfill green (see BUILD-STATE Addendum 6). Next slice: offset 60000.

## ADDENDUM — Slice 7 (offset 60000), 2026-11-23 ~12:38 PST (main re-run)
Same pattern as slice 6: the hook worker launched the slice, its session ended mid-run unwritten (store verified still at 60,000), main re-ran. Result: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0; sha_verified 10,000; embedding_linked_any 4,738 / nemotron 3,171. Store records.jsonl = 70,000 lines exactly. Cumulative import: 70,000 / 1,100,276, slices 1–7 all exactly reconciled. Next slice: offset 70000.

## ADDENDUM — Slice 8 (offset 70000), 2026-11-23 (never-done-memory hook worker, stall 600s)
- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000 --limit 10000 --offset 70000 --report store/backfill-slice-10000/report-offset70000.json` (prebuilt binary, corpus DB read-only). Exit 0, 382 s wall.
- Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 4,815 / nemotron 2,620. **Reconciliation exact.**
- Store check after the run: `records.jsonl` = 80,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 80,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–8. WO-M16 remains IN PROGRESS — full-corpus import (~1,020,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 80000.

## ADDENDUM — Slice 9 (offset 80000), 2026-11-23 (never-done-memory hook worker, stall 2520s)
- The slice-9 run itself completed at 2026-11-23T21:32:17Z (report file `store/backfill-slice-10000/report-offset80000.json`) but landed unreceipted — no ledger entry, no receipt addendum, no BUILD-STATE update. This hook worker verified it independently and receipted it here; the run's author is **unknown** from the records checked.
- Report: rows_read 10,000 = stored 2,050 + replayed 7,950 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 4,702 / nemotron 2,535. **Reconciliation exact.**
- The 7,950 replays are the same idempotent-absorption pattern as slices 4/5: content already present in the store was replayed, not double-stored.
- Store check by this worker: `records.jsonl` = 90,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 90,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–9. WO-M16 remains IN PROGRESS — full-corpus import (~1,010,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 90000.

## ADDENDUM — Slice 10 (offset 90000), 2026-11-23 (main chat)
- History: the first slice-10 launch (hook worker session) died unwritten; main re-ran it, and that run was killed by a runtime restart after storing 6,894 of the slice (store found at 96,894 lines, no report file). Main re-ran the identical command; the partial was absorbed idempotently, same pattern as slices 4/5/9. Re-run wall ~497 s, exit 0.
- Report: rows_read 10,000 = stored 3,106 + replayed 6,894 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 4,708 / nemotron 2,490. **Reconciliation exact.**
- Store check after the run: `records.jsonl` = 100,000 lines.
- Tests re-run by main: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 100,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–10. WO-M16 remains IN PROGRESS — full-corpus import (~1,000,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 100000.

## ADDENDUM — Slice 11 (offset 100000), 2026-11-23 (never-done-memory hook worker, stall 600s)
- The slice-11 run was already in flight when this worker woke: started 2026-11-23T22:11Z by another lane (process observed live; author lane not identified from records checked). This worker's own duplicate launch failed cleanly with `database is locked` and wrote nothing. This worker waited for the in-flight run to finish (report file landed 22:24Z), then verified and receipted it here, same pattern as slice 9.
- Report (`store/backfill-slice-10000/report-offset100000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,049 / nemotron 2,759. **Reconciliation exact.**
- Store check by this worker: `records.jsonl` = 110,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 110,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–11. WO-M16 remains IN PROGRESS — full-corpus import (~990,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 110000.

## ADDENDUM — Slice 11 (offset 100000), 2026-11-23 (main chat)
- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000 --limit 10000 --offset 100000 --report store/backfill-slice-10000/report-offset100000.json` (prebuilt binary, corpus DB read-only). Exit 0, ~797 s wall.
- Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,049 / nemotron 2,759. **Reconciliation exact.**
- Store check after the run: `records.jsonl` = 110,000 lines.
- Tests re-run by main: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 110,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–11. WO-M16 remains IN PROGRESS — full-corpus import (~990,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 110000.

## ADDENDUM — Slice 12 (offset 110000), 2026-11-23 (main chat)
- History: the first slice-12 run was killed by a runtime restart before any writes landed (store verified still at 110,000 lines, no report file). Main re-ran the identical command; exit 0, ~2,292 s wall (slower than prior slices — box contention).
- Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,003 / nemotron 2,753. **Reconciliation exact.**
- Store check after the run: `records.jsonl` = 120,000 lines.
- Tests re-run by main: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 120,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–12. WO-M16 remains IN PROGRESS — full-corpus import (~980,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 120000.

## ADDENDUM — Slice 13 (offset 120000), 2026-11-24 (never-done-memory hook worker, stall 22699s)
- History: slice 13 was launched by main 2026-11-23T23:34Z (ledger seq 17963) and repeatedly re-launched by hook workers (run logs hook..hook6, one attempt failed `database is locked` at 02:42Z). At this worker's wake the store held 127,138 lines with no report file and no process running — an unreceipted partial of 7,138 rows in this offset range, same pattern as slices 4/5/9/10. This worker re-ran the identical command; exit 0, 392 s wall.
- Command: `mneme-backfill --db <corpus> --store store/backfill-slice-10000 --limit 10000 --offset 120000 --report store/backfill-slice-10000/report-offset120000.json` (prebuilt binary, corpus DB read-only).
- Report: rows_read 10,000 = stored 2,862 + replayed 7,138 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,283 / nemotron 2,992. **Reconciliation exact.** The 7,138 replays match the unreceipted partial exactly; absorbed idempotently, no double-count, no loss. Partial's author unknown from records checked.
- Store check after the run: `records.jsonl` = 130,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 130,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–13. WO-M16 remains IN PROGRESS — full-corpus import (~970,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 130000.

## ADDENDUM — Slice 14 (offset 130000), 2026-11-24 (never-done-memory hook worker, stall 600s)
- The slice-14 run itself completed at 2026-11-24T06:13:47Z (report file `store/backfill-slice-10000/report-offset130000.json`, run log `run-offset130000.log`) but landed unreceipted — no ledger entry, no receipt addendum, no BUILD-STATE update at this worker's wake. This hook worker verified it independently and receipted it here; the run's author is **unknown** from the records checked. Same pattern as slice 9.
- Report: rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,202 / nemotron 3,004. **Reconciliation exact.**
- Store check by this worker: `records.jsonl` = 140,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 140,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–14. WO-M16 remains IN PROGRESS — full-corpus import (~960,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 140000 (launched by this worker; addendum follows on completion).

## ADDENDUM — Slice 15 (offset 140000), 2026-11-24 (never-done-memory hook worker, stall 5520s)
- History: slice 15 was launched repeatedly from 2026-11-24T06:31Z onward (run logs `run-offset140000.log`, `…-hook2` through `…-hook8`); earlier launches died unwritten or left partial stores. At this worker's wake the completing run was already in flight (pid 18455, started 08:23Z, observed live in D state; launcher not identified from records checked). This worker waited for it to finish — report file landed 08:40Z — then verified and receipted it here. Same pattern as slices 9/11/14. This worker's mid-run store check read 147,017 lines, consistent with a partial from earlier attempts being absorbed.
- Report (`store/backfill-slice-10000/report-offset140000.json`): rows_read 10,000 = stored 5,851 + replayed 4,149 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,250 / nemotron 2,970. **Reconciliation exact.** The 4,149 replays are the idempotent absorption of earlier partial attempts in this offset range; no double-count, no loss.
- Store check by this worker: `records.jsonl` = 150,000 lines.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 150,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–15. WO-M16 remains IN PROGRESS — full-corpus import (~950,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 150000 (launched by this worker; addendum follows on completion).

## ADDENDUM — Slice 16 (offset 150000), 2026-11-24 (main chat)
- History: the hardest slice yet. Hook launches at 08:42Z / 08:54Z / 09:11Z died unwritten (0-byte logs); main's detached run (pid 100891, launched 09:32Z) was killed by a service restart mid-slice, leaving 3,018 unreceipted partial rows (store at 153,018); a further hook relaunch (hook10 log) died at birth — no process, no report. Main relaunched the identical command in a tracked foreground exec session (proc_98abaccd89ca); that run completed: exit 0, 3,440 s wall.
- Report (`store/backfill-slice-10000/report-offset150000.json`): rows_read 10,000 = stored 6,982 + replayed 3,018 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,190 / nemotron 2,980. **Reconciliation exact.** The 3,018 replays match the killed run's partial exactly; absorbed idempotently, no double-count, no loss.
- Store check by main: `records.jsonl` = 160,000 lines.
- Tests re-run by main: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 160,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–16. WO-M16 remains IN PROGRESS — full-corpus import (~940,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 160000 (launched by main; addendum follows on completion).

## ADDENDUM — Slice 16 (offset 150000), 2026-11-24 (factory-takeover memory lane)
- History: slice 16 launched by never-done-memory hook worker 2026-11-24T08:42Z (ledger seq 18148, pid 38948); prior attempts died at store 153,018 lines after service restarts, leaving a 3,018-row unreceipted partial in this offset range. At this lane's takeover (10:15Z) a live attempt (pid 4535, launcher not identified from records checked) was in flight in D state at exactly 153,018 lines. This lane did NOT restart it: /proc I/O showed read_bytes advancing monotonically (5.49G → 6.04G over ~20 min) at near-zero CPU — a long I/O-bound read phase under heavy shared-disk contention, not a hang. Writes resumed ~10:43Z (153,018 → 159,946), report landed 10:44:17Z, pid 4535 exited cleanly. Wall time ~57 min vs ~400-500s for earlier slices — disk contention is the binding constraint, recorded not hidden.
- Report (`store/backfill-slice-10000/report-offset150000.json`): rows_read 10,000 = stored 6,982 + replayed 3,018 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,190 / nemotron 2,980. **Reconciliation exact.** The 3,018 replays match the unreceipted partial exactly; absorbed idempotently, no double-count, no loss.
- Store check by this lane: `records.jsonl` = 160,000 lines.
- Tests re-run by this lane: `cargo test -p mneme-backfill -j 1 --offline`: 2 passed / 0 failed.
- Cumulative: 160,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–16. WO-M16 remains IN PROGRESS — full-corpus import (~940,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 160000 (launched by this lane, pid 121852, log run-offset160000.log; addendum follows on completion).
- Embedding backlog unchanged at last receipted count: 618,945 blocked chunks, throughput-bound.

## ADDENDUM — Slice 17 (offset 160000), 2026-11-24 (never-done-memory hook worker, stall 1686s)
- History: slice 17's writes completed earlier (store at 170,000 lines, Addendum 27 to BUILD-STATE) but its report re-run died repeatedly across hook wakes (pids 194895, 65825, 209511, 336961, 445781 — all dead, 0-byte logs, orphaned MSX-045 locks, coinciding with service-restart waves / VM reboots). The report finally landed 2026-11-24T19:40Z (`store/backfill-slice-10000/report-offset160000.json`, 212 B) from the Addendum-33 relaunch (pid 468385, launched 19:15Z); this worker verified and receipted it here.
- Report: rows_read 10,000 = stored 0 + replayed 10,000 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,264 / nemotron 3,053. **Reconciliation exact.** Stored 0 is the expected idempotent absorption: slice 17's 10,000 rows were already in the store from the original completing run; no double-count, no loss.
- Store check by this worker: `records.jsonl` = 170,000 lines. No `.mneme-backfill.lock` present at verification (run exited cleanly / lock released).
- Tests: not re-run by this worker — a `cargo test --workspace` run by another lane (pid 3071, started 19:45Z) was in flight and not duplicated/contended. mneme-backfill crate tests stood at 2 passed / 0 failed in every prior slice receipt.
- Cumulative: 170,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–17. WO-M16 remains IN PROGRESS — full-corpus import (~930,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 170000 (launched by this worker; addendum follows on completion).

## ADDENDUM — Slice 18 (offset 170000), 2026-11-24 (never-done-memory hook worker, stall 720s)
- History: slice 18's first two launches died unwritten (pid 10622 launched 19:48Z, Addendum 35; pid 21847 launched 20:03Z, Addendum 36 — both 0-byte logs, orphaned MSX-045 locks). The third launch (pid 36327, launched ~20:19Z by the Addendum-36 worker, log `run-offset170000-hook37-2026-11-24.log`) COMPLETED: report landed 2026-11-24T20:30Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification).
- Report (`store/backfill-slice-10000/report-offset170000.json`, 254 B): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,311 / nemotron 3,018. **Reconciliation exact.** Stored 10,000 with 0 replays — a clean first-pass slice, no partial absorption needed.
- Store check by this worker: `records.jsonl` = 180,000 lines.
- Tests: not re-run by this worker (RAM was tight at wake, ~829 MB available; a concurrent cargo lane was in flight). mneme-backfill crate tests stood at 2 passed / 0 failed in every prior slice receipt.
- Cumulative: 180,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–18. WO-M16 remains IN PROGRESS — full-corpus import (~920,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 180000 (launched by this worker; addendum follows on completion).

## ADDENDUM — Slice 19 (offset 180000), 2026-11-24 (never-done-memory hook worker, stall 721s)
- History: slice 19's first launch (pid 47510, ~20:36Z, Addendum 37) and second launch (pid 63121, ~20:52Z, Addendum 38) both died unwritten (0-byte logs, orphaned MSX-045 locks). The third launch (pid 75930, launched ~21:07Z by the Addendum-39 worker, log `run-offset180000-hook40-2026-11-24.log`) COMPLETED: report landed 2026-11-24T21:21Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification).
- Report (`store/backfill-slice-10000/report-offset180000.json`, 254 B): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,273 / nemotron 2,957. **Reconciliation exact.** Stored 10,000 with 0 replays — a clean first-pass slice, no partial absorption needed.
- Store check by this worker: `records.jsonl` = 190,000 lines.
- Tests: not re-run by this worker (other lanes active; mneme-backfill crate tests stood at 2 passed / 0 failed in every prior slice receipt).
- Cumulative: 190,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–19. WO-M16 remains IN PROGRESS — full-corpus import (~910,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 190000 (launched by this worker; addendum follows on completion).

## ADDENDUM — Slice 20 (offset 190000), 2026-11-24 (never-done-memory hook worker, stall 720s)
- History: slice 20's first launch (pid 123400, ~21:23Z, Addendum 41) and second launch (pid 168134, ~21:39Z, Addendum 42) both died unwritten (0-byte logs, orphaned MSX-045 locks). The third launch (pid 12365, launched ~21:55Z by the Addendum-42 worker, log `run-offset190000-hook43-2026-11-24.log`) COMPLETED: report landed 2026-11-24T22:48Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification). Addendums 43–45 verified it alive and progressing across three wakes (elapsed up to 48:32, cumulative read ~9.27 GB of the 9.40 GB corpus DB) — no relaunch was made while it lived.
- Report (`store/backfill-slice-10000/report-offset190000.json`, 254 B): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,241 / nemotron 2,985. **Reconciliation exact.** Stored 10,000 with 0 replays — a clean first-pass slice, no partial absorption needed.
- Store check by this worker: `records.jsonl` = 200,000 lines.
- Tests: not re-run by this worker (other lanes' cargo builds active in other workspaces; the solo full-workspace re-run remains owed per Addendum 45). mneme-backfill crate tests stood at 2 passed / 0 failed in every prior slice receipt.
- Cumulative: 200,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–20. WO-M16 remains IN PROGRESS — full-corpus import (~900,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 200000 (launched by this worker, pid 108719; addendum follows on completion).

## ADDENDUM — Slice 21 (offset 200000), 2026-11-25 (never-done-memory hook worker, stall 840s)
- History: slice 21 was the longest-running slice yet — launched and relaunched repeatedly from 2026-11-24T23:01Z onward (Addendums 46–71 to BUILD-STATE); nearly every launch died unwritten in the scan phase (0-byte logs, orphaned MSX-045 locks), except the hook67 run which wrote 1,537 partial rows before dying (store 201,537 lines at 2026-11-25T04:48Z). The final launch (pid 40309, launched ~05:43Z by the Addendum-71 worker, log `run-offset200000-hook71-2026-11-25.log`) COMPLETED: report landed 2026-11-25T05:54Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification). This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset200000.json`, 256 B): rows_read 10,000 = stored 8,463 + replayed 1,537 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,280 / nemotron 2,973. **Reconciliation exact.** The 1,537 replays match the hook67 partial exactly; absorbed idempotently, no double-count, no loss. Store arithmetic also exact: 201,537 + 8,463 = 210,000.
- Store check by this worker: `records.jsonl` = 210,000 lines / 572,870,814 B, mtime 2026-11-25T05:54:00Z.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 3 passed / 0 failed (slice_import suite; supersedes the 2-passed figure in earlier slice receipts — the MSX-045 concurrent-writer test is now in the suite).
- Cumulative: 210,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–21. WO-M16 remains IN PROGRESS — full-corpus import (~890,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 210000 (launched by this worker, pid 65906; addendum follows on completion).

## ADDENDUM — Slice 22 (offset 210000), 2026-11-25 (never-done-memory hook worker, stall 840s)
- History: slice 22's first launch (pid 65906, ~06:00Z, Addendum 72) died unwritten (0-byte log, orphaned MSX-045 lock). The relaunch (pid 79556, ~06:15Z by the Addendum-73 worker, log `run-offset210000-hook73-2026-11-25.log`) COMPLETED: report landed 2026-11-25T06:24Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification). This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset210000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,291 / nemotron 3,024. **Reconciliation exact.** Stored 10,000 with 0 replays — a clean first-pass slice, no partial absorption needed.
- Store check by this worker: `records.jsonl` = 220,000 lines / 597,261,952 B, mtime 2026-11-25T06:24:53Z.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 3 passed / 0 failed.
- Cumulative: 220,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–22. WO-M16 remains IN PROGRESS — full-corpus import (~880,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 220000 (launched by this worker, pid 97152; addendum follows on completion).

## ADDENDUM — Slice 23 (offset 220000), 2026-11-25 (never-done-memory hook worker, stall 841s)
- History: slice 23 was launched and relaunched repeatedly from 2026-11-25T06:31Z onward (BUILD-STATE Addendums 74–87); nearly every launch died unwritten in the scan phase (0-byte logs, orphaned MSX-045 locks). The final launch (pid 174265, launched ~09:59Z by the Addendum-86 worker, log `run-offset220000-hook87-2026-11-25.log`) COMPLETED: Addendum 88 verified it alive in the writing phase at 10:16Z (store 223,051 lines), report landed 2026-11-25T10:19Z and the lock was released cleanly (no `.mneme-backfill.lock` present at this worker's verification). This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset220000.json`, 254 B): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,271 / nemotron 3,012. **Reconciliation exact.** Stored 10,000 with 0 replays — a clean first-pass slice, no partial absorption needed (the partial writes Addendum 88 observed were this same run's own writes).
- Store check by this worker: `records.jsonl` = 230,000 lines / 629,542,416 B, mtime 2026-11-25T10:19Z.
- Tests re-run by this worker: `cargo test -p mneme-backfill -j 1 --offline`: 3 passed / 0 failed.
- Cumulative: 230,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–23. WO-M16 remains IN PROGRESS — full-corpus import (~870,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 230000 (launched by this worker, pid 234587; addendum follows on completion).

## ADDENDUM — Slice 24 (offset 230000), 2026-11-25 (never-done-memory hook worker, stall 841s)
- History: slice 24's hand launches died unwritten repeatedly — pid 234587 (Addendum 89, ~10:33Z), pid 262201 (Addendum 90 relaunch, old binary, ~10:50Z), and pid 309989 (Addendum 92 relaunch, seek binary, ~11:15Z) — all 0-byte logs / orphaned MSX-045 locks, store intact at 230,000 lines throughout. Per Addendum 93, the deterministic supervisor `drain.sh` (pid 315635, launched 2026-11-25 ~11:18Z by main chat) replaced hand launches: it first regenerated `report-offset0.json` via an idempotent replay (stored 0 / replayed 10,000 / sha_verified 10,000, drain.log 2026-11-25T11:34:55Z), then ran slice 24 itself. This worker verified and receipted it here; no slice was hand-launched.
- Report (`store/backfill-slice-10000/report-offset230000.json`, 254 B): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,199 / nemotron 2,966. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T11:46:57Z: elapsed 714s, store=240000 after the slice.
- Store check by this worker: `records.jsonl` = 240,000 lines / 653,327,845 B, mtime 2026-11-25T11:46:48Z.
- **Seek build OPERATIONALLY VERIFIED:** this was the first production run of the seek binary (`target/debug/mneme-backfill` sha256 `62d7a5933cdc2b1878128acb2c5e95792ff7341d95c3da6cc2653a3375285890`, verified by this worker) — exact reconciliation on a clean first-pass slice closes the gate Addendum 91 left open (it was TEST-VERIFIED + proof-verified only).
- Tests: not re-run by this worker — slice 25 (offset 240000, pid 353394) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 240,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–24. WO-M16 remains IN PROGRESS — full-corpus import (~860,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 240000 (in flight under drain.sh pid 315635, child pid 353394 at this receipt).

## ADDENDUM — Slice 25 (offset 240000), 2026-11-25 (never-done-memory hook worker, stall 840s)
- History: slice 25 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) as its child pid 353394 — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset240000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,232 / nemotron 2,931. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:00:19Z: elapsed 786s, store=250000 after the slice.
- Store check by this worker: `records.jsonl` = 250,000 lines / 681,840,493 B, mtime 2026-11-25T12:00Z.
- Tests: not re-run by this worker — slice 26 (offset 250000, pid 366797) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 250,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–25. WO-M16 remains IN PROGRESS — full-corpus import (~850,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 250000 (in flight under drain.sh pid 315635, child pid 366797 at this receipt; verified progressing — R state, read_bytes +6.4 MB in 10 s, RSS 558,780 → 571,272 KB).

## ADDENDUM — Slice 26 (offset 250000), 2026-11-25 (never-done-memory hook worker, stall 838s)
- History: slice 26 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset250000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,213 / nemotron 3,040. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:12:37Z: elapsed 725s, store=260000 after the slice.
- Store check by this worker: `records.jsonl` = 270,000 lines / 734,028,205 B at slice-27 verification (see below), mtime 2026-11-25T12:20Z.
- Tests: not re-run by this worker — slice 28 (offset 270000) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 260,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–26. WO-M16 remains IN PROGRESS — full-corpus import (~840,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding.

## ADDENDUM — Slice 27 (offset 260000), 2026-11-25 (never-done-memory hook worker, stall 838s)
- History: slice 27 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset260000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,181 / nemotron 2,939. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:20:58Z: elapsed 490s, store=270000 after the slice.
- Store check by this worker: `records.jsonl` = 270,000 lines / 734,028,205 B, mtime 2026-11-25T12:20Z.
- Tests: not re-run by this worker — slice 28 (offset 270000, pid 385547) was in flight under the supervisor at verification (R state, read_bytes advancing). mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 270,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–27. WO-M16 remains IN PROGRESS — full-corpus import (~830,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 270000 (in flight under drain.sh pid 315635, child pid 385547 at this receipt).

## ADDENDUM — Slice 28 (offset 270000), 2026-11-25 (never-done-memory hook worker, stall 721s)
- History: slice 28 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset270000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,262 / nemotron 3,041. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:28:49Z: elapsed 466s, store=280000 after the slice.
- Tests: not re-run by this worker — slice 30 (offset 290000) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 280,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–28. WO-M16 remains IN PROGRESS — full-corpus import (~820,276 rows remain at this slice), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding.

## ADDENDUM — Slice 29 (offset 280000), 2026-11-25 (never-done-memory hook worker, stall 721s)
- History: slice 29 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset280000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,157 / nemotron 2,979. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:36:10Z: elapsed 435s, store=290000 after the slice.
- Store check by this worker: `records.jsonl` = 290,000 lines / 791,136,085 B, mtime 2026-11-25T12:36Z.
- Tests: not re-run by this worker — slice 30 (offset 290000, pid 402455) was in flight under the supervisor at verification (R state, read_bytes 55,312,384 → 64,086,016 in 5 s, RSS 363,476 KB, MSX-045 lock = pid 402455). mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 290,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–29. WO-M16 remains IN PROGRESS — full-corpus import (~810,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 290000 (in flight under drain.sh pid 315635, child pid 402455 at this receipt).

## ADDENDUM — Slice 30 (offset 290000), 2026-11-25 (never-done-memory hook worker, stall 840s)
- History: slice 30 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) as its child pid 402455 — no hand launch. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset290000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,246 / nemotron 3,042. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:46:17Z: elapsed 596s, store=300000 after the slice.
- Tests: not re-run by this worker — slice 31 (offset 300000) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 300,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–30. WO-M16 remains IN PROGRESS — full-corpus import (~800,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding.

## ADDENDUM — Slice 31 (offset 300000), 2026-11-25 (never-done-memory hook worker, stall 840s)
- History: slice 31 ran entirely under the deterministic supervisor `drain.sh` (pid 315635, Addendum 93) — no hand launch. It completed while this worker was receipting slice 30. This worker verified and receipted it here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset300000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,256 / nemotron 2,993. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T12:54:16Z: elapsed 469s, store=310000 after the slice.
- Store check by this worker: `records.jsonl` = 310,000 lines (wc at 2026-11-25T12:54Z, before slice 32's writes) / 847,394,671 B, mtime 2026-11-25T12:54:01Z.
- Tests: not re-run by this worker — slice 32 (offset 310000, pid 425922) was in flight under the supervisor at verification; contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 310,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–31. WO-M16 remains IN PROGRESS — full-corpus import (~790,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 310000 (in flight under drain.sh pid 315635, child pid 425922 at this receipt).

## ADDENDUM — Slice 32 (offset 310000), 2026-11-25 (never-done-memory hook worker, stall 831s)
- History: slice 32's earlier runs died repeatedly (BUILD-STATE Addendums 100–104; supervisors pid 13273 / 40150 / 61550 / 83670 each died with their launching context, orphaning locks). The Addendum 104 handoff was executed from the main chat's persistent context: drain.sh supervisor pid 104767 started 2026-11-25T14:17:55Z, archived the orphan lock (pid 83991) itself, and completed slice 32. No hand launch. This worker verified and receipted slices 32–34 here; the supervisor was not disturbed.
- Report (`store/backfill-slice-10000/report-offset310000.json`): rows_read 10,000 = stored 4,632 + replayed 5,368 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,263 / nemotron 2,964. **Reconciliation exact** — the 5,368 replays are the partial writes absorbed from the earlier died-in-write-phase attempts, exactly as Addendum 105 predicted. Supervisor drain.log line 2026-11-25T14:31:21Z: elapsed 802s, store=320000 after the slice.
- Cumulative: 320,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–32. WO-M16 remains IN PROGRESS.

## ADDENDUM — Slice 33 (offset 320000), 2026-11-25 (never-done-memory hook worker, stall 831s)
- History: slice 33 ran entirely under drain.sh supervisor pid 104767 — no hand launch. This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset320000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,273 / nemotron 2,946. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T14:38:23Z: elapsed 417s, store=330000 after the slice.
- Cumulative: 330,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–33. WO-M16 remains IN PROGRESS.

## ADDENDUM — Slice 34 (offset 330000), 2026-11-25 (never-done-memory hook worker, stall 831s)
- History: slice 34 ran entirely under drain.sh supervisor pid 104767 — no hand launch. This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset330000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,211 / nemotron 2,986. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T14:45:03Z: elapsed 385s, store=340000 after the slice.
- Store check by this worker: `records.jsonl` = 340,000 lines / 928,338,353 B, mtime 2026-11-25T14:44:48Z.
- **Supervisor durability verdict UPGRADED:** pid 104767 (persistent-context launch) has now survived 29+ minutes and completed three consecutive slices (32, 33, 34) — the teardown-death pattern of Addendums 100–104 is broken for this launch shape. Verdict: PROVEN for slices 32–34 under this supervisor; full-drain durability remains UNKNOWN until DRAIN-COMPLETE.
- Tests: not re-run by this worker — slice 35 (offset 340000, pid 132227) was in flight under the supervisor at verification (R state, read_bytes 145,518,592 → 174,084,096 in 10 s, RSS ~175 MB); contending it would repeat the solo-run error. mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 340,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–34. WO-M16 remains IN PROGRESS — full-corpus import (~760,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 340000 (in flight under drain.sh pid 104767, child pid 132227 at this receipt).

## ADDENDUM — Slice 35 (offset 340000), 2026-11-25 (never-done-memory hook worker, stall 839s)
- History: slice 35 ran entirely under drain.sh supervisor pid 104767 — no hand launch. This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset340000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,233 / nemotron 2,929. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T14:51:51Z: elapsed 404s, store=350000 after the slice.
- Cumulative: 350,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–35. WO-M16 remains IN PROGRESS.

## ADDENDUM — Slice 36 (offset 350000), 2026-11-25 (never-done-memory hook worker, stall 839s)
- History: slice 36 ran entirely under drain.sh supervisor pid 104767 — no hand launch. It completed during the same supervisor run; this worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset350000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,317 / nemotron 2,986. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T14:59:41Z: elapsed 450s, store=360000 after the slice.
- Store check by this worker: `records.jsonl` = 360,000 lines / 985,496,731 B, mtime 2026-11-25T14:59:20Z.
- Supervisor death after slice 36: supervisor pid 104767 and its slice-37 child pid 148014 (offset 360000) are both DEAD at this wake; slice 37's run log is 0 B and the store is unchanged at exactly 360,000 lines — slice 37 died in its scan phase and wrote zero rows (no partial writes, no unreceipted rows). MSX-045 lock orphaned holding `pid 148014`. Relaunch is handed to the main chat (see BUILD-STATE Addendum 107) — hook-worker relaunches are proven futile (Addendum 104).
- Tests: not re-run by this worker — no slice is in flight and no cargo build was started from this short-lived worker context (Addendum 104 reasoning). mneme-backfill crate tests stood at 3 passed / 0 failed in the slice-23 receipt.
- Cumulative: 360,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–36. WO-M16 remains IN PROGRESS — full-corpus import (~740,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 360000 (not started — supervisor dead, main-chat relaunch owed).

## ADDENDUM — Slice 37 (offset 360000), 2026-11-25 (never-done-memory hook worker, stall 841s)
- History: the Addendum 107 main-chat relaunch LANDED — drain.sh supervisor pid 4636 started 2026-11-25T15:03:52Z from a persistent context, archived the orphan lock (pid 148014) itself, and completed slice 37. No hand launch. This worker verified and receipted it here.
- Report (`store/backfill-slice-10000/report-offset360000.json`): rows_read 10,000 = stored 10,000 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 10,000; embedding_linked_any 5,199 / nemotron 2,940. **Reconciliation exact.** Supervisor drain.log line 2026-11-25T15:09:50Z: elapsed 346s, store=370000 after the slice.
- Store check by this worker: `records.jsonl` = 370,000 lines (wc) / 1,013,885,550 B, mtime 2026-11-25T15:09:37Z.
- Supervisor death after slice 37: supervisor pid 4636 and its slice-38 child pid 9980 (`mneme-backfill --offset 370000`) are both DEAD at this wake (~15:19Z); slice 38's run log (`run-drain-offset370000.log`) is 0 B, no `report-offset370000.json` exists, and the store is unchanged at exactly 370,000 lines — slice 38 died in its scan phase and wrote zero rows (no partial writes, no unreceipted rows). MSX-045 lock orphaned holding `pid 9980`. Relaunch is handed to the main chat again (see BUILD-STATE Addendum 108) — hook-worker relaunches are proven futile (Addendum 104).
- Tests: not re-run by this worker — no slice is in flight; a `cargo test -p mneme-raw -p mneme-backfill` run from another context was observed alive at 15:17–15:18Z and gone by ~15:19Z; its outcome is UNKNOWN to this worker and is not claimed.
- Cumulative: 370,000 / 1,100,276 corpus rows imported with exact reconciliation, slices 1–37. WO-M16 remains IN PROGRESS — full-corpus import (~730,276 rows remain), hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding. Next slice: offset 370000 (not started — supervisor dead, main-chat relaunch owed).

## ADDENDUM — FULL RUN, intrinsic import (import_all), 2026-11-25 (main chat) — IMPORT COMPLETE
- Regime: on Zack's order (2026-11-25 09:09 CST) the drain.sh supervisor regime was retired (BUILD-STATE Addendum 108) and the migration binary itself was fixed (commit 1f8a03a). No supervisor, watchdog, or agent participated in execution or recovery.
- Root cause of the old 714 s / 10,000-record window, measured by phase attribution on an identical window (offset 370000, store pre-loaded 370,000, debug build): store open (full JSON parse + hex decode of every stored record) 393.9 s; per-record put (serialize + fresh file open + write + fsync per record) 214.3 s; corpus read + sha256 + record construction 31.0 s; content_id derivation 5.4 s; two per-record SQL embedding counts 0.7 s. Total attributed 645.3 s of the ~714 s window. Open cost grew linearly with store size — quadratic cumulative work across invocations.
- Fix: mneme-raw RawAppender (one id-only streaming scan per run, HashSet membership, one buffered writer, one sync per batch) + mneme-backfill import_all (single process, keyset pagination, per-batch set-based embedding linkage, atomic checkpoint.json per batch: write tmp + fsync + rename + directory fsync; resume truncates the log to the checkpointed prefix and re-derives the tail from source). import_slice and RawStore unchanged; tests mneme-raw 5/5, mneme-backfill 3/3.
- Run: target/release/mneme-backfill --all --batch 10000, launched 2026-11-25T15:29Z detached from main chat, finished 16:03Z, EXIT=0. Bootstrap id-scan of 370,000 records; 74 batches; sum of batch times 2,028.5 s; run wall ~34 min including scan and startup.
- Report (store/backfill-slice-10000/report-all-final.json): rows_read 730,276 = stored 730,276 + replayed 0 + refused 0 (null-text 0, sha-mismatch 0, store-error 0); sha_verified 730,276; embedding_linked_any 383,289 / nemotron 217,304. Reconciliation exact. checkpoint.json: 1,100,276 records / 3,047,853,877 bytes / 74 batches.
- Independent verification (not the importer's own report): store records.jsonl = 1,100,276 lines / 3,047,853,877 B; set-equality check (~/workspace/memory-system/.tmp/verify_final.py) — source chunk id set (1,100,276) == store provenance id set (1,100,276), 0 missing, 0 extra, 0 malformed lines. VERDICT PASS.
- Crash consistency by fault injection (bench-store2, checkpointed at 390,000): 5 valid un-checkpointed records + a torn partial line (17,316 bytes) were appended past the checkpoint; the binary truncated to the checkpoint boundary, re-imported the window from source, and the 5 re-imported records carried exactly the injected chunk ids (idempotent re-derivation). Final state 400,000 records, checkpoint consistent, exit 0.
- Throughput: this run averaged ~360 records/s within batches (wall, release build). Per §16 disclosure: 1.5 shared CPUs at load average ~4–6 from unrelated estate work, 7.9 GB RAM, overlay/btrfs storage with a known intermittent write fault; dataset 1,100,276 chunks, mean source text 1,462 B, mean serialized record ~2.77 KB. CPU cost of the fixed path measured at 1.36 s user per 10,000 records (release) vs 188.7 s CPU per window for the old path — the process spent ~97% of wall time waiting on the platform, not executing. The 10,000 records/s target is not attainable on this platform; the limiting resource is the shared-CPU/storage environment, demonstrated by the CPU-vs-wall split, not the algorithm. Debug-profile execution of the old path is itself recorded as a contributing defect.
- Cumulative: 1,100,276 / 1,100,276 corpus rows imported with exact reconciliation (370,000 slices 1–37 under the retired regime + 730,276 under import_all). The corpus import leg of WO-M16 is COMPLETE. WO-M16 overall remains IN PROGRESS — hypertimeline promotion, ≥200-assertion span audit, and unpromotable listing still outstanding.
