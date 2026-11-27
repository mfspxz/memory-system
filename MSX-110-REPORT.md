# MSX-110 — report

Order (QUEUE-NEXT-1000 Wave 5): "Single-use race drill:
two processes redeem the same single-use token
simultaneously against one store; exactly one may
succeed, the other gets Replay."

Acceptance (verbatim): "exactly 1 success and 1 Replay
refusal carrying the original record."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. Blocker found on inspection: the rail was
single-process — chain appends re-read the in-process
chain head, so two processes against one store would
fork the hash chain, and the single-use seal lived only
in process memory. The interlock is part of this order's
work and is shared with MSX-108/112/114.

What was built (crates/mneme-rail):

- A store-wide lock file (`rail.lock`, created with
  create_new; stale-pid recovery renames the dead file
  aside — no delete-class operations anywhere, per the
  workspace guard). `adjudicate`, `redeem`, `promote`,
  and `write_checkpoint` hold it for their whole
  decide-and-append critical section.
- Under the lock, every entry point first reloads:
  chains are reopened from disk (fresh heads, fresh
  seals) and state is rebuilt before deciding. A second
  process therefore always sees the first process's
  committed redemption seal.
- Helper binary `rail-redeem-once` (one open → one redeem
  → one verdict line) so the drill runs as two real OS
  processes.

Evidence:

- `cargo test -j 1 --offline -p mneme-rail --test rail_race`
  → 1 passed. Two `rail-redeem-once` processes spawned
  back-to-back against one store with the same
  single-use token: outcomes are exactly {OK, REPLAY};
  the REPLAY line carries the original first_seen_ms,
  and the OK process's recorded first_seen_ms equals it.
- Regression: pre-existing rail suites still pass with
  the lock in place (rail_acceptance 9/9,
  rail_persistence 3/3).

Verdict: EXECUTED. TEST-VERIFIED (two-process drill).
