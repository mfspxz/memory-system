# Write-path diagram — SPEC §1.3 as amended (Stage 0 outermost)

Stage-for-stage against `SPEC-2026-11-23.md` §1.3 (steps 1–11),
with the gate + projection discipline of Amendment A3.2 / §A4
applied as the outermost stage: no write reaches step 1 without a
gate presentation, and validation (step 7) carries the writer's
granted scope (§1.7 / Amendment §A5.5 scope check).

```text
                         ┌──────────────────────────────────────────────┐
  incoming item ───────► │ STAGE 0 — GATE (outermost)                    │
                         │  grant presented → A1.1 chain evaluate → seal │
                         │  writer scope set fixed for this write; an    │
                         │  ungranted scope is refused here, typed,      │
                         │  before any store byte is touched             │
                         └──────────────────┬───────────────────────────┘
                                            ▼
  1. Seal & dedup — org-034 present(sha256(record)): a replay
     returns the original registration; never stored twice.
                                            ▼
  2. Sanitize (C4) — strip bidi / C0–C1 control characters.
                                            ▼
  3. Directive gate (C4) — instruction-to-the-assistant text is
     REFUSED as a memory, with a restatement hint (ASI06 front door).
                                            ▼
  4. Length gate (C4) — over the one-fact cap: rejected whole,
     never truncated; long inputs route to the extractor (step 6).
                                            ▼
  5. Label (C4) — topic/slot (first-match lexicon; unknown = None,
     never a guess), kind fact vs event, cardinality, safety flag.
                                            ▼
  6. Extract (C5, multi-fact inputs only) — lanes in measured
     order: (a) pinned model extractor via org-035, (b) deterministic
     rule-splitter fallback, (c) whole-message RawRecord-only floor.
     Emits proposals {text, subject hint, span → RawRecord}.
                                            ▼
  7. Validate (C6) — every proposal must cite a real span of a real
     RawRecord, match the assertion schema, and carry a scope the
     writer is allowed to write. Failures rejected WITH RECEIPTS.
     State: user-stated / extractor-inferred → claimed; tool/web →
     unknown + quarantine flag; proven only by corroboration or
     user confirmation.
                                            ▼
  8. Match (C7) — candidate old assertions: top-K most similar
     live chain-heads PLUS every live assertion sharing a named
     entity (C10 folder links). Only chain heads are eligible.
                                            ▼
  9. Decide (C7 rules first, C8 head for the rest) — duplicate
     suppression (Jaccard ≥ 0.85 + restates() refinement), slot
     conflicts → supersede / coexist per cardinality + wording;
     safety facts retire only via a reversal naming the item.
     Unsettled pairs → C8 change head: above high bar supersede,
     middle band → verifier queue (C9), below coexist; near-ties
     retire neither (margin rule).
                                            ▼
 10. Store (C2 + C3) — ADD-only append; a supersession closes the
     old assertion's valid_to and links supersedes; the old
     assertion stays retrievable in history/dated modes. Embedding
     inline if the encoder is up, else queued; every function
     degrades to lexical-only when the encoder is down.
                                            ▼
 11. Receipt — one lucidota-receipt/1 envelope per state
     transition (stored / superseded / refused / quarantined),
     hash-chained. No receipt, the transition did not happen.
```
