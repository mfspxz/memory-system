# MSX-117 — Review a 50-item sample of consolidation lesson candidates

- Order: QUEUE-NEXT-1000 Q0111 · MSX-117 (Memory System, expansion wave 1)
- Acceptance (verbatim): "accept/reject counts recorded per candidate with reasons."
- Verdict: **BLOCKED** — the candidate set this order reviews does not exist (exact missing input below).
- Executed: 2026-11-24, queue-exec wave-5 part-B lane.

## Live-status re-check (2026-11-24 ~06:30–07:20 PST)

- Board mirror `~/workspace/notion-board/extract/rows_*.jsonl`: MSX-117 Status=QUEUED.
- Ledger `~/ledger/*.jsonl`: no MSX-117 entry.

## Why blocked — the exact missing input

The 50-item sample is drawn from the lesson candidates emitted by MSX-116's
consolidation run over the fully backfilled corpus. That run is BLOCKED
(see `MSX-116-REPORT.md`): the backfill store stands at 160,000 of
1,100,276 rows, no assertion store exists over the backfilled corpus, and
no full-corpus consolidation pass has run — so the full-corpus candidate
queue (`review-queue.jsonl` entries of kind `lesson_candidate` from that
run) contains **0 items from the subject run**. There is nothing to sample.

Reviewing candidates from WO-M14's fixture-scale acceptance runs instead
would not satisfy the acceptance as written: those candidates are test
fixtures, not the consolidation output this order reviews, and recording
accept/reject verdicts on them would mislabel fixture data as the
full-corpus review.

## What would unblock

MSX-116 executes (backfill complete at 1,100,276 rows with exact
reconciliation → promotion into assertions → consolidation pass). If that
run emits ≥50 lesson candidates, this order samples 50 and records
per-candidate accept/reject with reasons; if it emits fewer, the sample
size itself becomes the recorded finding and this order re-scopes on the
actual count rather than inventing candidates.
