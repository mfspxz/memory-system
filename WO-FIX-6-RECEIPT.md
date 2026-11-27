# WO-FIX-6 RECEIPT — §13 demonstration defects 3.1 + 3.2, treated

Lane: lucidota-fix6-lane (ledger start seq 17829). Date: 2026-11-23.
Treatment standard applied: reproduce → preserve before-evidence →
smallest targeted change → prove defect gone → prove legitimate
behaviour intact → full workspace → state the verification boundary.
This receipt is UNSIGNED — the parent signs.

Before-evidence preserved: the attempt-1/2 transcripts are untouched
(`results/demo13-attempt1-step-log.jsonl` sha256 f0e9c810b60dd616…,
`results/demo13-attempt2-step-log.jsonl` sha256 c18354284710f23d…).
The post-fix re-run's logs were added alongside as
`results/demo13-attempt3-step-log.jsonl` and
`results/demo13-attempt3-transcript.jsonl`. Pre-fix code for the
before-runs was a copied tree (no destructive git ops; this workspace
is not a git repository), kept at `~/workspace/memory-system-fix6-before/`
(source only; its build directory was removed after the runs).

## Defect 1 — read-model divergence (DEMONSTRATION-REPORT §3.2)

**Root cause.** The read model's retirement map (`Index.succ` in
mneme-index) was populated exclusively by mneme-index's own
ingest-time similarity decider. The spine's authoritative
supersession was never propagated into the index by any channel:
(a) live — `tool_supersede` in mneme-mcp mirrored only the successor
assertion (`mirror_assertion` → `index.ingest_full`) and discarded
the retired predecessor's id, leaving the index to re-derive the
retirement heuristically or not at all; (b) rebuild —
`rebuild_read_model` replayed `assertion_superseded` receipts but
read only `successor_id`, discarding the `original_id` the receipt
payload carries. The pair-dependence follows directly: the rate pair
(s2→s10) is near-verbatim, so the decider independently re-derived
its retirement at mirror-ingest, live and on every replay; the shifts
pair (s5→s14) shares almost no content tokens, so the decider missed
at ingest, live and on rebuild, and recall kept serving the retired
fact. The brief's first suspect — event/slot typing in the decider
input — is adjudicated NOT the failure point: the conflict layer
decided both pairs identically (supersede / anchor_transition;
attempt-3 step-10 evidence records both rules verdicts), and both
spine supersessions executed and receipted. Typing differed nowhere
that mattered; the missing spine→index propagation is the defect.

**Exact change.**
- `crates/mneme-index/src/lib.rs` — new public method
  `Index::record_supersession(old_key, new_key) -> bool`: inserts the
  link into the successor map (the structure recall resolves
  through); returns false, changing nothing, when either key is
  unknown, when both keys are the same doc, or when the link would
  close a cycle. The link is part of the WO-M04B persisted state, so
  it survives save/restore like a decider-derived link. No receipt
  chain is rewritten; the index's interval bookkeeping is untouched.
- `crates/mneme-mcp/src/lib.rs` — `tool_supersede`: after mirroring
  the filed successor, each id in `outcome.superseded` is recorded
  via `record_supersession(old_id, filed.id)`; the applied ids are
  surfaced in the outcome JSON as the additive field
  `read_model_retired`. `rebuild_read_model`: for each
  `assertion_superseded` receipt, after mirroring the successor it
  reads `original_id` from the payload and records
  `record_supersession(original_id, successor_id)` (a false return
  is non-fatal — chain order guarantees the original's filed receipt
  precedes, and the regression test proves the real path).

## Defect 2 — duplicate veto (DEMONSTRATION-REPORT §3.1)

