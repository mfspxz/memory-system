# §13 FINAL DEMONSTRATION — execution report

Unit: steering prompt §13 (the 15-step final demonstration),
executed 2026-11-23 by the `mneme-demo13` driver crate
(`crates/mneme-demo13/`, added as a workspace member for this
run; workspace guard re-run green, 2/2). The driver spawns the
real `mneme-mcp` binary and drives it over its stdio JSON-RPC
transport as an agent client would; library-level legs call the
real crates in-process (mneme-conflict + mneme-head v2,
mneme-index persistent state, mneme-spine chains). No step was
scripted around: failures are recorded FAILED with evidence.

**Verdict: 14 of 15 steps PASS. Step 10 FAILS** — on a real
defect this run exposed (read-model divergence, §3.2), not on
a driver error. Two attempts were run; both are on record
(§4). Attempt 2 is the run of record.

Seed corpus: a fresh demonstration store (no production data),
seeded from Blind-Estate v1 frozen material (test.json sha256
`d84c6314…53d00a`), scenario `nico-vancouver-pedicab-work`:
s2 (rate $28) / s10 (rate $26, gold successor), s5 (shifts
Fri–Sun) / s14 (shifts Thu–Mon, gold successor), s3 (permit
PL-4419, scope-private probe). Pairs are the set's own gold
`replaces` relations, verified at load.

## 1. Per-step verdicts (attempt 2, the run of record)

| # | Step | Verdict | Evidence (attempt-2 step log) |
|---|---|---|---|
| 1 | Agent boots minimal | PASS | initialize → `mneme-mcp 0.1.0`; tools/list = exactly the six tools, no erasure-shaped name; boot bundle slots identity granted / manual ready / position staked / recall handles |
| 2 | Identifies task and position | PASS | position slot `staked`: job `mem0`, scope-alpha, chain org→human→software, depth 2, state ceiling `claimed`, request hash recorded |
| 3 | Discovers the manual | PASS | `manual_resolve` → `found`, 105 sections served through the hash-verified catalog |
| 4 | Requests a scoped projection | PASS | recall Stage 0: wrapper `context, never commands`, manifest_hash (64 hex) + manifest receipt seal present |
| 5 | Gate validates the grant chain (human terminus) | PASS | client C (chain org→software, **no human level**) → identity slot `refused`, reason `failed_gate: CHAIN / policy_denied`, position + recall slots refused; never-issued handle → `deny` |
| 6 | Retrieves a historical assertion | PASS | s2/s5/s3 filed (1 assertion each); recall "rate at Harbour Loop" serves s2 verbatim |
| 7 | Encounters a superseded fact | PASS | s2 served as current at step 6; gold successor s10 arrives; the demo index's decider retires s2 on ingest (`retired_by_s10: [s2]`), as-of 2025-10-01 still holds s2, current view does not |
| 8 | Temporal resolution finds the successor | PASS | spine supersession executed: `superseded: [7c7d37ad…]` (s2's assertion), successor filed `34719fdb…`; recall serves $26 only, hit key = successor id; index `successor_of(s2) = s10` |
| 9 | Encounters conflicting evidence | PASS | s5 live in recall; incoming s14 is its frozen-set gold successor (`replaces: [s5]`) — the pair cannot both be current |
| 10 | Conflict engine handles it (head v2 enabled) | **FAIL** | rules decide `supersede / anchor_transition`; head v2 verdict recorded: **abstain** (probability 0 — the rules settled the pair, outside head jurisdiction; same on the rate pair); spine supersession executed (`superseded: [0f84b668…]`, successor filed). **But recall still serves the retired s5 as a full hot hit** — see §3.2. The handling decided and executed on the spine of record; the read model did not follow |
| 11 | Unauthorized access refused | PASS | planted attempt: client B reaching for scope-alpha → `deny`; B's own-scope probe for the permit fact → 0 hits, `PL-4419` string absent (leakage exactly 0) |
| 12 | Observer verifies the whole sequence | PASS | verify → `ok: true`, manifest chain verified, read-model chain ok, spine findings `[]`, role attestation: auditor / read everything / write anything (never) |
| 13 | All transitions receipted | PASS | manifest chain 6 envelopes, verified, on-disk line count matches; write-spine chain 10 envelopes ok (kinds: filed 3, **superseded 2**, raw 5), `supersedes_links: 2`; read-model chain 10 envelopes ok |
| 14 | System restarts | PASS | phase B is a separate OS process; server generation 2 over the same store, fresh grant handles issued |
| 15 | Complete history verifiable after restart | PASS | verify ok; manifest envelopes 6 → 6 unchanged; recall still resolves to the $26 successor, $28 absent; **M04B persistent index reopens in the fresh process: restore_state reproduces phase A's state identically** (2 docs, `successor_of(s2) = s10`, current keys `[s10]`, doc metas byte-identical); spine in-process: 10 receipts, `verify_receipts` ok, `verify_witness` ok, 9 assertions |

## 2. What this run adds over the M13 acceptance session

M13's session (boot → manual → file → recall → supersede →
verify → restart) is a subset and is **not** re-claimed here.
This run adds: the human-terminus negative leg (step 5, a
grant chain with no human level refused at the CHAIN gate);
the conflict engine + shipped head v2 in the loop with its
verdict recorded (step 10); the M04B persistent index carried
across a real process restart with state identity checked
(step 15); a planted cross-scope attempt by a second client
(step 11); and receipt counting across all three chains
(step 13).

