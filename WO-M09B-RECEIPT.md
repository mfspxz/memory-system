# WO-M09B RECEIPT — D13 attack: review channel + rule-signal features for the change head

## GATE VERDICT: PASS — change-head-v2 ships enabled

Pre-registered gate (design frozen before implementation,
`.tmp/m09b/DESIGN.md`): the v2 head ships `default_enabled: true` iff
training calibration is feasible with positive gain AND the single
Blind-Estate v2 final check shows combined recall above rules-only at
wrong retirements ≤ 4 (the WO-M09 bound class). All three held:

| Blind-Estate v2 (frozen, single final-check run) | change recall | precision | wrong retirements |
|---|---|---|---|
| rules-only (mneme-conflict) | 1/143 (0.7%) | 25.0% | 2 |
| combined (rules + head v1, WO-M09) | 3/143 (2.1%) | 30.0% | 4 |
| **combined (rules + head v2, as shipped)** | **51/143 (35.7%)** | **92.7%** | **3** |

**What the pass does and does not mean.** The combined system's frozen-set
recall moved 2.1% → 35.7% and precision to 92.7%, at wrong retirements
inside the bound — the escalation channel, nearly silent on v2 under the
v1 head (139/145 abstentions), now fires on the event-shaped standing-fact
class it was retrained over, and the new review channel adds 6 correct /
0 wrong on this set. Absolute recall is still below the SPEC §2.3 donor
class (~55%): **D13 remains open.** The remaining v2 misses are dominated
by pairs no pair-level channel can reach and by head abstentions on
classes the training surfaces barely contain. This WO is a large,
measured step on D13, not its closure. Ladder boundary for everything
below: **TEST-VERIFIED** (frozen-set bench evidence; nothing here is
operationally verified).

## 1. Before-evidence (treatment step 1 — reproduced before any change)

Freeze hashes verified 2026-11-23: v1 `test.json` sha256 `d84c6314…53d00a`,
v2 `test.json` `c2a9953f…2987`, donor `dev.json` `93ed8e6a…52501` — all
match the WO-M01/WO-M09 freeze records. No new evaluation set was created
by this WO (brief step 3 satisfied vacuously); v2 was used exactly once,
as the final check, after all tuning was complete.

Baseline reproduction (`score_combined`, shipped change-head-v1), run
BEFORE any M09B code change and re-run AFTER the protocol refactor —
identical both times (evidence: `results/m09b-before-v1.txt`):

| Blind-Estate v1 | change recall | precision | wrong retirements |
|---|---|---|---|
| rules-only (mneme-conflict) | 27/154 (17.5%) | 46.6% | 15 |
| combined (rules + head v1, as shipped) | 33/154 (21.4%) | 48.5% | 16 |

Head v1 on v1: 70 escalations decided — 15 supersede proposals
(6 correct), 1 coexist, 54 abstain, 0 guard refusals.

## 2. Diagnosis — where the missed gold pairs die (v1, rules protocol)

New diagnostic example `crates/mneme-head/examples/diagnose_missed.rs`
(DeepSeek-drafted under a fixed API spec, verified line-by-line). Its
output reconciles exactly with WO-M09's narrative (127 missed; 6 reached
the head). Missed gold by fate at ingest time
(`results/m09b-diagnose-v1.txt`, dev in `results/m09b-diagnose-dev.txt`):

| fate | v1 count |
|---|---|
| coexist / no_conflict | 61 |
| coexist / event_never_retires | 28 |
| old_not_a_head (chain effect — unreachable by pair channels) | 10 |
| coexist / multi_valued_slot | 9 |
| not_a_candidate (unreachable by pair channels) | 6 |
| escalated, head missed | 6 |
| coexist / additive_marker | 3 |
| coexist / accessory_guard | 2 |
| coexist / different_subject | 2 |

Missed-coexist gold predicates (v1, of 105): different_value 103,
shared_anchor 105, transition 54, attribute_anchor 28, same_slot 20.
Ceiling for any pair-level channel on v1: 138/154 (89.6%).

## 3. The change (treatment step 2 — smallest targeted)

