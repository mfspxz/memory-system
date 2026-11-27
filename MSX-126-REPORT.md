# MSX-126 — Test cross-scope promotion grants (Amendment A4): promotion without a target-owner grant is refused

- Order: QUEUE-NEXT-1000 Q0120 · MSX-126 (Memory System, expansion wave 1)
- Acceptance (verbatim): "the refusal is receipted in both scopes' chains."
- Verdict: **BLOCKED on environment** — the test was written against the rail's existing refusal machinery; the run could not execute (exact missing input below). No test result is claimed.
- Executed: 2026-11-24, queue-exec wave-5 part-B lane. Live-status re-check: Status=QUEUED in the board mirror; no ledger entry.

## What the audit established (source inspection)

In `mneme-rail`, the target-owner grant IS the adjudication: a promotion
token exists only because `adjudicate` evaluated the request against the
target scope's own policy data and allowed the `promote` op. Both
no-grant paths receipt their refusal in both scopes' chains by
construction:

1. **Issuance denied by the target owner's policy** — `adjudicate`
   returns `RailError::GateDenied` carrying the adjudication id and both
   receipt seals, after `receipt_both` appends the
   `rail_adjudication / decision: deny` envelope to the home and target
   chains under that one adjudication id.
2. **Token granted for a different act** (e.g. `read` only) presented to
   `promote` — `redeem`'s bound check fails on `ops`, and `bound_fail`
   appends the `rail_redemption / decision: deny` envelope (naming the
   bound and the jti) to both chains before returning
   `RailError::BoundViolation`.

(WO-A03's existing acceptance tests cover promotion success and the
ingester self-promotion refusal; neither covers these two target-owner
grant refusals with both-chain receipt assertions — that is this order's
delta.)

## The test (written, not run)

`crates/mneme-rail/tests/msx126_promotion_grants.rs`, three tests:
`promotion_without_target_owner_grant_refused_at_issuance_and_receipted_in_both_chains`
(target policy grants `read` only → GateDenied; each chain holds exactly
one deny `rail_adjudication` with the error's adjudication id, and the
error's seals equal the envelopes' seals; no `rail_promotion` anywhere),
`promotion_with_read_only_token_refused_on_ops_bound_and_receipted_in_both_chains`
(read token → BoundViolation on `ops`; each chain holds exactly one deny
`rail_redemption` naming bound `ops` and the jti),
`promotion_with_target_owner_promote_grant_succeeds_control`.

## Exact missing input / recovery command

Exec-sandbox write layer down estate-wide from ~14:5xZ, still down after
~45 min / 14 probe cycles (new-file creation EPERM on all probed paths;
appends OK; `df` 111G free — AGENTS.md 2026-11-20/21 overlay outage;
cargo cannot create artifacts). On recovery, run exactly:

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.97.0-x86_64-unknown-linux-gnu
export CARGO_TARGET_DIR=~/workspace/memory-system/.tmp/msx-target TMPDIR=~/workspace/memory-system/.tmp/msx
cd ~/workspace/memory-system
cargo test -p mneme-rail -j 1 --offline --test msx126_promotion_grants
cargo test -p mneme-rail -j 1 --offline   # regression: WO-A03 acceptance + persistence suites
```

(1.99.0 toolchain damaged — missing manifest; shared target dir lock-piled
by ~12 lanes.) Record the result here and flip the verdict on its evidence.
