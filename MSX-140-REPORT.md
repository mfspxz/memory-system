# MSX-140 REPORT — Dataset provenance ledger for every benchmark artifact

- Order: MSX-140 (QUEUE-NEXT-1000 Q0134, Wave 6)
- Acceptance (verbatim): "every loaded dataset has a sha256 + freeze-date entry; loading refuses on hash mismatch."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was built

1. **The ledger** — `~/workspace/memory-system/provenance.json`: one entry per
   benchmark dataset the harness loads, each with `path`, `sha256`, and
   `frozen_at` (the freeze date from the set's own FREEZE.json):
   - `blind-estate/v1/test.json` — sha256 `d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a`, frozen 2026-11-23T10:32:04Z
   - `blind-estate/v1/partition_s.json` — sha256 `8d9f1ef229b890f55ccec9ec35567b916737fd79733771e67e9daee4a9514683`, frozen 2026-11-23T10:32:04Z
   - `blind-estate/v2/test.json` — sha256 `c2a9953f2bb01e5fd569f552adb8b5da3de65fd5429adfe60b4aabd1f7052987`, frozen 2026-11-23T11:44:59Z
   - `blind-estate/v2-full/test.json` — added by MSX-147 (see its report)
   - `data/longmemeval_oracle.json` — added by MSX-149 (see its report)
2. **The enforcement** — new module `crates/mneme-bench/src/provenance.rs`:
   `load_set` (dataset.rs) and `load_partition` (partition.rs) now pass the
   exact bytes read through `verify_dataset` before parsing. The verifier
   walks up from the dataset's directory to the nearest `provenance.json`;
   if a ledger governs the tree, a missing entry refuses the load
   ("unregistered dataset is not loadable") and a sha256 mismatch refuses
   it ("the dataset changed after its freeze entry was recorded").
   Datasets outside any ledger's tree (the donor dev set in
   `~/workspace/city/...`, temp fixtures) load unverified — no ledger
   governs them, and the module says so in its docs.
3. **The proof** — unit test `mismatch_and_missing_entry_refuse_match_loads`
   in provenance.rs: no-ledger loads; correct-hash loads; tampered bytes
   refused with the mismatch error; unregistered second dataset refused
   with the no-entry error.

## Evidence

- `cargo test -p mneme-bench -j 1 --offline` — EVIDENCE PENDING (see the
  wave-6 partD file for the run outcome; the box's exec write layer was in
  an EPERM outage window during this lane — the exact errors are recorded
  there).

## Boundary

The ledger covers every dataset the harness loads from inside the
memory-system tree. It does not retroactively hash result artifacts
(outputs), and it does not govern donor-tree datasets, which predate the
ledger and live under a different root.

Verdict: **PENDING-RUN** (code + ledger complete; test evidence in the part file)
