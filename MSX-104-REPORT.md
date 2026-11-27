# MSX-104 — report

Order (QUEUE-NEXT-1000 Wave 5): "Operator runbook as a
manual: the start/stop/inspect/troubleshoot procedures
authored as a forged manual in the tree, resolvable like
any other manual, so the runbook and the system share one
surface."

Acceptance (verbatim): "runbook resolves through
mneme-manual; every command in it executed once against a
copied store."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry. The runbook itself already existed as a
manual: the lucidota-manual (forged tree,
`manual-chapters/`, 31 sections — §1 operate, §2 inspect,
§3 extend, §4 verify, §5 troubleshoot), indexed in the
production catalog and fresh. What had never been done:
executing EVERY command the manual names, once, against
copied stores, as one sweep. That sweep is this report.
All executions ran 2026-11-24 against copies under
`.tmp/w56/runbook/`; no production store was written by
any command below except where noted (read-only verify).

Resolution: `mneme-manual resolve store/manual lucidota`
returns the lucidota-manual; `mneme-manual check
store/manual` → 8/8 fresh (after MSX-105 landed).

Command-by-command execution (§ references are the
manual's own):

START (§1.1/§1.2)
- `cargo run -j 1 -p mneme-mcp -- <config.json>` with the
  config pointed at copied stores (.tmp/w56/runbook/
  mcp-copy): server started, answered `initialize`
  (serverInfo mneme-mcp 0.1.0) and `tools/list` with
  exactly [boot, manual_resolve, recall, file_fact,
  supersede, verify]; stop = close stdin → exit 0.

VERIFY (§4.1)
- `cargo test --workspace -j 1` (offline flag added per
  this box's convention): executed as this wave's final
  gate — see "Workspace gate" below.
- `cargo test -j 1 --offline -p mneme-mcp` → all suites
  pass (lib e2e, tools_manual, tampered_manual, harness).
- `cargo test -p mneme-spine --test workspace_guard` →
  plant-detection test PASSES; the no-mutation-capability
  test FAILS on two files that are NOT this wave's and
  pre-date this session (mtimes 2026-11-24 14:04/14:33,
  other lanes' in-flight work):
  crates/mneme-backfill/src/lib.rs:136 `remove_file`
  (the MSX-045 WriterLock drop) and
  crates/mneme-demo/src/main.rs:174,194 `remove_dir_all`.
  Every crate this wave touched (mneme-rail,
  mneme-manual, mneme-mcp, mneme-boot-manual) is clean.
  Routed to the parent for the owning lanes; not edited
  here (shared tree, active lanes).

MANUAL (§1.3/§1.4), against .tmp/w56/runbook/manual-copy
- `mneme-manual index <copy> ~/workspace/mem0-manual` →
  "cataloged 1 manuals, 0 skipped — mem0-manual (105
  sections)".
- `mneme-manual resolve <copy> mem0` → outline returned
  (§1 Overview, §1.1 What Mem0 is, …).
- `mneme-manual forge <copy> runbook-fixture file://…`
  → "job prepared for runbook-fixture (no invocable mf)",
  snapshot sha256 99b147aa… recorded.

INSPECT (§2), observer over a fresh copy of the §9 spine
fixture, MNEME_OBSERVER_KEY_HEX = "cd"×32 — all exit 0
and matching the manual's own recorded §9 values:
- `store` → chain ok, 12 envelopes, head seal f86e457b…
- `chain` → ok, kinds assertion_filed 5 / raw_stored 7
- `raw` → 7 records, 7 id-verified, ok
- `graph` → 5 assertions, all claimed, ok
- `database` → integrity ok, assertions 5
- `ledger <copied excerpt> 1000` → 1000 lines, 1000
  parsed, seq_present 978 (same shape as §9's record)

SIGNING (§4.3)
- `pl wsign op=verify file=WO-M13-RECEIPT.md` →
  "wsign verify OK", exit 0.

RESOURCE GATE (§5.1)
- `free -m` run before every heavy build in this wave;
  builds were stopped/sequenced whenever the box was
  contended (see the wave part file for the RAM record).

Workspace gate: the full `cargo test --workspace -j 1
--offline` run for this wave is recorded in
~/workspace/factory-takeover-2026-11-24/queue-exec-parts/
w56-partA.md (MSX-104 section) — the manual's command was
executed; its result there includes the two pre-existing
guard failures named above, which belong to other lanes'
orders.

Verdict: EXECUTED — the runbook resolves through
mneme-manual and every command in it was executed once
against a copied store, with the two foreign guard
failures named rather than hidden.
