# MSX-112 — report

Order (QUEUE-NEXT-1000 Wave 5): "Kill-mid-append drill:
SIGKILL the writer mid-append, restart, and show the
chain either holds the complete envelope or rejects the
torn tail — never a silent half-state."

Acceptance (verbatim): "after restart both scopes' chains
verify and no half-written token is redeemable."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. The drill rides on the MSX-110 interlock:
the lock file a killed process leaves behind is recovered
by pid-liveness (renamed aside), and every open rebuilds
from the on-disk chains only.

What was built: helper binary `rail-hammer` (issue →
redeem cycles against one store, prints each completed
cycle, writes its next token to a side file BEFORE
redeeming it) and the drill test
`crates/mneme-rail/tests/rail_kill_drill.rs`.

Evidence:

- `cargo test -j 1 --offline -p mneme-rail --test rail_kill_drill`
  → 1 passed, five consecutive runs 2026-11-24. Each run:
  hammer SIGKILLed after 6 completed cycles; on disk both
  scopes' files split into complete envelopes plus at
  most a torn tail; the complete prefixes verify
  (`verify_chain_with`); after restart both scopes'
  chains verify; the last token's probe returns Replay
  carrying the original first_seen_ms (its redemption had
  committed) — never a half-written redeemable token.
- Shell-level drill, 8 additional kills at randomized
  200–600 ms delays: no torn envelope lines in any run
  (appends land whole at these sizes on this filesystem);
  one run caught a genuine MID-ISSUANCE kill — scope-alpha
  held 11 envelopes to scope-beta's 10 (the kill landed
  between the two scopes' appends of one issuance). The
  store was then reopened by `rail-redeem-once`: chains
  accepted, probe answered REPLAY with the original
  record (first_seen_ms 1795536324748, presentations 2) —
  a consistent verdict, not a half-state.

Verdict: EXECUTED. TEST-VERIFIED (5 automated drill runs
+ 8 shell kills, one mid-issuance).