mneme-conflict is **untouched** — the rules-only rows are byte-identical
before and after (proven by the §1 reproduction and the unmodified
`v1_continuity_matches_shipped_state` test). All changes are inside
mneme-head:

- **Review channel (jurisdiction widening).** Pairs the rules decided
  Coexist under `event_never_retires` / `no_conflict` /
  `multi_valued_slot` AND carrying a changed value (both discriminating
  sets non-empty) route to a v2 head (`is_review_case`,
  `TrainedHead::decide2`, protocol routing in `run_set_impl`). Guard
  verdicts (additive, accessory, subject/scope/actor, safety) are
  protections and are never routed. Keep-one discipline spans both
  channels; band semantics and guard composition run through the single
  shared `decide_scored` path, so the channels cannot drift apart.
- **Rule signals as features.** `feature_vector2` = the 26 v1 features in
  frozen order + 14 appended (`FEATURE_NAMES_V2`): the 3 review-rule
  one-hots, `review_channel`, `old_is_event`, `new_is_event`, and 8
  interaction features (transition × anchor, anchor density,
  discriminating asymmetry, attribute-anchor × transition,
  same-slot × different-value, mid-Jaccard band, event × different-value,
  multi × transition) selected deterministically from DeepSeek's 10
  proposals — each verified computable from PairInputs/FactView only;
  2 dropped as duplicates of kept features.
- **Band re-shape.** Same band semantics; the band was re-calibrated on
  the training sets over the WO-M09 grid under the WO-M09 feasibility
  rule (combined wrong ≤ rules + 2 on training sets; maximize combined
  correct).
- **Compatibility.** `decide()` and the v1 model path are byte-identical
  (decide2 on a v1 head delegates to decide; the protocol routes review
  cases only to v2 heads). `train_weights` now sizes from the samples'
  feature width — identical output for 26-wide samples. One latent bug
  found and fixed on the way: the epoch gradient buffer still used the
  fixed v1 width and panicked on 40-wide samples; it now follows the
  weight vector.

Training collection (`collect_cases`, rules-evolution convention as
WO-M09): dev 6 escalations (3 pos) + 62 reviews (12 pos); v1 86
escalations (6 pos) + 1,091 reviews (96 pos). **Total 1,245 samples,
117 positives** — vs WO-M09's 92 samples / 9 positives.

## 4. Training + calibration (training surfaces only: dev + v1)

Variants A–D pre-committed (WO-M09 schedules; C/D carry the measured
class-ratio positive weight 1128/117 ≈ 9.64). Full protocol calibration
runs on dev+v1 (rules-only there: 29 correct, 16 wrong):

| variant | schedule | best band | training combined gain | wrong Δ |
|---|---|---|---|---|
| A | 400 ep, lr 0.5, L2 0.01, w=1 | [0.40, 0.45] | +15 | +2 |
| **B (selected)** | 2000 ep, lr 1.0, L2 0.001, w=1 | **[0.55, 0.60]** | **+17** | **+2** |
| C | as B, w=9.64 | — | no feasible band point | — |
| D | 4000 ep, lr 1.0, L2 0.0001, w=9.64 | — | no feasible band point | — |

The class-ratio weighting that won WO-M09 is infeasible here at every
band point: with the review channel's negative mass, upweighted positives
blow the wrong-retirement tolerance everywhere. Recorded as measured,
not tuned around. Selected weights on training samples: AUC 0.8431;
positive p ∈ [0.0133, 0.8843], negative median 0.0422. Model file:
`crates/mneme-head/model/change-head-v2.json`, sha256
`537ece51d8a3b411f31a5077f47ec877b99707fe645ad1390025b08a101a6358`
(41 weights; provenance — sets + hashes + counts + calibration 46/18 —
embedded in the file). Full trainer output:
`results/m09b-train-head2.txt`. (The trainer ran in release profile
after a service restart killed the debug run mid-grid; the method —
grid, variants, feasibility — is identical, and the release run's
integer collection counts and rules row reproduce the debug run's
exactly: 1,245 / 117, 29 / 16.)

## 5. After numbers

Blind-Estate v1 — a **training surface**, continuity only
(`results/m09b-after-v1.txt`):

