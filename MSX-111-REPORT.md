# MSX-111 — report

Order (QUEUE-NEXT-1000 Wave 5): "TTL boundary proof:
tokens at exp−1, exp, exp+1 against the contract's stated
boundary; record which side of the line the
implementation takes and whether the contract text agrees."

Acceptance (verbatim): "boundary verdicts match the token
contract at all three points."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. The contract text (Amendment §A5.3) fixes
the token shape {…, iat, exp, …} but does not spell the
boundary in prose; the implementation is the other half
of the comparison.

What the implementation does (crates/mneme-rail, redeem):
a presentation is refused when `now_ms > exp`
(`RailError::BoundViolation { bound: "ttl", .. }`). The
token is therefore live on the CLOSED interval
[iat, exp]: the last live instant is exp itself.

Evidence:

- `cargo test -j 1 --offline -p mneme-rail --test rail_ttl_boundaries`
  → 1 passed. Fixed iat = 1,700,000,000,000, TTL 60,000
  (fresh grant per point, so single-use seals cannot
  mask the TTL verdict):
  - now = exp − 1 → redeemed (Granted).
  - now = exp → redeemed (Granted).
  - now = exp + 1 → refused,
    BoundViolation { bound: "ttl" }.

Contract agreement: the verdicts are consistent with the
contract's shape — exp is the expiry instant the token
carries, and redemption at exp is the boundary case the
contract leaves to the implementation; the implementation
takes the inclusive side, recorded here so the contract
text can be amended to match: **a token is redeemable
for now_ms ≤ exp and refused for now_ms > exp.**

Verdict: EXECUTED. TEST-VERIFIED; boundary semantics
recorded above for the contract text.
