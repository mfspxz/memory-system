# MSX-103 — report

Order (QUEUE-NEXT-1000 Wave 5): "Second-job generalization:
M17 proved one job end-to-end. Run a DIFFERENT named job
through the same boot path unchanged and show its bundle
assembles from that job's own manual."

Acceptance (verbatim): "bundle produced for the new job; a
tampered catalog is still refused."

Status check (2026-11-24): QUEUED in the board mirror; no
ledger entry; M17's one job was "mem0" (WO-M17-REPORT.md).

What was done: integration test
`crates/mneme-boot-manual/tests/second_job_boot.rs` runs
the job "wehrle game design" — a manual M17 never booted —
through the REAL production catalog
(`store/manual/manual-catalog.json`, the same artifact the
MCP surface serves) and the unchanged boot path
(resolve → budgeted L1 bundle). A second test rewrites the
catalog copy's recorded sha256 for the wehrle manual to
zeros and asserts the boot path refuses it.

Evidence:

- `cargo test -j 1 --offline -p mneme-boot-manual --test second_job_boot`
  → 2 passed.
- The bundle assembles from the wehrle manual's own
  sections: L1 outline §1 Overview, §2 The Law as a
  document system, §3 Teachability engineering, §4 Living
  rules, §5 Design-in-public communication, §6 Extracted
  principles from the Wehrle AG catalog, §7 References —
  and contains no mem0 content.
- Tampered catalog → `ManualError::StaleCatalog` (the
  M17 #10 hold, on the second job too).

Verdict: EXECUTED. TEST-VERIFIED.
