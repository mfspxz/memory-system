# MSX-118 — Prove consolidation mutates links only over the full store

- Order: QUEUE-NEXT-1000 Q0112 · MSX-118 (Memory System, expansion wave 1)
- Acceptance (verbatim): "before/after diff of assertion states == 0 changes; link additions counted separately."
- Verdict: **BLOCKED** — the proof is defined over the full store, which does not exist yet (exact missing input below).
- Executed: 2026-11-24, queue-exec wave-5 part-B lane.

## Live-status re-check (2026-11-24 ~06:30–07:20 PST)

- Board mirror `~/workspace/notion-board/extract/rows_*.jsonl`: MSX-118 Status=QUEUED.
- Ledger `~/ledger/*.jsonl`: no MSX-118 entry.

## Why blocked — the exact missing input

The acceptance's subject is "the full store": the assertion store over the
fully backfilled corpus (1,100,276 rows). That store does not exist:

- backfill store counted by this lane at **160,000 / 1,100,276** raw records
  (slice 17, offset 160000, unlanded; last recorded runner not alive at
  check time; chain owned by the WO-M16 lane, single-writer);
- hypertimeline promotion of backfilled records into assertions has not
  run for any band, so there are **0 backfill-derived assertions** whose
  states could be diffed.

A before/after state diff computed over any other store (a fixture, the
bench's per-scenario spines) would not be the acceptance's evidence.

## Supporting evidence (not the acceptance — the property at fixture scale)

The links-only property is structural in `mneme-consolidate` and is
already test-proven at WO-M14 scale: the pass files only link assertions
(predicates `contested` / `duplicate_of`, state Claimed, citing its own
raw records) and queue entries; it never supersedes, demotes, or
re-states a target assertion (crate docs + WO-M14 receipt, TEST-VERIFIED
per BUILD-STATE Census 2; the WO-M17 #18 poisoning leg through
consolidation HELD). MSX-115's run (this wave) re-exercises the pass over
all 12 Blind-Estate v1 scenario spines. None of that substitutes for the
full-store diff this order names.

## What would unblock

Same chain as MSX-116: WO-M16 completes (1,100,276 rows, exact
reconciliation) → promotion produces the full assertion store → snapshot
every assertion's state, run the consolidation pass, diff: state changes
must be 0 and link additions (new `contested`/`duplicate_of` assertions)
counted separately in the re-issued report.
