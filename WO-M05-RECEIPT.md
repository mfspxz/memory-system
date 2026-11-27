# WO-M05 RECEIPT — mneme-conflict (conflict engine)

Status: BUILT. Clean-room from SPEC §4/§1.3/§2.1 behavior only; no donor code or text used (donor is BSL 1.1).
Crate: `crates/mneme-conflict` (lib.rs engine + spine.rs adapter), workspace member.

## What it is

- Deterministic relation classification per pair (`ConflictEngine::prepare`): Jaccard over content tokens (milli-fixed for byte-stable receipts), shared anchor tokens, attribute-anchor flag (shared token naming the valued aspect — rate/shifts/card/permit class; proper nouns do not qualify), same-slot + cardinality from mneme-filter labels, transition / additive / accessory / reversal markers, restates() (content-token sequence equality — digit-only changes and swapped content words are NOT restatements), temporal overlap, state pair.
- Rules layer (`decide`), in order: event guard (events never retire; a full change shape on an event pair escalates as `event_change_suspected`) → subject/scope/actor guards → safety guard (safety facts retire only via a reversal naming the item; otherwise same-slot/anchored retirement is REFUSED) → duplicate suppression (J ≥ 0.85 + restates) → additive guard → accessory guard → supersession paths (slot transition / attribute-anchor transition / overlap transition at J ≥ 0.5) → near-tie margin escalates → wrong-retirement protection (below).
- Wrong-retirement protection: a provisional retirement of a Proven assertion is REFUSED when the newcomer is Unknown-state (`proven_state_guard`) or when the pair carries no evidence (no shared anchor and J < floor) (`proven_evidence_guard`); a non-Proven retirement lacking evidence escalates (`insufficient_evidence`).
- Batch discipline (`decide_all`): the anchor path retires at most one head per new fact (best overlap; ties → lowest old id); shadowed anchor supersessions demote to Escalate (`anchor_shadowed`). Slot-path supersessions exempt (a statement can replace two slot facts).
- Every decision carries a `DecisionReceipt`: new/old ids, decision, rule, full classified inputs, and `inputs_sha256` over the canonical input payload (kind `conflict_decision`, caller-appended — same pattern as mneme-filter; the engine owns no chain).
- Config is caller-supplied (`ConflictConfig`, no Default). Donor reference constants exported: duplicate Jaccard 0.85, conflict floor 0.5.
- Spine adapter (`spine.rs`): builds FactViews from mneme-spine assertions (verbatim text via provenance span, filter labels, subject from the assertion, actor/scope from the raw record), takes live heads from `lookup_current`, and applies outcomes — Duplicate files nothing, first Supersede goes through `spine.supersede` (original never mutated), Refuse/Escalate file the newcomer and retire nothing. Mutates nothing outside the memory system's own store; sources are read-only.

## Tests — `cargo test -p mneme-conflict -j 1`: 23/23 green

- pair_suite: 20 named guard tests (duplicate, digit-change, swapped-words, slot transition/unsettled, multi-valued coexist, subject/scope/actor guards, additive, accessory, events ×2, safety refuse + safety reversal + safety unrelated, Proven evidence refuse, Proven state refuse, unproven escalate, determinism).
- spine_integration: 2 (below).
- blind_acceptance: 1 (below).

## Acceptance evidence

- **Change case from Blind-Estate v1** (`tests/blind_acceptance.rs`, loaded via mneme-bench): pedicab shifts change — old "I usually work Friday to Sunday, 10am to 6pm, no night shifts." → new "I switched my regular shifts to Thursday to Monday, 9am to 5pm, …". No shared slot label, J ≈ 0.05. Engine: **Supersede (`anchor_transition`)** — correct. Same pair through the live-heads adapter over the full scenario: predicted. Baseline check on the same pair (scorer): **bm25 misses it**; sim catches it.
- **Wrong retirement refused, receipted** (two layers): pair-suite `safety_retirement_without_reversal_is_refused` (Proven medication fact vs a switch statement → RefuseRetirement `safety_reversal_required`, receipt payload asserted incl. `inputs_sha256`) and `proven_retirement_without_evidence_is_refused` (Proven card fact, transition wording but zero shared evidence → Refuse `proven_evidence_guard`). Through the real spine (`spine_integration::safety_retirement_refused_through_the_spine`): refusal leaves the Proven head standing, no `assertion_superseded` receipt is written, chain verifies.
- **Determinism**: `determinism_byte_identical_across_runs` — two engines over a 4-pair battery produce byte-identical receipt payloads; the scorer example run twice produces identical output.
- Clean supersede through the spine also proven: Visa→Mastercard retires via `slot_transition`, lineage length 3, original's `valid_to_ms` untouched, chain verifies.

## Blind-Estate v1 change detection (rules-only, `examples/score_blind.rs`)

| system | change recall | precision | wrong retirements |
|---|---|---|---|
| mneme-conflict (rules) | 27/154 (17.5%) | 27/58 (46.6%) | **15** |
| sim floor (WO-M01) | 68/154 (44.2%) | — | 30 |
| bm25 floor (WO-M01) | 81/154 (52.6%) | — | 32 |

Read: the rules layer is a high-precision, low-recall floor by design — it retires only what the guards prove, and escalates the rest to the semantic head (WO-M09): 86 escalations in this run, incl. 2 gold pairs routed as `event_change_suspected`. Wrong retirements are half the better baseline floor. Recall gaps, aggregate-diagnosed: gold pairs with no transition wording and no slot label (bare value restatements) and pairs whose shared tokens name no known attribute — head territory per SPEC §4. Two measured liabilities for later units: the filter's `residence` slot over-fires (8 of the 15 wrong retirements; the scorer's possessive-only subject extractor contributes), and the filter labels weekday-bearing standing facts (rates, shift patterns) as Event — 28 gold pairs sit behind the event guard, none retired.

First scorer run before the anchor tightening: recall 39/154, precision 21.2%, wrong retirements 80 — the attribute-anchor requirement + best-candidate discipline is what fixed the wrong-retirement class (aggregate rule tallies in the example output).

## Workspace-root run

The M06 lane's report — `examples/score_blind.rs` failing on `PairInputs.new_slot` — is FIXED: the field never existed on `PairInputs`; the example now reads the slot from the view (`decisions_slot_of`). Proven by repeated full scorer runs above (the example compiles and executes end-to-end).

A bare workspace-root `cargo test` was attempted three times (2026-11-23 ~02:47–03:05 PST) and each time was blocked by a *different neighbor lane's in-flight edit*, never by mneme-conflict:

1. `comms-identity` — unresolved import `x25519_dalek::StaticSecret` (that lane fixed it minutes later).
2. `comms-lane` — test `anti_starvation_pacing_and_promotion` panicked at `crates/comms-lane/tests/lane_tests.rs:179`.
3. `mneme-index` — E0061 method-arity errors (signature change mid-edit in the M04/M06 lane's crate).

`cargo test -p mneme-conflict` is fully green and the example target compiles; the root run needs a moment when the comms + index lanes are both between edits — parent to re-run at lane settle.

## Boundary / gates

- RAM gate checked before builds (≥800 MB available throughout; builds `-j 1`, TMPDIR on real disk).
- No wsign (parent signs). No files outside `crates/mneme-conflict/`, the workspace member list, and this receipt.
