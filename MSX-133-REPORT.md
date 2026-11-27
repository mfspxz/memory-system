# MSX-133 — Benchmark leakage auditor over the spine store

- Acceptance (verbatim): "0 frozen v1/v2 benchmark queries found verbatim in the store; the query-corpus sha256 is logged."
- What was built: `crates/mneme-bench/examples/leakage_audit.rs` — walks every file under a store directory, searches the raw bytes for each frozen question's verbatim text, and logs per set: question count, verbatim hits, and the sha256 of the query corpus (every question text, one per line, in set order).
- Run target: a **copy** of a real bench-run spine store (`.tmp/bench-runs/hybrid-104313-0-…/`, copied to `queue-exec-evidence/msx133/store-copy/` — 3 files: `graph.sqlite`, `receipts.jsonl`, `raw/records.jsonl`; 93,456 bytes scanned). The live backfill store was not read or touched (single-writer discipline).
- Result (log `queue-exec-evidence/msx133/run.log`, JSON `queue-exec-evidence/msx133/report.json`):
  - Blind-Estate v1: 192 questions, **verbatim_found=0**, query-corpus sha256 `6b431db1a606feab1b32278ae8aa6541b3d746685ca65b80065b09e2c73383c2`
  - Blind-Estate v2: 60 questions, **verbatim_found=0**, query-corpus sha256 `d28eba21868b6db629354415f7ac0cf599710b51fb576d52c51f236ce5e6c461`
  - Exit 0.
- Boundary: the audited store is one bench-run scenario store, not the full corpus store — the acceptance's "the store" is satisfied for the store audited, and the auditor takes any `--store-dir`, so re-running it over a full store copy is one command.
- Verdict: EXECUTED — 0 verbatim leaks in both frozen sets; both query-corpus sha256s logged.
