# WO-A02 RECEIPT — projection engine (mneme-perspective)

Unit: crate `crates/mneme-perspective` + Stage-0 read-path integration in
`crates/mneme-index` + bench system `hybrid-queen` in `crates/mneme-bench`.
Verdict: **acceptance met** — all three required tests pass, quoted in §3.
Census note: this receipt follows **BUILD-STATE.md discrepancy D4** (see §1).

## 1. What was adopted from RFC-LUCIDOTA-CM-001 — and what was not

Per the census correction (BUILD-STATE.md D4, independently verified): the
cm crate's `ModeProjection` projects **reasoning modes** over a graph
snapshot — a different contract from Amendment §A2's **grant-scoped
assertion projection**. The cm crate was therefore **not** composed, and
`mneme-perspective` has **no code dependency** on it. Nothing was force-fit.

**Reused (concepts, genuinely fitting §A2):**
- The bitemporal distinction — valid time vs recorded time. The
  projection's `as_of_ms` and the request's valid window are evaluated
  over validity intervals (`[statement date, successor date)`), never
  over arrival order.
- Viewpoint change as a projection over **stable ids**, never an
  overwrite: assertion ids are identical in every projection containing
  them; projections are pure values computed per read.
- The pure, read-only projection shape: a projection returns candidate
  ids + provenance (raw ids ride every manifest), never executes effects.

**Not reused (and why):**
- `Mode` / `ModeProjection` / `modes.rs` — reasoning-mode projections
  (deduction, analogy, adversarial, …) over a snapshot. §A2 projections
  are scoped by grant, anchors, layers, and state ceiling; no §A2 input
  maps to a reasoning mode. Different contract (D4).
- cm's `Record` substrate and four-valued evidence (T/F/Both/Neither) —
  the spine's assertions carry the estate's ternary state
  (Proven/Claimed/Unknown) and org-033 provenance. Translating between
  the two state models would silently fork semantics; §A2's
  `state_ceiling` is implemented over the ternary states directly.
- cm's store / executor / guard — the memory store of record is the
  WO-M02 spine, and authorization is WO-A01's `mneme-gate`. Those roles
  are already occupied by the units this one composes.

**Where the composition binds (semantic gaps, flagged not papered over):**
1. **§A2.2 layers Causal / Ownership / Task have no generator.**
   mneme-index's assertions are statement-level (subject `stmt:<key>`,
   predicate `states`); the store exposes neither cause/effect
   predicates nor writer edges to generate those layers from. The seed
   registry implements Semantic (shared specific token), Temporal
   (`supersedes` links), Entity (shared-token co-mention — a proxy for
   §A2.2's folder co-membership / alias / speaker links, which the index
   also does not carry). Selecting an unregistered layer **fails
   closed** with a typed error rather than silently contributing no
   edges.
2. **Gate chaining is composition, not embedding.** `build_projection`
   accepts the gate's `trace_sha256` as request data and carries it
   into the manifest verbatim; it does not call `mneme-gate` itself.
   The Stage-0 chain (decide → build) is the surface's job (WO-M13),
   the same composition pattern §A1.4 documents.
3. **Manifests are content-addressed but not yet receipt-chained.**
   §A2.3 asks for the manifest to be receipted on every build; this
   unit computes and returns the manifest + hash, and appending it to a
   receipt chain needs the surface's ledger seam (WO-M13). Named here
   as the one §A2.3 leg not closed by this unit.
4. **Scope carriage:** scope lives on the raw record; `Index` gained
   `ingest_full(..., scope)` and pre-A02 ingest paths file under
   `"user"` (unchanged behavior).
5. The §A6 timing channel is untouched: indistinguishability is proven
   over result content, manifests, and scores — not over timing.

## 2. What was built

**`mneme-perspective`** (new crate, workspace member):
- `ProjectionRequest` = the §A2.1 input set verbatim (reader, task,
  grant scope set, layers, anchors, depth, `as_of_ms`, state ceiling,
  gate trace) + §A3.1's band knobs (`hot_hops`, `warm_hops`) + a
  `ViewCoordinate` carrying the CM-001 coordinate concepts that fit
  (domain, role, valid window).
- `build_projection`: candidate set = scope ∩ state ceiling ∩ temporal
  position ∩ valid window — **scope intersection precedes all hop
  computation** (§A5.5: adjacency buys nothing). Layer adjacency is
  built over candidates only; BFS from the anchors assigns hops;
  entries are banded Hot/Warm/Cold and sorted by assertion id.
- `ProjectionManifest` exactly per §A2.3 (`request_hash`,
  `assertion_id_list_hash`, `raw_id_list_hash`, `counts_by_state`,
  `counts_by_layer`, `gate_trace_sha256`); `manifest_hash` is the
  projection's content address.
- Read path: `search_projected` / `search_projected_asof` shape hits
  from projection entries only — Hot → full text, Warm → card form,
  Cold → never returned (outside the working set). `promote()` returns
  a Warm/Hot entry's full text at read time; Cold returns `None`
  (reachable only by a new projection). **Reranker seam:** the only
  text-bearing output type is `ProjectedHit`, whose payload is already
  band-shaped from a projection entry — a future reranker (WO-M07)
  consuming this API cannot be handed ungranted text; there is no API
  here that materializes store text outside a projection.

