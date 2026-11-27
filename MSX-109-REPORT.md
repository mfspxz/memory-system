# MSX-109 — report

Order (QUEUE-NEXT-1000 Wave 5): "Rail token fuzz: property
tests over token parse/validate — mutations, truncations,
type swaps — no panics, every refusal a typed RailError."

Acceptance (verbatim): "fuzz run completes with 0 panics;
every rejection is a typed RailError."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. Blocker found on inspection: the rail had
NO token parser — tokens were constructed in-process as
already-typed structs, so there was nothing to fuzz. The
parser is part of this order's work.

What was built (crates/mneme-rail): `pub fn parse_token(
bytes: &[u8]) -> Result<TokenClaims, RailError>` — a
strict TOKEN-CONTRACT-v1 parser (Amendment §A5.3 shape
{v, sub, caps, iat, exp, jti, single_use, aud}): invalid
UTF-8, invalid JSON, non-object roots, missing fields,
wrong types, unknown fields, and failed claim validation
all return `RailError::Invalid`. The field validation is
shared with chain rebuild (`validate_token`), so a token
that parses is exactly a token the rebuild would accept.

Evidence:

- `cargo test -j 1 --offline -p mneme-rail --test rail_token_fuzz`
  → 1 passed. Deterministic xorshift corpus (fixed seed):
  the valid token plus 4,000 byte mutations, 4,000
  truncations, 2,000 random buffers, 2,000 targeted
  sabotages (version flips, type swaps, negative and
  overflow numbers, duplicate keys, unknown fields,
  missing fields).
- Printed tally: "fuzz: 12021 inputs, 151 accepted, 11870
  typed Invalid refusals, 0 panics". The 151 accepts are
  mutations inside string byte ranges that yield a
  different but still contract-valid token — each one is
  re-serialized and re-parsed to prove parser idempotence.

Verdict: EXECUTED. TEST-VERIFIED.
