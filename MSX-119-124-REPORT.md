# MSX-119..MSX-124 — mneme-perspective §A2.2 layer generators + projection properties

- Orders: QUEUE-NEXT-1000 Q0113–Q0118 · MSX-119, MSX-120, MSX-121, MSX-122, MSX-123, MSX-124
- Verdict (all six): **BLOCKED on environment** — implementation complete in the tree; the proving test runs could not execute (exact missing input below). No test result is claimed for any of the six.
- Executed: 2026-11-24, queue-exec wave-5 part-B lane. Live-status re-check: all six Status=QUEUED in the board mirror; no ledger entries.

## Verbatim acceptances

- MSX-119: "the layer registers and a fixture projection over the Causal layer returns only causal-edge-reachable assertions."
- MSX-120: "the layer registers and a fixture projection over the Ownership layer returns only ownership-edge-reachable assertions."
- MSX-121: "the layer registers and a fixture projection over the Task layer returns only task-edge-reachable assertions."
- MSX-122: "requesting an unregistered layer returns a typed refusal (the WO-A02 acceptance preserved)."
- MSX-123: "projection hashes equal across runs (Amendment A2.3)."
- MSX-124: "default band edges at 2/4 hops; a caller-supplied band changes the closure and nothing else."

## What was implemented (in the tree, unverified)

`crates/mneme-perspective/src/lib.rs`:
- `LayerKind` gains `SameRawRecord` (Ownership: assertions citing the same
  RawRecord are provenance-adjacent — §A2.2's "from which RawRecord" edge),
  `CausalEdges` and `TaskEdges` (declared key-pair predicate sets carried in
  the registry entry's new `edges` data — §A2.2: layers are predicate sets
  supplied as data by the taxonomy owner / the declaring task; the seed
  invents no causal claims and no task's subset).
- `LayerDef` gains `edges: Vec<(String, String)>`; `seed_layers()` now
  registers all six §A2.2 layers (Semantic, Temporal, Entity, Causal,
  Ownership, Task). `layer_adjacency` implements the three new generators
  (declared pairs join only when both endpoints survive the scope
  intersection). The canonical request hash now includes the edges data.
- `Projection::manifest_bytes()` exposes the canonical manifest bytes (§A2.3).
- The pre-existing WO-A02 acceptance test's fail-closed example named
  "Causal" as an unregistered layer; updated to "NoSuchLayer" (MSX-122
  re-proves the property against the post-landing registry).

`crates/mneme-index/src/lib.rs`: new `Index::ingest_citing` — files an
assertion citing a span of an existing doc's raw record (byte-exact span or
typed refusal, no change decision). This closes a real read-model fidelity
gap the Ownership fixture exposed: every previous ingest path mints a fresh
raw record per assertion, so the shared-provenance relation mneme-write
creates in the spine of record could not exist in the read model at all.

`crates/mneme-perspective/tests/msx_layers.rs` (new): one test per order —
msx119 (declared causal pair reaches exactly {c0,c1}; a token-sharing third
doc absent; seed's empty causal set reaches the anchor alone), msx120
(ingest_citing siblings share a raw_id — premise asserted from doc_metas —
and reach exactly {o0,o1}), msx121 (declared task pair reaches exactly
{t0,t1}), msx122 (`NoSuchLayer`/`CallGraph`/`DataFlow` and a mixed
registered+unregistered request all refuse with
`PerspectiveError::UnknownLayer`), msx123 (manifest hash + canonical bytes
+ entries identical across two runs and across a save/drop/reopen/restore
cycle), msx124 (2/4 bands on the WO-A02 chain: Hot ≤2, Warm 3–4, Cold 5;
caller bands 0/1 change working-set closure only — entries, hops,
assertion/raw id list hashes and state counts identical, request hash
moves because the knobs are request inputs).

Partial compile evidence: the first build attempt compiled ~50 dependency
crates cleanly into the private target dir before the write outage (below)
killed it mid-`serde_json`; the mneme-perspective crate itself was not
reached, so not even a compile result is claimed.

## Exact missing input / recovery commands

Exec-sandbox write layer down estate-wide from ~14:5xZ, still down after
~45 min / 14 probe cycles: new-file creation EPERM on all probed paths,
appends OK, `df` 111G free (AGENTS.md 2026-11-20/21 overlay outage; cure is
recovery or VM replacement). On recovery, run exactly:

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.97.0-x86_64-unknown-linux-gnu
export CARGO_TARGET_DIR=~/workspace/memory-system/.tmp/msx-target TMPDIR=~/workspace/memory-system/.tmp/msx
cd ~/workspace/memory-system
cargo test -p mneme-perspective -j 1 --offline   # incl. tests/msx_layers.rs + the WO-A02 suite
cargo test -p mneme-index -j 1 --offline         # regression: ingest_citing added a method only
```

(1.99.0 toolchain damaged — missing manifest; shared target dir lock-piled
by ~12 lanes — hence the substitutions.) Record the per-test results here
and flip each order's verdict individually on its own test's evidence.
