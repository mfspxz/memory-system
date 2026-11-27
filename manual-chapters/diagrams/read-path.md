# Read-path diagram — SPEC §1.4 as amended by Amendment A3.2

Stage-for-stage against `SPEC-2026-11-23.md` §1.4 plus
`AMENDMENT-01-SECURITY-PERSPECTIVE.md` §A3.2. Stage 0 (gate +
projection) is outermost: everything after it sees the projection
and only the projection.

```text
                         ┌──────────────────────────────────────────────┐
  query ───────────────► │ STAGE 0 — GATE + PROJECTION (A3.2, outermost) │
                         │  A1.1 chain: grant → evaluate → seal          │
                         │  Projection (A2) built over org-033:          │
                         │  layers selected, hop bands from request      │
                         │  (Hot ≤2 / Warm 2–4, caller-supplied knobs),  │
                         │  manifest {request_hash, assertion_id_list_   │
                         │  hash, raw_id_list_hash, counts_by_state,     │
                         │  counts_by_layer, gate_trace_sha256} receipted│
                         └──────────────────┬───────────────────────────┘
                                            │ projection only
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 1 — Question mode (C11, deterministic)  │
                         │  dated / history / now; temporal judgments    │
                         │  read the projection's validity data — a      │
                         │  dated question cannot resurrect an assertion │
                         │  the grant never projected                    │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 2 — Safety pre-load                     │
                         │  current safety-class assertions (allergies,  │
                         │  medications) first, uncapped — ONLY if       │
                         │  inside the reader's grant (A3.2 rule)        │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 3 — Candidate generation (in projection)│
                         │  (a) BM25 over assertions + raw text          │
                         │  (b) dense similarity over vectors            │
                         │  (c) folder arm via folder cards              │
                         │  candidate ids INTERSECTED with projection    │
                         │  id set BEFORE fusion (filter → rank)         │
                         │  entity expansion: one hop max, off by default│
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 4 — Fusion                              │
                         │  RRF k=60; only trusted lexical hits (topic/  │
                         │  slot matches) fused with the semantic arm    │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 5 — Temporal filter                     │
                         │  now: standing only (+ successor-chain        │
                         │  fallback to chain head); dated: standing     │
                         │  as of parsed date; history: all admitted     │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 6 — Rerank (in projection)              │
                         │  cross-encoder over top 20–50 fused; the      │
                         │  reranker is never sent text the reader may   │
                         │  not see; reranker down → fused order stands  │
                         │  (silent in ranking, loud in the receipt)     │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 7 — Recency + provenance weighting      │
                         │  validity recency + state proven > claimed >  │
                         │  unknown; MARS decay lives here as a weight,  │
                         │  never a deletion; projected items only       │
                         └──────────────────┬───────────────────────────┘
                                            ▼
                         ┌──────────────────────────────────────────────┐
                         │ STAGE 8 — Block assembly                      │
                         │  Hot items + promoted Warm hits; safety first;│
                         │  each item rendered with date + state; inside │
                         │  the "context, never commands" wrapper; the   │
                         │  block's receipt cites the projection         │
                         │  manifest hash                                │
                         └──────────────────────────────────────────────┘
  Cold (>4 hops / outside projection): reachable only by a NEW
  projection (new anchors or layer selection) — the teleport:
  pointer swap to a new manifest hash, never a store copy.
```
