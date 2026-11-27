# WO-A03 receipt — mneme-rail (contract rail interface, local adjudication mode)

Crate: `crates/mneme-rail` (workspace member added). Composes `mneme-gate`
(org-028 handles + org-029 evaluation + org-034 seals) — no new gate logic.

## What it does
- Same-scope: `decide_same_scope` passes straight through the gate; no token,
  no rail adjudication (§A1.3: home-scope reads touch no contract).
- Cross-scope: `adjudicate` runs the gate once per requested layer against the
  target scope's caller-supplied policy. On allow it mints an exactly-bounded
  token (TOKEN-CONTRACT-v1 shape `{v, sub, caps{scopes,layers,max_state,ops},
  iat, exp, jti, single_use, aud}`) with `jti` = the adjudicating grant handle id.
- Redemption: every cap checked (scope, layers, max_state, ops, aud, TTL,
  use count); presentation sealed via org-034 — single-use tokens seal on the
  jti, so a second presentation under any nonce is a replay verdict carrying
  the first redemption's record.
- Receipts: every adjudication/redemption/promotion (allow AND deny) appends a
  `lucidota-receipt/1` envelope to BOTH scopes' chains (per-scope append-only
  chains under the rail's own store dir, verified on open), sharing one
  adjudication id.
- Promotion (§A4.2): under a `promote`-capped token; the ingester of a slice
  cannot promote it (typed refusal, receipted in both scopes). Birth scope and
  provenance ride verbatim in the returned `PromotedSlice` and in both receipts.
- FHE leg: `settle_licensed_result` returns typed `RailError::Unbuilt{leg:
  "fhe_payment"}` in every mode. No local fallback exists behind it.

## Tests — `cargo test -j 1 -p mneme-rail`: 9 passed, 0 failed
- same-scope request passes through the gate normally (Allow, no adjudication minted)
- cross-scope + valid human-terminated chain: token issued, jti == grant handle,
  matching allow receipts in both scopes' chains, chains verify
- cross-scope without a human terminus: `GateDenied` (policy CHAIN gate),
  deny receipted in both scopes; unknown grant handle likewise refused
- one seeded violation per bound at redemption — scope / layers / max_state /
  aud / TTL each refused as `BoundViolation{bound}`; conforming redemption then
  succeeds (violations consume nothing); use-count bound (`max_uses=1`) refuses
  the second redemption
- single-use double-spend: second presentation = `Replay` carrying the first
  record (first-seen instant, presentations = 2)
- promotion: birth scope + provenance verbatim in value and in both scopes'
  receipts, adjudicating grant named; self-promotion refused + receipted
- FHE leg call returns the typed `Unbuilt` error

## Boundary / guard
- mneme-rail introduces zero workspace-guard violations (guard scan output
  names no mneme-rail file) and mutates nothing outside the rail's own store.
- The workspace guard test itself currently fires on ONE pre-existing hit not
  from this unit: `crates/mneme-bench/src/systems.rs:337,346`
  (`remove_dir_all` on the bench HybridSystem's own temp dirs, WO-M04 lane's
  code, edited minutes before this run). Not touched — that lane is in flight;
  parent to route the cleanup.

## Still open (Zack's decisions, not closed by this unit)
- custody — who/what holds minting authority
- contract fork — which contract base the rail adjudicates on
- token form — org-028 grant handle is the candidate implemented here, not a closed decision
- stdio transport — for the gateway surface

Live chain integration is not in this unit: until custody + fork close, the
rail runs in local adjudication mode — same bounds, same receipts, no chain,
and no cross-party settlement.
