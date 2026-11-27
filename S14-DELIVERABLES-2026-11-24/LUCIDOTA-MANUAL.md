# LUCIDOTA MANUAL — memory system (queue order Q0002 DELIV-S14)

Universal-format manual for the Lucidota memory system, authored
2026-11-24 for the steering §14 deliverables bundle. Sections:
operate / inspect / extend / verify / troubleshoot. Registration of
this manual in the mneme-manual catalog (per-section hashes) is the
separate queued order MSX-100 — not claimed here.

## §1 Operate

- Workspace: `~/workspace/memory-system/` (Rust workspace, 31 crates).
- Build/test: `export PATH="$HOME/.cargo/bin:$PATH"` then
  `cargo test --workspace -j 1 --offline` with `TMPDIR` on real disk
  (never /tmp). RAM gate: proceed only with ≥800 MB available
  (`free -m`).
- MCP surface: the `mneme-mcp` binary serves six gate-checked tools
  over stdio JSON-RPC: `boot`, `manual_resolve`, `recall`,
  `file_fact`, `supersede`, `verify`. There is no delete/erase tool
  by construction.
- Backfill: `mneme-backfill` imports the Ouroboros corpus into
  `store/backfill-slice-10000/` in 10,000-row slices
  (stored + replayed + refused == rows_read per slice report).
  SINGLE-WRITER: never run two importers against the store at once,
  and never start a backfill process while another lane owns it.
- Demonstration driver: `crates/mneme-demo13/` runs the steering
  §13 15-step sequence against the real `mneme-mcp` binary.

## §2 Inspect

- `mneme-observer` is the read-only auditor (RFC-003 v2 §2.3 role:
  read everything, write anything — never). Its `verify` surface
  checks receipt chains, raw-record ids, graph counts, projection
  manifests, and ledger structure; planted tampering is detected.
- Store state: `wc -l store/backfill-slice-10000/records.jsonl` and
  the per-slice `report-offset*.json` files are the backfill record.
- Receipts: every work order carries a signed receipt/report in the
  workspace root; see `S14-DELIVERABLES-2026-11-24/RECEIPTS-INDEX.md`.

## §3 Extend

- Add a crate: create `crates/<name>`, add it to the workspace
  `members` list in `Cargo.toml`, and keep production code inside
  the mneme-spine workspace guard's scan (no delete-class tokens,
  no writes to ledger / hypertimeline / ouroboros / Drive-archive
  paths).
- Add a perspective layer: layers are caller-supplied registry
  data in `mneme-perspective`; an unregistered layer fails closed
  (WO-A02 receipt). §A2.2 Causal / Ownership / Task layers have no
  generator yet — requesting one is a typed refusal, not a guess.
- Policy is data, never code: gate policies, lane classes, and
  filter limits are caller-supplied (no presets, no defaults baked
  in). The gate ships zero policy data (test-enforced, WO-A01).

## §4 Verify

- Signatures: `~/workspace/proof-ledger/pl wsign op=verify file=<file>`
  for every signed receipt/report; the S14 receipts index records
  the 2026-11-24 result (43 OK / 0 FAIL).
- Chains: spine stores verify their hash-chained
  `lucidota-receipt/1` envelopes on open, fail-closed; FIX-2 chain-head
  witness envelopes make tail truncation fail store open. Residual
  (verbatim from WO-FIX-2): coordinated truncation of both files to
  a consistent earlier prefix is undetectable by any same-store
  commitment.
- Tests: full workspace run is the verification boundary; per-unit
  boundaries are stated in each receipt (TEST-VERIFIED is not
  OPERATIONALLY-VERIFIED).

## §5 Troubleshoot

- `Unreconciled` raw record (FIX-5): a raw record with no receipt in
  the chain is held UNRECONCILED on spine open — visible, never
  deleted, uncitable (`SpineError::Unreconciled`). Re-run the
  receipted import slice that covers its offset; replay absorbs it
  idempotently.
- `StateRefused` / gate denials: read the gate trace hash in the
  decision; common causes are a chain with no human terminus
  (`failed_gate: CHAIN`), an expired grant under a policy carrying
  the EXPIRY gate, or a replayed presentation
  (`ReplayedPresentation`).
- Torn-line recovery: a mid-line truncation of `receipts.jsonl` or
  `records.jsonl` makes `Spine::open` fail closed. Restore from the
  last verified copy; never hand-edit chain files — appends are the
  only writes.
- `StaleCatalog` (manual layer): the manual source changed after
  indexing; re-index through `mneme-manual` (index / resolve /
  forge) — resolve re-reads and hash-verifies source bytes, so a
  tampered catalog can only produce a refusal.
- Backfill slice died mid-run: check the store line count against
  the last receipted slice total, confirm no importer process is
  alive, then re-run the identical slice command; stored/replayed
  arithmetic in the new report must reconcile exactly.