| system | change recall | precision | wrong retirements |
|---|---|---|---|
| rules-only | 27/154 (17.5%) | 46.6% | 15 |
| combined (head v1) | 33/154 (21.4%) | 48.5% | 16 |
| combined (head v2) | 44/154 (28.6%) | 57.1% | 17 |

Head v2 on v1: escalation channel 75 decided — 20 supersede (17 correct,
3 wrong), 74 abstain; review channel 1,035 routed — 19 supersede
(16 correct, 3 wrong), 1,016 abstain. (Escalations decided differ from
the v1 head's 70 because head retirements change head evolution
downstream — the protocol effect WO-M09's calibration design exists to
capture.)

Blind-Estate v2 — the gate: see the verdict table at the top
(`results/m09b-after-v2-final-check.txt`). Channel anatomy there:
escalations 144 decided — 51 supersede (50 correct, 1 wrong), 3 coexist,
96 abstain; review 912 routed — 6 supersede (6 correct, 0 wrong),
2 coexist, 904 abstain. Wrong-retirement accounting reconciles exactly:
rules 2 + head 1 = combined 3.

## 6. Wrong-retirement bound (treatment step 4)

The WO-M09 bound class on the 143-pair frozen set is ≤ 4 (rules-only 2 +
tolerance 2). The shipped combined system records **3** — inside the
bound, with the escalation channel contributing the single head wrong
retirement and the review channel none. On the training sets the
calibration feasibility rule (≤ rules + 2) held at the selected point
(18 vs 16).

## 7. Workspace gate (treatment step 5)

Full workspace `cargo test -j 1 --offline`: **272 passed / 0 failed**
across 98 result sections (baseline at WO-FIX-5 close: 256 / 0; the +16
is this WO's 6 new tests plus 10 landed by concurrent lanes since).
mneme-head: 7/7 WO-M09 tests (incl. the v1 continuity regression,
unmodified) + 6/6 new WO-M09B tests — review predicate selection, v2
feature extension discipline (first 26 entries unmoved), v1-head
delegation, review band semantics, review safety-guard composition,
settled-pair abstention. Zero warnings in the crate. Evidence:
`results/m09b-workspace-test.txt`. RAM gate held throughout (≥ 800 MB
available at every check; builds `-j 1`, TMPDIR on real disk).

## 8. Generation provenance (DeepSeek, per the work order)

DeepSeek — pin `deepseek/deepseek-chat` via the estate DeepSeek route
(served `deepseek-flash`, DeepSeek's own alias resolution, reported by
the route) — produced: the `diagnose_missed.rs` draft, the 10
feature-variant proposals (8 adopted after deterministic verification),
the `train_head2.rs` draft, and the `head2_tests.rs` draft. Every
artifact was compiled and test-verified deterministically before use;
verification caught and corrected three DeepSeek defects
(`Kind::Claim` does not exist; `HeadConfig`/`HeadProvenance` have no
`Default`; one unused import). The lib.rs core (`feature_vector2`,
`decide2`, the `decide_scored` refactor, `is_review_case`,
`train_weights` width fix) and the protocol routing are lane-written.
Note for the next lane: the `deepseek-chat` CLI truncates `--raw`
output at 4,000 chars and falls back to reasoning text — long
generations need the response's `content` field read separately
(`.tmp/m09b/ds_gen.py` is the glue used here).

## 9. Limits and what remains on D13

- D13 stays **open**: 35.7% frozen-set recall vs the ~55% donor class.
  The v2 head is conservative by calibration (abstention is its default
  posture); recall headroom lives in the 96 escalation + 904 review
  abstentions on v2, which more/better training positives — not a wider
  band — would have to earn against the same wrong-retirement bound.
- Bench views are all Claimed (the WO-M05 protocol), so guard
  composition on the review channel is proven by unit tests, not bench
  rows — same limit as WO-M09.
- 16 v1 gold pairs (old_not_a_head 10, not_a_candidate 6) are
  unreachable by any pair-level channel; reaching them is a
  candidate-generation / chain-repair question, not a head question.
- v2 is now spent for this head generation too: any further tuning
  needs a fresh frozen set (a v3 authoring WO) or the WO-M10 verifier
  verdict log as new training feedstock.