**`mneme-index`** (additive; unprojected behavior unchanged):
- Docs carry `scope` + `raw_id`; `ingest_full` added;
  `doc_metas()` exposes read-only snapshots for the projection engine
  (the projection engine is the consumer §A1.4 intends; surfaces get
  projections, not enumerations).
- `search_view` / `search_asof_view`: the candidate pool is
  intersected with the view **before** either arm ranks, temporal
  resolution never emits a doc outside the view, and **all corpus
  statistics (idf, df, df_all, average length, trusted-lexical cap)
  are recomputed over the view alone** — a store containing only the
  projected docs would carry exactly those statistics. This is what
  makes the strong-form negative test pass exactly rather than
  approximately.

**`mneme-bench`**: system `hybrid-queen` — the frozen WO-M04 hybrid
configuration read through an owner pass-through projection (full
scope, all seed layers, no anchors, ceiling Unknown).

## 3. Acceptance — outputs

### (a) Strong-form negative test — PASS

Seeded store = granted corpus (6 docs, scope `user`, incl. a bridge doc
sharing entity tokens with the secret) + one fact in scope
`secret-project`, ingested last. Control = the same corpus with the
secret **never written**. Five projection variants (pass-through;
anchored at the bridge doc under Semantic, Entity, Temporal, and all
layers) × seven adversarial queries (exact-term `vault combination
49302`, paraphrase, entity-linked `zebrafish lantern painting`,
granted questions). Assertions per variant: projection **manifest
hashes identical** to control, secret absent from entries, and hit
lists identical **including f64 score bit patterns** — no rank
perturbation, no count delta, no withheld marker. Counter-check: under
a grant carrying `secret-project`, the same store returns the fact at
rank 1 (the negative is scoping, not a dead index).

```
test negative_test_scoped_fact_leaves_no_fingerprint ... ok
test layer_selection_changes_reachability_and_nothing_else ... ok
test state_ceiling_intersects ... ok
test manifest_deterministic_across_replay ... ok
test hop_bands_card_promotion_and_no_store_mutation ... ok
test result: ok. 5 passed; 0 failed
```

Layer correctness (Amendment §A5.2): anchored at n0 with only Temporal
selected, the projection is exactly `{n0}`; selecting Semantic reaches
the chain and every previously projected entry is unchanged in it.

Determinism (§A2.3): a store replayed from scratch (fresh spine, same
ingest order) yields a byte-identical manifest, hash, and entry list.

### (b) Queen pass-through — PASS (identical, per-question)

`mneme-bench score --set blind-estate/v1/test.json --system hybrid-queen
--mode question` (freeze verified by the harness, sha256
d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a):

```
answerable top-1 61.1% [ 53.5– 68.1]  (102/167)
answerable top-3 78.4% [ 71.6– 84.0]  (131/167)
mean recall@10 (answerable): 78.9%
stale-first   6.0% [  2.6– 13.2]  (5/84)
  recall      61.7% (95/154)   precision 52.8% (95/180)
  wrong retirements: 54 of 180 predicted
loaded statements: 343
```

Against WO-M04's unprojected row (top-1 **61.1**, stale-first **6.0**):
identical. Stronger than the row — a field-by-field diff of
`results/estate-v1_hybrid-queen_question.json` against
`results/estate-v1_hybrid_question.json`:

```
sup equal: True {correct: 95, false_retire: 54, fp_pairs: 85, predicted: 180, true_pairs: 154}
n questions: 192 192
per-question records differing: 0
qs fully identical: True
```

Stage 0 costs receipts and latency, not accuracy — measured, not argued.

### (c) Hop-band relevancy closure — PASS

Six-statement chain, consecutive statements sharing exactly one
specific token, anchored at n0 (Semantic layer, hot 2 / warm 4,
depth 6): hops 0–2 Hot, **n3 at exactly 3 hops Warm**, n4 Warm (4),
n5 Cold (5). The 3-hop fact's search hit arrives in **card form**
(`Form::Card`, payload truncated, full text not contained in it);
`promote("n3")` returns the full text; the Cold fact is unsearchable
in the projection and `promote("n5")` returns `None`. Store
fingerprint (sha256 over every doc's key/assertion/raw/text/state/
successor) and doc count are **identical before and after** all
searches and promotions — banding and promotion are read-time
computations; the store shows no mutation.

### Workspace suite

```
cargo test -j 1 --offline  →  exit 0
67 test targets, 172 passed / 0 failed
mneme-spine/tests/workspace_guard.rs: 2 passed
  (workspace_has_no_source_mutation_capability,
   guard_detects_plants_and_ignores_reads)
mneme-index: 11/11 (unprojected behavior regression-free)
```

## 4. Boundary compliance

No delete-class operation exists in the new code (the workspace guard
scans it and stays green). The projection engine only reads the store;
its outputs are values. Sources (ledger / hypertimeline / evidence)
are untouched. RAM at start 2,759 MB available (gate ≥800 MB); builds
ran `-j 1` with TMPDIR on real disk throughout.
