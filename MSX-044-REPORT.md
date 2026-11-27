# MSX-044 — Author of the unreceipted slice-4 partial writes (7,842 records)

- Order: Q0045 · MSX-044 (QUEUE-NEXT-1000 wave 2), Memory System
- Acceptance (verbatim): "report names the process/session from eventd outbox + ledger correlation, or states UNKNOWN with every searched surface listed."
- Investigated: 2026-11-24 (queue-exec partD lane)
- **Verdict: UNKNOWN** — no searched surface names the process/session that wrote the 7,842 partial records. Every surface that *does* speak about the episode states the author was unknown at the time, and the correlation below adds no attribution.

## The episode (what is proven)

- Slice 3 (offset 20000) completed and was ledgered at 2026-11-23T16:02:28Z (ledger seq 17724, actor `lucidota-hook-never-done-memory`): store `records.jsonl` = 30,000 lines.
- At the slice-4 wake (~16:37Z), the store held **37,842 lines** — 7,842 records beyond the slice-3 total — with **no report file and no ledger entry** for the extra records (BUILD-STATE.md Addendum 4; WO-M16-RECEIPT.md slice-4 addendum).
- The receipted slice-4 run (offset 30000, ledger seq 17740, 2026-11-23T16:36:18Z, actor `lucidota-hook-never-done-memory`, exit 0 in 299 s) reported rows_read 10,000 = stored 2,158 + **replayed 7,842** + refused 0: the partial writes were exactly the first 7,842 records of the offset-30000 range, absorbed idempotently. No double-count, no loss.
- Therefore the partial run happened in the window **2026-11-23T16:02:28Z – ~16:36Z**, used the same `mneme-backfill` importer against the same store and offset range, and died (or was killed) before writing a report or a ledger entry. Slice 1 shows the same failure shape (a first run stalled mid-import at 4,548 records, no report), but that is pattern evidence only — it does not name this run's author.

## Surfaces searched

1. **eventd outbox** — `~/workspace/eventd/state/events.jsonl` (44,131 lines, present): full-text scan for `backfill` / `mneme` / `never-done-memory` / `slice` returned **0 hits** — eventd carries no backfill or memory-hook watch events at all. Window scan 2026-11-23T15:40Z–16:39Z: only `resource-governor` (30), `cancan-data` (9), `capreg-sock` (1), `keeper-guard` (1) events; nothing memory-related.
2. **Ledger** — `~/ledger/*.jsonl`: targeted search for slice-4 / offset 30000 / 7,842 in backfill context returned 11 entries. They ledger slice 3 (seq 17724, 16:02:28Z), the receipted slice-4 run (seq 17740, 16:36:18Z), and later slices — **no entry records starting or running the partial**. The seq-17740 entry itself calls it "an unreported partial run".
3. **BUILD-STATE.md** — `~/workspace/memory-system/BUILD-STATE.md`, Addendum 4 (slice 4) and Census-2 anomaly register: states verbatim "an unreported partial run of the offset-30000 range (author unknown)".
4. **WO-M16 receipt** — `~/workspace/memory-system/WO-M16-RECEIPT.md`, slice-4 addendum: "an unreported partial run of this same offset range, absorbed idempotently here… Its author is **unknown** from the records checked."
5. **Backfill store directory** — `~/workspace/memory-system/store/backfill-slice-10000/`: `report-offset30000.json` exists but its mtime (2026-11-23 16:35:25Z) is the receipted run's report; **no `run-offset30000*.log` exists** (later slices left run logs; slice 4's partial left none). No lock files, pid files, or other artefacts from the partial run.

## Conclusion

**Author: UNKNOWN.** The partial writer left no ledger entry, no eventd event, no report, and no run log on any surface above. The only attribution the records support is behavioural: an idempotent `mneme-backfill` run of offset 30000 that stopped after 7,842 of 10,000 records, sometime between the slice-3 receipt (16:02:28Z) and the slice-4 wake (~16:36Z) on 2026-11-23. MSX-045's single-writer ownership lock (landed with this wave) makes the next such episode attributable by construction: the lock file records the holding pid.
