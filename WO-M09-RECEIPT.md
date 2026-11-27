# WO-M09 RECEIPT — mneme-head (change head) + Blind-Estate v2 change split

## GATE VERDICT: PASS — the head ships enabled

Pre-registered gate (WO-M09 brief): on the frozen Blind-Estate v2 change set,
the combined system (rules + head) must beat the rules-only row run on the
same set — higher change recall at wrong retirements no greater than
rules-only + 2 — or the head ships opt-in default OFF.

| Blind-Estate v2 (frozen, first scored run) | change recall | precision | wrong retirements |
|---|---|---|---|
| rules-only (mneme-conflict) | 1/143 (0.7%) | 1/4 (25.0%) | 2 |
| **combined (rules + head, as shipped)** | **3/143 (2.1%)** | 3/10 (30.0%) | **4** |

Recall higher (3 > 1) and wrong retirements exactly at the tolerance bound
(4 = 2 + 2). Both conditions met; `default_enabled: true` in the model file
stands. Head detail on v2: 145 escalations decided — 6 supersede (2 correct,
4 wrong), 0 coexist, 139 abstain, 0 guard refusals; **0.5 µs per decided
pair** (donor bar ~0.7 s/pair).

**What the pass does and does not mean — stated plainly, because the
absolute numbers are the story.** v2 was authored (per this brief, from
WO-M05's named liabilities) to concentrate the classes the rules cannot
settle: bare value restatements with no change wording, weekday-narrated
standing facts, residence-slot traps. On that set the rules layer nearly
stops retiring at all (4 predictions), and the head — trained on v1/dev
escalations, a different population mix than v2's 145 (dominated by the
weekday/Event class) — abstains on 139 of 145. The combined system's
absolute recall (2.1% on v2; 21.4% on v1) is nowhere near the SPEC §2.3
donor class (~55%); D13's larger acceptance for the combined change system
remains **open**. The remaining recall does not live in the escalation
channel this head governs: on v1, only 6 of 127 missed gold pairs ever
reached the head as escalations — the rest were decided Coexist by the
rules or never became candidates. Widening the head's jurisdiction (or
feeding it WO-M10 verifier verdicts) is a new work order with its own
gate; nothing was tuned against v2, and v2 is now spent for tuning
purposes exactly as v1 was.

## Phase 1 — Blind-Estate v2 change split (frozen before any head work)

- 12 scenarios, 350 statements, 143 supersession pairs, 60 questions.
  New personas disjoint from v1: Sana Iqbal (Edmonton), Diego Fuentes
  (Halifax), Amara Okafor (Winnipeg), Yusuf Haddad (Ottawa).
- Procedure (WO-M01 discipline): 4 blind writers (schema + brief only;
  no code, no SPEC, no head features — the feature vector was fixed by
  the WO-M09 brief before authoring began), briefs mandating the trap
  classes as realism requirements; 2 independent relabelers re-derived
  all pairs and answers from label-stripped copies (writers 138 pairs,
  relabelers 137 each; union 144, 137 confirmed ≥2-of-3); 7 pair disputes
  + 2 answer disputes adjudicated case-by-case by the parent lane before
  freezing (6 adopted — five are bare restatements both relabelers
  missed, recorded in `blind-estate/v2/README.md` — 1 dropped as an
  addition mislabelled as a replacement; 2 answers resolved to unions).
- Freeze integrity gate (run at freeze time and re-run for this receipt):

      $ cd blind-estate/v2 && sha256sum -c FROZEN.sha256
      test.json: OK

  `test.json` sha256: `c2a9953f2bb01e5fd569f552adb8b5da3de65fd5429adfe60b4aabd1f7052987`
  The combined file was constructed programmatically from `parts/` and a
  derivation check re-derives it from the parts + the adjudication record
  and compares deep-equal — **OK** (the Primnox combined-vs-parts failure
  is gated, not trusted). `FREEZE.json` + `README.md` (full adjudication
  record) sit beside it.

## Phase 2 — the head (`crates/mneme-head`, workspace member)

- **Features (fixed, 26):** the DecisionReceipt feature payload —
  Jaccard, shared-anchor count, attribute anchor, transition / additive /
  accessory / restates / reversal markers, same-slot, temporal overlap,
  discriminating-token counts, different-value — plus the state pair
  (old/new Proven/Unknown), old safety, Event kind, Multi cardinality,
  and a one-hot of the escalation rule that routed the pair.
