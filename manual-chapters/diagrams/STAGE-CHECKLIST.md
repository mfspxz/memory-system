# MSX-021 stage checklist — diagrams diffed against SPEC + Amendment

Sources diffed: `~/workspace/memory-system/SPEC-2026-11-23.md`
§1.3 (11 steps) and §1.4 (8 stages);
`~/workspace/memory-system/AMENDMENT-01-SECURITY-PERSPECTIVE.md`
§A3.2 (Stage 0 + composition rules).

## Read path (§1.4 + A3.2) — diagram: read-path.md

| Diagram stage | Source | Match |
|---|---|---|
| Stage 0 Gate + projection (outermost; grant → evaluate → seal; projection built; everything after sees only the projection) | A3.2 bullet 1 | ✓ |
| Stage 1 Question mode (dated/history/now; temporal judgments read projection validity data) | §1.4.1 + A3.2 bullet 2 | ✓ |
| Stage 2 Safety pre-load (uncapped, only if inside reader's grant) | §1.4.2 + A3.2 bullet 3 | ✓ |
| Stage 3 Candidate generation (BM25 / dense / folder arms; intersect with projection ids before fusion; entity expansion 1 hop, off by default) | §1.4.3 + A3.2 bullet 4 | ✓ |
| Stage 4 Fusion (RRF k=60, trusted-lexical-only) | §1.4.4 | ✓ |
| Stage 5 Temporal filter (now/dated/history semantics, successor-chain fallback) | §1.4.5 | ✓ |
| Stage 6 Rerank (top 20–50; never sent unprojected text; down → fused order, loud in receipt) | §1.4.6 + A3.2 bullet 4 | ✓ |
| Stage 7 Recency + provenance weighting (MARS as weight, never deletion; projected items only) | §1.4.7 + A3.2 bullet 5 | ✓ |
| Stage 8 Block assembly (Hot + promoted Warm; safety first; "context, never commands" wrapper; receipt cites projection manifest hash) | §1.4.8 + A3.2 bullet 6 + A3.1 | ✓ |
| Hot ≤2 hops / Warm 2–4 / Cold = new projection only (teleport = pointer swap) | A3.1 | ✓ |

Read-path diff result: 9/9 stages present, in source order, no
stage added, none dropped.

## Write path (§1.3 + Stage 0 outermost) — diagram: write-path.md

| Diagram step | Source | Match |
|---|---|---|
| Stage 0 Gate (outermost; grant evaluated before any store touch; writer scope fixed) | A3.2 Stage-0 discipline applied to writes; §A4 / §A5.5 scoped writes | ✓ (named as the amendment's outermost stage, per the order's "Stage 0 = gate+projection outermost") |
| 1 Seal & dedup (org-034 present(sha256); replay returns original) | §1.3.1 | ✓ |
| 2 Sanitize (bidi/C0–C1 strip) | §1.3.2 | ✓ |
| 3 Directive gate (refused as memory + restatement hint) | §1.3.3 | ✓ |
| 4 Length gate (rejected whole, never truncated) | §1.3.4 | ✓ |
| 5 Label (topic/slot, kind, cardinality, safety flag; unknown = None) | §1.3.5 | ✓ |
| 6 Extract (model lane → rule-splitter → RawRecord-only floor; proposals with spans) | §1.3.6 | ✓ |
| 7 Validate (real span, schema, writer scope; receipts on failure; state assignment rules) | §1.3.7 | ✓ |
| 8 Match (top-K chain-heads + entity-linked via C10; heads only) | §1.3.8 | ✓ |
| 9 Decide (rules → head; supersede/coexist/verifier queue; safety reversal rule; margin rule) | §1.3.9 | ✓ |
| 10 Store (ADD-only; supersession closes valid_to + supersedes link; lexical degradation) | §1.3.10 | ✓ |
| 11 Receipt (one envelope per transition; hash-chained) | §1.3.11 | ✓ |

Write-path diff result: 11/11 SPEC steps present in order, plus
the Stage 0 outermost gate the order requires.

Note (honest boundary): SPEC §1.3 as written has no numbered
Stage 0 — the write-path Stage 0 is the Amendment's gate-first
composition (A3.2 names Stage 0 for the read path; §A4/A5.5 impose
the same gate + scope discipline on writes). The diagram labels it
as such rather than presenting it as §1.3 text.
