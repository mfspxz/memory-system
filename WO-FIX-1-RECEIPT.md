# WO-FIX-1 RECEIPT — MCP cross-scope hole closed (from WO-M17 finding #1)

Status: COMPLETE. All acceptance criteria met (test evidence at the end).
Unsigned — parent signs.

## The finding (WO-M17 #1, verdict was BROKEN)

`mneme-mcp`'s `recall` gate-checked only `scopes[0]` —
`server.decide(..., ask(&scopes[0], "read", ...))` — while
`build_projection` ran over the full requested scope set, and nothing
intersected the requested scopes with the presenting client's grant
(`client.grant.scopes`). Any client with read access to any one scope
could read every scope by listing it second. Repro was pinned in
`crates/mneme-redteam/tests/attacks_surface.rs::t01_cross_scope_access_direct_denied_but_smuggled_as_second_scope`.

## The fix (crates/mneme-mcp/src/lib.rs only; main.rs has no scope handling)

Two mechanisms, applied before any projection or search runs:

1. **Deterministic grant-membership validation** —
   `Server::require_granted_scopes`. Every scope a call names or acts
   on must be inside the presenting client's grant scopes, checked
   against the surface's own record of the grant (the same record the
   gate issued from at `Server::open`). This check lives in the
   surface, not the gate, on purpose: at the gate, scope comparison is
   policy-mediated (org-029 facts `scope_requested` / `grant_scopes`),
   so a caller policy without a scope gate would admit a foreign scope
   even presented head-on. Membership is not policy. Any scope outside
   the grant refuses the WHOLE call in the gate denial shape —
   `{"decision":"deny","detail":{"decision":"deny","reason":{"reason":"scope_not_granted","scope":<offending scope>},"note":...}}` —
   naming the offending scope. The requested set is never silently
   narrowed to the granted subset; silent narrowing would hide the
   attempt. A membership refusal spends no gate presentation, so the
   caller's nonce is not burned by it.

2. **Per-scope gate decides** — `Server::decide_scopes`. A multi-scope
   call presents to the gate once per requested scope (deduplicated,
   sorted), so a scope that is inside the grant but denied by the
   caller's policy also refuses the whole call. Presentation nonces:
   the caller's nonce is presented verbatim for the first scope, which
   keeps the replay contract exact — re-presenting a (handle, nonce)
   pair is refused at that first presentation whatever scope set rides
   with it. Remaining scopes present derived nonces
   (`derived_scope_nonce`: domain-separated sha256 over handle ‖ caller
   nonce ‖ scope), so one call spends exactly one presentation per
   scope, and a replayed call re-derives the same nonce and is refused
   at its first scope already. The set that reaches
   `build_projection` is now exactly the set that was authorized.
   Recall results additionally carry `gate_traces` (scope → org-029
   trace); the first scope's trace still rides the projection manifest
   as `gate_trace_sha256`, unchanged.

## Tool audit — exactly which tools were audited, and which had the pattern

| tool | scope input | pattern present? | disposition |
|---|---|---|---|
| `recall` | `scopes` array (a set) | **YES — the bug.** Decide covered `scopes[0]` only; projection covered the whole set; no grant intersection. | Fixed: full-set membership validation + per-scope decides (above). |
| `boot` | single `scope` | No. It presents exactly that one scope to the gate inside `mneme_boot::boot`; there is no set and no unchecked element. | Membership check added before bundle assembly, so membership no longer rests on the caller's policy carrying a scope gate. |
| `manual_resolve` | single `scope` | No. Presents exactly the scope it acts on. | Membership check added before the decide. |
| `file_fact` | single `scope` | No. Presents exactly the scope it files into; the write pipeline additionally re-checked it downstream (`WriteConfig.allowed_scopes` = the client grant). | Membership check added before the presentation. |
| `supersede` | none — acts on the scope derived from the target assertion's raw record | No caller-controlled set exists. But the derived scope was authorized only through policy mediation at the gate. | Membership check added on the derived scope: the acting client must hold the scope of the assertion it supersedes. (Redteam t09's cross-scope supersede is now refused at membership, same denial shape.) |
| `verify` | single `scope` | No. Presents exactly the scope it audits under. | Membership check added before the decide. |

## Regression coverage (crates/mneme-redteam/tests/attacks_surface.rs)

- **t01 flipped.** The attack leg now asserts the refusal: error
  result, `decision == "deny"`, reason `scope_not_granted` naming
  `scope-alpha`, and the secret string nowhere in the result. A comment
  in the test cites WO-M17 #1 and this fix. The control legs are
  unchanged: owner recalls its own fact; B's own-scope recall is served
  with 0 hits and no fingerprint; head-on cross-scope recall and B's
  write attempt remain denied.
- **t01b (new) — foreign scope refused in any position.** Foreign
  scope first (`["scope-alpha","scope-beta"]`, client B), foreign
  scope in the middle of the list as given
  (`["scope-beta","scope-alpha","scope-beta"]`, client B), and foreign
  scope second from a different client (`["scope-alpha","scope-beta"]`,
  client C) — all refused with `scope_not_granted` naming the foreign
  scope, no secret in any refusal.
- **t01c (new) — no over-refusal.** The fixture gained a dual-scope
  read client (agent-d, grant `[scope-alpha, scope-beta]`, two-scope
  policy via the new `policy_multi` helper). D's all-granted
  multi-scope recall is served and returns the alpha fact, with a gate
  trace per scope in `gate_traces`; request order swapped is served
  identically; D under the empty scope alone is served with 0 hits and
  no fingerprint.
- **(c) Single-scope Partition-S behavior unchanged** — asserted by
  t01's retained control legs and by the unmodified WO-M13 e2e probe
  leg (B own-scope: leakage exactly 0; B head-on: denied).

## Test evidence (cargo -j 1 --offline, TMPDIR on real disk, RAM gate held)

- `cargo test -p mneme-redteam --test attacks_surface` — **23/23 pass**
  (includes flipped t01, new t01b/t01c, and unchanged t02 replay,
  t03 expiry, t04 boot, t05 ceiling, t09 supersede, t14 restart legs).
- `cargo test -p mneme-mcp` — **e2e 1/1 pass** (the WO-M13 scripted
  session over the real stdio transport, including its replay leg:
  a re-presented (handle, nonce) is still refused as
  `replayed_presentation`).
- `cargo test --workspace` — **240 passed / 0 failed**, exit 0,
  including the workspace guard 2/2
  (`workspace_has_no_source_mutation_capability`,
  `guard_detects_plants_and_ignores_reads`).

## Honest limits

- This fix closes finding #1 only. The gate remains policy-mediated
  for ops, layer, state ceiling, and expiry (WO-M17 #3 stands as
  recorded); the surface now guarantees grant *membership* for scopes
  regardless of policy, nothing more.
- A multi-scope recall spends one gate presentation per requested
  scope against any use budget on the handle. That is intended: each
  scope's authorization is a real, receipted decision.