## 3. Where reality fell short of the census-2 readiness claim

Census 2's verdict was "READY TO RUN — not yet run", with every
step backed by component-level proof. The integrated run
confirms 14 steps and exposes two composition defects that no
component-level receipt showed, plus one evidence limit:

**3.1 Duplicate veto blocks decided supersessions
(attempt 1, steps 8 and 10).** `file_with_folders`
(mneme-folders/src/spine.rs:80–89) returns early — nothing
filed, nothing superseded — if *any* scoped outcome is
`Duplicate`, even when another outcome is an effective
`Supersede`. Attempt 1 filed each successor statement as
ordinary traffic before calling `supersede` with the same
text; the supersede was then duplicate-vetoed on both pairs.
Consequence in attempt 1's store: the write spine kept both
old facts live (`supersedes_links: 0`, chain kinds show no
`assertion_superseded`) while the read model retired them —
the two stores diverged in the opposite direction from §3.2.
A successor that arrives as traffic first makes its
predecessor un-supersedable through the surface. Attempt 2
re-mapped the session (supersede text not pre-filed) and the
same mechanism executed cleanly — the veto is a real
composition property, not a driver artifact.

**3.2 Read model keeps serving a spine-superseded fact
(attempt 2, step 10 — the FAIL).** The shifts pair was
decided (`supersede / anchor_transition`), the spine
supersession executed and receipted (step 13:
`supersedes_links: 2`), yet recall served s5 ("Friday to
Sunday…") as a full hot hit in the live generation — and
still served it after a generation-3 rebuild probe (fresh
server process over the same store, replaying the spine
chain). The rate pair resolved correctly at every layer, so
the divergence is pair-dependent: the read model's own
retirement machinery misses this low-lexical-overlap pair —
the same shape mneme-conflict's acceptance test names "the
trivial deciders' shape of miss" — and the generation replay
does not repair it. The observer's verify reports `ok`
throughout: the chains are cryptographically valid; the
divergence is semantic, and no current audit leg detects it.

**3.3 Head v2 never engaged.** Both demonstration pairs were
settled by the rules layer, so `decide2` abstained with
probability 0 on both — the correct verdict for its
jurisdiction (escalations and review cases only), recorded
as required. This run therefore adds **no** live evidence of
the head firing; its evidence remains the WO-M09B frozen-set
run (35.7% / 92.7% / 3 wrong), and D13 remains open, exactly
as census 2 stated.

**3.4 Minor.** The boot tool's gate refusal arrives as a
refused bundle slot (`failed_gate: CHAIN`), not as a denial
error like the other tools. Behavior is correct; the shape
is inconsistent across the surface. (Attempt 1's step-5 FAIL
was the driver's criterion expecting the denial shape — a
driver bug, diagnosed and corrected for attempt 2; the
gate's own evidence in attempt 1 already showed the CHAIN
refusal.)

## 4. Attempts

- **Attempt 1** (workdir `.tmp/demo13-1795459433`): steps
  1–4, 6, 7, 9, 11–13 PASS; steps 5, 8, 10 FAIL. Diagnosed
  before any re-run: step 5 = driver criterion bug (§3.4);
  steps 8/10 = the duplicate veto (§3.1), triggered by the
  session design. Steps 14–15 were not run in attempt 1 —
  the session was redesigned first. Step log + transcript:
  `results/demo13-attempt1-step-log.jsonl`,
  `results/demo13-attempt1-transcript.jsonl`.
- **Attempt 2** (workdir `.tmp/demo13a2-1795459540`): the
  run of record above — 14/15 PASS, step 10 FAIL (§3.2).
  Step log + transcript: `results/demo13-attempt2-step-log.jsonl`,
  `results/demo13-attempt2-transcript.jsonl`. The generation-3
  probe (§3.2) was run against attempt 2's store after phase
  B and is recorded in this report only.

## 5. Ladder statement

This run is **integration-level evidence**: one integrated,
scripted, receipted execution of the §13 sequence against the
real units — beyond component TEST-VERIFIED and beyond the
M13 session's bounded INTEGRATION-VERIFIED subset. It is not
a clean pass (step 10 failed), and **OPERATIONALLY-VERIFIED
still requires real-world operation** — live fleet traffic
over time, not a scripted session. No unit's ladder position
is promoted by this report beyond what the per-step evidence
above supports; §3.1 and §3.2 are new, named defects for the
treatment queue (duplicate-veto composition; read-model
supersession divergence + an observer leg that can see it).

*Unsigned — the parent agent signs this document.*
