# WO-FIX-4 — Persistent Rail Redemption State (M17 attack #17: token double-spend)

**Status: DONE — attack #17 verdict moves PARTIAL → HELD (with named residuals, below).**

## Problem (M17 #17, ledger seq 17539)

`mneme-rail`'s issued-token map and org-034 seal registry were process
memory only. `Rail::new` never rebuilt either from the persisted
per-scope receipt chains, so after a restart **every** outstanding
token — spent or not — redeemed as `UnknownToken`. Double-spend
protection held by amnesia: fail-closed, but legitimate single-use
tokens (TOKEN-CONTRACT-v1, `jti` = grant handle id) could not survive
a restart, and the redemption state could not be audited. The M17
report also named the forward hazard verbatim: *"any change that
rebuilds the issued map from the chains without also rebuilding the
seal registry reopens the double-spend."*

## Before-evidence (defect reproduced, preserved)

New test file `crates/mneme-rail/tests/rail_persistence.rs` (3 tests
asserting the correct behavior) run against the **unfixed** code —
all 3 failed, with the defect's exact signature:

```
spent_token_replays_by_name_after_restart_and_unspent_token_redeems
  panicked: spent token after restart not refused as Replay: Err(UnknownToken)
multi_use_budget_is_remembered_across_restarts
  panicked: called `Result::unwrap()` on an `Err` value: UnknownToken
rebuilt_state_is_exactly_the_receipt_chains
  panicked: redemption receipt names the token fingerprint (field absent)

test result: FAILED. 0 passed; 3 failed
```

Baseline at the same moment: the M17 t17 suite passed 3/3, including
`t17_redemption_state_does_not_survive_restart_held_by_amnesia`
pinning the defect. Full output preserved at
`.tmp/fix-4/before-evidence.txt`.

## Design

**The A03 receipt chains are the store — no parallel store was
invented.** Issuance and redemption receipts already land in both
scopes' chains on every event; FIX-4 makes those receipts carry the
rebuild record and teaches the rail to read them back.

- **Issuance receipt** (`rail_adjudication`, allow) now carries the
  full `RailToken` and the server-side `max_uses` bound alongside the
  existing fingerprint.
