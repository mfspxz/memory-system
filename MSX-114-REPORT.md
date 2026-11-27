# MSX-114 — report

Order (QUEUE-NEXT-1000 Wave 5): "Presentations drift
bound: WO-FIX-4 named presentations a lower bound across
restarts. Quantify the drift over N restarts and state
the bound in the receipt."

Acceptance (verbatim): "presentations lower-bound drift
quantified over 10 restart cycles (WO-FIX-4 named
residual)."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. WO-FIX-4's residual, verbatim: "`presentations`
is a lower bound across restarts. Refused replays were
never receipted… a rebuilt registration counts receipted
presentations plus in-process ones."

Method: `crates/mneme-rail/tests/rail_drift.rs`. One
single-use token is redeemed once (receipted, sealed).
The store is then reopened 10 times; at each cycle the
rebuilt registration is compared to the ground truth (1
receipted presentation), the token is presented again,
and the refusal must be Replay carrying the ORIGINAL
first_seen_ms and a presentations count that never drops
below the truth.

Evidence:

- `cargo test -j 1 --offline -p mneme-rail --test rail_drift`
  → 1 passed.
- Printed bound, all 10 cycles identical: "cycle N:
  rebuilt presentations 1 (truth 1), replay refused with
  first_seen_ms 1790000060000".
- **The bound, stated:** across restarts the rebuilt
  presentations count for a token equals its RECEIPTED
  presentations exactly; refused replays are never
  receipted, so they are never counted — the drift after
  N restarts is exactly N uncounted refused presentations
  (one per cycle here), the count itself never inflates
  and never drops, and first_seen_ms is invariant. The
  lower bound is tight for receipted history and loses
  precisely the unreceipted refusals — no more, no less.

Verdict: EXECUTED. TEST-VERIFIED (10 restart cycles).