**Root cause.** `file_with_folders` (`crates/mneme-folders/src/spine.rs`)
returned early — nothing filed, nothing superseded — whenever ANY
scoped pair outcome was a Duplicate, before it ever looked for an
effective supersession. When a successor is filed as ordinary traffic
first (the write pipeline's shape), the later supersede presentation
of the same text produces two outcomes: Duplicate against its own
already-filed copy (identical text, jaccard 1.0, restatement rule) and
an effective Supersede against the predecessor. The any-Duplicate
early return let the first veto the second, making the predecessor
un-supersedable through the surface. (The mneme-folders change below
was in place in the working tree when this lane resumed after a
context compaction — authored by this lane pre-compaction, WO-FIX-6
comment intact — and was verified line-by-line against the preserved
pre-fix copy and by the regression test's before/after runs.)

**Exact change.** `crates/mneme-folders/src/spine.rs` —
`file_with_folders` computes `first_supersede` BEFORE the Duplicate
check; a Duplicate outcome now suppresses the filing only when no
effective supersession exists in the batch. Module and function docs
state the discipline: duplicate suppression governs plain filings; a
decided supersession is not vetoed.

**Named untreated twin (not in this WO's scope).** The identical
veto shape exists in `mneme_conflict::spine::file_with_conflict`
(`crates/mneme-conflict/src/spine.rs`, the any-Duplicate early return
at line 175): a Duplicate there likewise vetoes a decided
supersession. It is not on the MCP surface's path (the surface files
through `file_with_folders`), and per smallest-targeted-change it is
named here for the treatment queue, not fixed.

## Proof

**(a) Regression tests FAIL on pre-fix code** (copied pre-fix tree,
only the new test files added):
- Defect 2 — `crates/mneme-folders/tests/fix6_duplicate_veto.rs`:
  `duplicate_outcome_cannot_veto_a_decided_supersession` FAILED —
  `assertion left == right failed: the decided supersession was
  vetoed by the Duplicate outcome; left: [], right: [<old id>]`. The
  fixture's own assertions (a Duplicate outcome AND an effective
  Supersede outcome both present) passed first, so the trap was
  really set. Control `plain_duplicate_filing_still_suppressed`
  PASSED pre-fix.
- Defect 1 — `crates/mneme-mcp/tests/fix6_read_model.rs`:
  `spine_supersession_retires_predecessor_in_read_model_live_and_after_rebuild`
  FAILED at the live-generation leg — `spine-superseded fact still
  served by the read model: ["I switched my regular shifts to
  Thursday to Monday…", "I usually work Friday to Sunday, 10am to
  6pm, no night shifts."]`. The rate-pair control legs and the
  spine-execution assertion before it passed, isolating the failure
  to read-model propagation. (The test stops at the first failed
  assertion, so its rebuild leg was not separately observed pre-fix;
  the pre-fix rebuild failure is on record as the demonstration's
  generation-3 probe, DEMONSTRATION-REPORT §3.2.)

**(b) Post-fix, all regression tests pass** (real tree):
fix6_duplicate_veto 2/2 (regression + plain-duplicate control),
fix6_read_model 1/1 (live leg, rebuild-after-reopen leg, rate
control, post-rebuild verify ok), and the seam test
`crates/mneme-index/tests/fix6_record_supersession.rs` 1/1
(decider disabled throughout: recorded link alone drives Now-mode
resolution, as-of still serves the then-live fact, unknown/self
links refused, link survives save/restore). The index seam test is
post-fix-only by construction — it exercises a new public API that
does not exist pre-fix; the per-defect regression proof is (a).

**(c) §13 demo scenario re-run — the real driver.** Built
mneme-demo13 + mneme-mcp from the fixed tree and ran
`mneme-demo13 run <fresh-workdir> 3` then
`mneme-demo13 postrestart <fresh-workdir> 3` (fresh workdir
`.tmp/fix6-demo13/`, attempt 3; outputs inside the workdir, attempt
1/2 evidence untouched). **15 of 15 steps PASS, exit 0 both phases.**
Step 10 PASS: recall after the shifts supersession serves only the
s14 successor; the step-8 and step-10 supersede outcomes carry
`read_model_retired` with the predecessor ids. Previously: 14/15,
step 10 FAIL.

**(d) Full workspace.** `cargo test -j 1 --offline` in the real
tree: **276 passed / 0 failed** across 102 test-result sections,
exit 0 — the 272/0 census baseline plus exactly the 4 new tests.
No regressions; the workspace guard (append-only scan) passes as
part of the suite.

## Verification boundary

**TEST-VERIFIED** for both defects: regression tests failing
pre-fix and passing post-fix, the full workspace green, and the
§13 scenario re-run green end-to-end over the real mneme-mcp
binary (integration-level evidence for the demo scenario itself,
the same class the demonstration originally produced).
**OPERATIONALLY VERIFIED: no** — no production deployment, no
live-traffic or real-corpus evidence; nothing in this receipt
promotes any unit beyond TEST-VERIFIED. Residuals, stated plainly:
the fix aligns the read model's resolution map with the spine of
record; it does not change the ingest decider, whose independent
retirements remain heuristic (and remain in effect for facts filed
without a spine supersession). D13 (change-head recall) is
untouched and stays open.