- **Redemption receipt** (`rail_redemption`, allow) now carries
  `token_fingerprint`, the `seal` presented, and `presentation_ms`
  (the redemption's `now_ms`) — everything needed to reproduce the
  org-034 `Registration` exactly (`first_seen_ms` is the receipted
  instant, not a reconstruction guess).
- **`Rail::new` rebuilds by replay.** Every scope chain on disk is
  loaded and verified first (a broken chain fails the open,
  fail-closed — the same verdict `chain()` already produced lazily,
  now at open). Envelopes replay in chain order, each adjudication
  applied once (every event is receipted in two chains; the shared
  adjudication id dedupes; per-chain append order guarantees a
  token's issuance is replayed before its redemptions). Allow
  adjudications restore issued records — **first issuance wins**, a
  repeated issuance of the identical token never resets its count
  (the live `adjudicate` path now uses the same rule and appends its
  receipts before inserting, so the projection follows the chain).
  Allow redemptions restore one count on their token **and**
  re-present their seal at the receipted instant — issued map and
  seal registry are rebuilt from the *same* replay, which closes
  the M17 forward hazard by construction.
- **Redemption is check-and-append as one deterministic
  operation.** `redeem` runs every cap check as before; then the
  allow receipts are appended to both scopes' chains **first**
  (the commit point — if the append fails, nothing in memory has
  moved and the redemption has not happened), and only then do the
  seal registration and the counter follow the chain. A saturation
  pre-check (registry capacity vs. held count) runs before the
  append, so the chain never records a redemption the registry
  cannot hold. A held seal (e.g. a multi-use token re-presented
  under the same nonce) is still answered with the registry's own
  `present` verdict, so the `Replay` error carries the registry's
  record with presentations counted — unchanged semantics.

## Proof

- **Defect tests flip:** `rail_persistence.rs` 3/3 pass —
  spent single-use token is `Replay` carrying the original record
  (`first_seen_ms` exact) **after** a restart; the unspent token
  redeems exactly once across the boundary and its second spend is
  a replay; a `max_uses=2` budget spent across two processes is
  still spent after a second restart (`UseBudgetExhausted
  { max_uses: 2, redemptions: 2 }`); a fabricated token is still
  `UnknownToken` after a restart (the rebuild invents nothing);
  rebuild is idempotent across repeated restarts.
- **Attack test reproduced against the fix:** the M17 amnesia test
  was flipped in place and renamed
  `t17_redemption_state_survives_restart_and_double_spend_still_refused`
  — it now asserts the post-restart `Replay` by name plus the
  unspent token's exactly-once redemption. The other two t17 legs
  (in-process replay, forged/fabricated refusal) pass unchanged.
- **Legitimate behaviour intact:** all 9 pre-existing WO-A03
  acceptance tests pass (same-scope passthrough, dual-scope
  receipting, every token bound, single-use replay record,
  promotion provenance + self-promotion refusal, FHE unbuilt).
- **Full workspace** (this session, `cargo test --workspace -j 1
  --offline`, TMPDIR on real disk under the project `.tmp`):

```
95 test binaries · 254 passed · 0 failed · exit 0
```

(FIX-2 baseline was 251; +3 = the new persistence tests, the t17
flip is count-neutral. The workspace guard — no-delete /
no-source-mutation static scan — is green over the new production
code.)

## Named residuals (honest boundary of the fix)

- **Pre-FIX-4 chains do not rebuild.** Envelopes written before
  this fix carry neither the token nor the seal record; the replay
  skips them, so a pre-FIX-4 token stays `UnknownToken` after a
  restart — the pre-fix behavior, no worse, no invented state.
  No production rail store exists (the rail runs in local
  adjudication mode), so no live store is affected.
- **`presentations` is a lower bound across restarts.** Refused
  replays were never receipted (pre-existing), so a rebuilt
  registration counts receipted presentations plus in-process
  ones. The security content of the `Replay` verdict — the
  refusal itself and the exact `first_seen_ms` — is exact.
- **Retention sweep is process-local.** org-034's `sweep` is the
  only eviction path and is not receipted; a seal swept in a
  previous process is re-presented by the rebuild. The residual
  bite is narrow: token TTL and the rebuilt redemption counts
  still bind, so a swept single-use seal's token refuses on its
  count regardless; only a multi-use `(jti, nonce)` seal with
  budget remaining could answer `First` post-restart where a
  swept in-process registry would have said `Replay`.
- **Rebuild fails closed on a corrupt chain.** A chain whose
  allow-redemptions re-present an already-spent seal (hand-edited
  or otherwise inconsistent history) makes `Rail::new` return a
  `Chain` error naming it, rather than rebuilding a state the
  receipts do not support.
- **Same-key open.** Rebuild verifies the chains at open, so
  opening an existing store under a different key now fails at
  `Rail::new` instead of at first chain use — earlier, and still
  fail-closed.

## Verification boundary — ten-state ladder

| State | Claimed | Basis |
|---|---|---|
| DISCOVERED | yes | M17 #17, seq 17539 |
| SPECIFIED | yes | WO-A03 receipt design (dual-scope receipted adjudication) + this WO |
| IMPLEMENTED | yes | `mneme-rail` (rebuild at open, receipt-carried rebuild record, check-and-append redemption) |
| BUILD-VERIFIED | yes | full workspace build inside the test run below |
| TEST-VERIFIED | yes | 254/254 workspace, incl. 3 new persistence tests + flipped t17 |
| INTEGRATION-VERIFIED | yes | exercised end-to-end through the public rail API across process boundaries in the redteam surface suite — rail + gate + spine receipt chains + org-034 registry composed; promotion (which redeems through the same path) green |
| SECURITY-VERIFIED | yes — scoped to the #17 property | double-spend refused **by name** before and after restart under the attack suite; the M17 forward hazard (issued-map-only rebuild) closed by construction |
| PERFORMANCE-VERIFIED | **NO** | no benchmarks; rebuild is O(chain length) at open, unmeasured |
| OPERATIONALLY-VERIFIED | **NO** | no production rail store has run under the fixed code; the rail remains in local adjudication mode (custody / contract fork / token form / stdio transport still open per WO-A03) |
| COMPLETE | **NO** | the ladder top requires operational verification |

## Files changed

- `crates/mneme-rail/src/lib.rs` — issuance/redemption receipts
  carry the rebuild record; `Rail::new` + `rebuild_from_chains`
  replay; `adjudicate` appends before inserting (first issuance
  wins); `redeem` check-and-append ordering + held-seal and
  saturation pre-checks; module doc updated.
- `crates/mneme-rail/tests/rail_persistence.rs` — NEW: 3 tests
  (restart replay + exactly-once, budget across restarts,
  rebuild-equals-chains auditability).
- `crates/mneme-redteam/tests/attacks_surface.rs` — t17 amnesia
  test flipped in place and renamed
  `t17_redemption_state_survives_restart_and_double_spend_still_refused`.
- `.tmp/fix-4/before-evidence.txt` — preserved pre-fix failure
  output; `.tmp/fix-4/workspace-after.txt` — full post-fix
  workspace run log.