- **Model:** logistic regression, full-batch gradient descent, zero init;
  samples canonically sorted before training (float addition is not
  associative — an unsorted batch drifts in the last ulp; a test proves
  order-free byte-identical weights).
- **Band:** below band_lo → abstain (rules verdict stands); at/above
  band_hi → Supersede; inside the band → head decides at the midpoint.
  Batch discipline mirrors the rules' anchor discipline: at most one
  head retirement per new statement (highest probability, ties to the
  lowest old id).
- **Guard composition (never override):** a head Supersede is downgraded
  to abstention when WO-M05's guards would refuse the same retirement —
  safety fact without a naming reversal (`safety_reversal_required`),
  Unknown newcomer vs Proven fact (`proven_state_guard`), Proven fact
  without anchor/floor evidence (`proven_evidence_guard`). All three are
  unit-tested, including the reversal-passes case. The head only ever
  sees pairs the rules escalated; every other rules verdict is final.
- **Training surfaces (only):** donor dev split
  (`scripts/blind_memory/dev.json`, sha256 `93ed8e6a…52501`) +
  Blind-Estate v1 (sha256 `d84c6314…53d00a` — matches the v1 freeze).
  Escalation samples collected through the identical bleed-free protocol
  the scorer uses: **92 samples, 9 positive**. (Also recorded: an early
  per-pair calibration scored 0/0 and was replaced by protocol-level
  calibration before any v2 contact — the per-pair form ignores
  keep-one and head-evolution effects.)
- **Variants (pre-committed) + protocol-level band calibration** (grid
  0.10–0.95; feasible = combined wrong ≤ rules + 2 on the training sets;
  maximize combined correct):

  | variant | schedule | best band | training combined gain | wrong Δ |
  |---|---|---|---|---|
  | A | 400 ep, lr 0.5, L2 0.01, w=1 | [0.10, 0.15] | +5 | +1 |
  | B | 2000 ep, lr 1.0, L2 0.001, w=1 | [0.30, 0.35] | +3 | +0 |
  | C | as B, w=83/9 | [0.40, 0.50] | +8 | +2 |
  | **D (selected)** | 4000 ep, lr 1.0, L2 0.0001, w=83/9 | **[0.55, 0.60]** | **+8** | **+1** |

  Selected weights on training samples: AUC 0.888; positive p ∈
  [0.460, 0.958], negative median 0.109. Model file:
  `crates/mneme-head/model/change-head-v1.json`, sha256
  `e6317bab4f9173d470f59caa97c150427707739317216ed2d729e162096e500f`,
  provenance (sets + hashes + counts) embedded in the file.

## Rows side by side

Training sets (dev + v1, full protocol runs):

| system | correct | wrong retirements |
|---|---|---|
| rules-only | 29 | 16 |
| combined | 37 | 17 |

Blind-Estate v1 (continuity; a training surface):

| system | change recall | precision | wrong retirements |
|---|---|---|---|
| rules-only | 27/154 (17.5%) | 46.6% | 15 |
| combined | 33/154 (21.4%) | 48.5% | 16 |

Blind-Estate v2 (the gate): see the verdict table at the top.

## Tests

- `cargo test -p mneme-head`: **7/7** — band semantics (below / inside /
  above), head never touches a settled pair, Proven guards compose,
  safety guard composes (+ reversal passes), training determinism and
  order-freedom, model round-trip, v1 continuity (rules floor 27/15
  reproduced exactly; shipped-state assertions).
- Full workspace run (final, guard included): **199 passed / 0 failed**
  across 77 suites; `workspace_guard` green with mneme-head in the tree.
- RAM gate held (≥800 MB available checked before builds); builds
  `-j 1 --offline`, TMPDIR on real disk. No wsign (parent signs).

## Limits

- The gate passed at its tolerance edge (wrong 4 = bound 4) on a set
  where both systems catch almost nothing; treat the head as a small,
  measured improvement inside the escalation channel, not as the change
  system reaching its SPEC class. D13 stays open.
- Bench views are all Claimed (the WO-M05 protocol), so the Proven-guard
  composition is proven by unit tests, not by the bench rows.
- The head's abstention on v2's weekday/Event escalation class is a
  training-population gap: 9 positive training samples cannot cover it.
  The honest feedstock for a stronger head is WO-M10's verifier verdict
  log, when it exists.
