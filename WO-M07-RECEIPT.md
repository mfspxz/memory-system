# WO-M07 RECEIPT — rerank stage (mneme-index `rerank` + projected seam)

**GATE VERDICT: FAILED — the stage ships as an opt-in knob, default OFF.**
On the frozen Blind-Estate v1 question mode with the frozen WO-M04 config,
the reranked row beats the unreranked row on top-1 only, and that delta is
inside the McNemar CI; top-3 falls and stale-first rises significantly.
Per the pre-registered gate, `hybrid-rerank` is registered in the bench
for reproducibility and future scorers, is labelled opt-in/default-off in
its own source, and is **not** the default read path. `hybrid` /
`hybrid-queen` remain the pipeline of record. This is a measured
negative, recorded as one — the unit's pass condition, per its brief.

Unit: `crates/mneme-index/src/rerank.rs` (seam + proxy) + rerank stage
inside the mneme-index pipeline (`search_reranked`, `search_asof_reranked`,
`search_view_reranked`, `search_asof_view_reranked`) +
`CandidateView for ProjectedHit` and `search_projected_reranked` /
`search_projected_asof_reranked` in `mneme-perspective` + bench system
`hybrid-rerank` + bench example `pair_stats`.

## 1. The gate, term by term (Blind-Estate v1, question mode, frozen)

Freeze verified by the harness: sha256
`d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a`.
Before = WO-M04's frozen `hybrid` row (`results/estate-v1_hybrid_question.json`);
after = `results/estate-v1_hybrid-rerank_question.json`. Answerable n=167,
current n=84, gold pairs 154 (change detection is the ingest decider's,
unchanged by this unit — identical tallies, not re-reported).

| metric | hybrid (before) | hybrid-rerank (after) | delta | gate |
|---|---|---|---|---|
| top-1 | 61.1 (102/167) | 64.1 (107/167) | +3.0 pts | beats, but see McNemar |
| top-3 | 78.4 (131/167) | 74.9 (125/167) | −3.6 pts | **FAILS** |
| stale-first | 6.0 (5/84) | 14.3 (12/84) | +8.3 pts | **FAILS** |
| mean recall@10 | 78.9 | 78.9 | 0.0 | — (see §3) |
| absent empty-result | 0/25 | 0/25 | parity | — |

Paired statistics (bench `mcnemar` + `pair_stats` example, same two JSONs):

| comparison | only-before | only-after | McNemar p |
|---|---|---|---|
| top-1 | 10 | 15 | 0.4244 — CI includes zero |
| top-3 | 8 | 2 | 0.1094 |
| stale-first | 0 | 7 | 0.0156 — the rise is significant; every discordant flip went the wrong way |

Per-type top-1: current 57.1 → 63.1 (only-hybrid 4 / only-rerank 9,
p = 0.2668); past 72.3 → 63.8 (6 / 2, p = 0.2891); multi 55.6 → 66.7
(0 / 4, p = 0.1250). Oracle mode (context): top-1 64.1, top-3 74.9,
R@10 77.2, stale 14.3 — the same shape; the mode machinery is not the
variable.

Two of three gate terms fail outright and the third is statistically
indistinguishable from zero. There is no reading of this table under
which the stage earns default-on.

## 2. What was built

**The seam** (`mneme-index::rerank`): `Reranker::order(query,
&[&dyn CandidateView]) -> Vec<usize>` returns a permutation of the
fused top-N (N is a caller knob; the bench uses 50, the SPEC's band top).
`CandidateView` exposes exactly key / text / fused score. A reranker
answer that is not a true permutation is treated as a down reranker —
`validate_order` rejects it and the fused order stands (SPEC §1.4
step 6 degradation), proven by a dedicated pipeline test.

**Type enforcement (WO-A02 constraint):** `CandidateView` is implemented
by exactly two types. `FusedCandidate` is constructed only inside the
mneme-index pipeline, from documents the pool — and, on a view read, the
view — already admitted; its fields are private and it has no public
constructor. `ProjectedHit` (mneme-perspective) carries only
projection-shaped payloads (full text Hot, card form Warm). The bench's
measured path consumes `ProjectedHit`s only. New acceptance test
`reranked_projected_read_never_surfaces_ungranted_text`: an adversarial
reranker that records everything it is handed and returns full reversal
never sees the scoped-out secret's text, and its output set is exactly
the projected fused set reversed — the stage can reorder a projection,
it cannot admit to one.

**The scorer — a proxy, labelled as one:** `ProxyReranker` is a
deterministic, offline feature scorer, **not a cross-encoder model**.
Features per (query, candidate): exact-phrase (longest contiguous run
of the query's content-token sequence inside the candidate's, as a
fraction of query content length); idf-weighted content coverage (idf
over the candidate slice itself — no wider corpus is consulted); Dice
coefficient over content sets; content-bigram coverage; temporal-token
agreement (digit tokens + month names: fraction of the query's temporal
tokens present in the candidate); temporal-conflict penalty (both
sides carry temporal tokens, share none); negation-mismatch penalty
(exactly one side negated, gated on shared topic tokens); and the fused
score, min-max normalized over the slice, as a prior. Weights are
`ProxyConfig` — caller data, no `Default`, the crate ships no
thresholds. A real cross-encoder (local model or pinned org-035 lane)
drops in behind `Reranker` without pipeline changes; nothing in the
pipeline knows the proxy exists.

**Pipeline position:** the stage runs inside `run_stage` after fusion,
temporal resolution, and the recency/provenance weighting, reordering
the fused top-N; hits keep their fused scores (the stage changes order,
not scores), and the tail beyond N reaches the result in fused order.

## 3. R@10 — what reranking does to M04's known weakness

Nothing. Mean recall@10 is 78.9 before and 78.9 after on v1 (and 78.9 /
78.9 on dev at every swept configuration) — the delta is +0.0 to the
reported precision. The reranker's top-10 *set* is, in aggregate, the
fused top-10 set: movement is within the set, not across its boundary.
So the stage neither repairs the recall-depth weakness M04 recorded
(78.9 vs floors 79.9 / 86.3) nor worsens it. Recall depth is a
candidate-generation problem (arms, fusion, pool), and no reordering of
a fixed candidate pool was ever going to fix it — this measurement is
the proof of that sentence for this pipeline. (Per-question recall
values were not diffed beyond the mean; the claim is the mean, as
reported by the harness on both sides.)

## 4. Calibration (donor dev split ONLY — 45 answerable, 24 stale-scored)

Dev baseline, re-run fresh this unit, reproduces WO-M04's dev row
exactly: hybrid 42.2 / 66.7 / 78.9 / stale 20.8. Eight proxy
configurations were swept via a temporary env seam (weights in
phrase, coverage, dice, bigram, temporal, conflict, negation, fused
order), then the seam was removed and the frozen constants verified to
reproduce their dev row on the seam-free binary before the v1 run:

| config | top-1 | top-3 | R@10 | stale |
|---|---|---|---|---|
| hybrid (unreranked) | 42.2 | 66.7 | 78.9 | 20.8 |
| priors (1.0, 1.5, 0.5, 0.75, 1.0, 1.0, 0.75, 0.5) — **frozen** | 42.2 | 62.2 | 78.9 | 29.2 |
| fused prior 0 | 42.2 | 64.4 | 78.9 | 29.2 |
| fused prior 1.5 | 40.0 | 64.4 | 78.9 | 25.0 |
| phrase 2.0 | 42.2 | 64.4 | 78.9 | 29.2 |
| coverage 3.0 | 42.2 | 62.2 | 78.9 | 29.2 |
| fused prior 3.0 | 40.0 | 66.7 | 78.9 | 20.8 |
| fused prior 5.0 | 42.2 | 66.7 | 78.9 | 20.8 |
| features all 0, fused 3.0 (sanity) | 42.2 | 66.7 | 78.9 | 20.8 |

Dev said, consistently, what v1 then confirmed: no feature-active
setting beat the unreranked row on dev either — parity appears only in
the limit where the fused prior swamps the features (fused 5.0), i.e.
where the stage approaches a no-op; the all-features-zero sanity run
reproducing the baseline exactly also validates the wiring (a
transparent stage when its features are off). The frozen configuration
is the designed balance (priors), chosen deliberately over the
parity-limit configs: freezing a dev-tuned retreat to the fused order
would have dressed a null result in a tuned costume, and the gate
exists to measure the design. Nothing was tuned on v1 at any point;
the v1 set was run once per mode for this system.

## 5. Why the proxy fails here (analysis, labelled as such)

The fused pipeline's arms already encode most of what the proxy's
features measure — BM25 *is* idf-weighted token overlap, and the dense
arm is an n-gram interaction model — so the proxy's independent signal
is thin, while the one signal that demonstrably disciplines this
corpus, recency under supersession, is a pipeline weighting the proxy
can only inherit through its fused prior, not strengthen. Where the
proxy does move a hit, it moves it on phrasing; stale originals are
frequently the better-phrased match for a "current" question (the
successor often says less, or says it differently), which is exactly
the stale-first rise in §1. A learned cross-encoder might carry signal
this feature set does not — that is a hypothesis the seam now makes
cheap to test, not a claim. The SPEC's +10-pt reranker lever was
measured for real cross-encoders elsewhere; it does not transfer to a
deterministic proxy by association, and this receipt does not pretend
otherwise.

## 6. Tests and boundary compliance

New tests: mneme-index rerank unit tests 5/5 (permutation validation;
phrase/coverage beats loose overlap; temporal conflict penalized;
negation mismatch penalized; determinism with fused-order tie-break),
pipeline wiring 3/3 (stage reorders; broken reranker degrades to fused
order; reranker sees exactly top-N), mneme-perspective acceptance 6/6
incl. the new ungranted-text test. Full workspace final run:
`cargo test -j 1 --offline` → **181 passed / 0 failed** (WO-A02's 172 +
this unit's 9), workspace guard 2/2 green in the same run. RAM at start
≈1,855 MB available (gate ≥800 MB); TMPDIR on real disk throughout; no
delete-class operation exists in the new code. Result JSONs:
`results/estate-v1_hybrid-rerank_{question,oracle}.json`,
`results/dev_rerank_*.json`, `results/dev_hybrid_fresh_question.json`.

**Standing consequence:** the rerank stage exists, is seamed,
type-enforced, and measured. It is OFF by default. Revisit only with a
real cross-encoder behind the seam, scored on a fresh frozen set —
v1 has now been spent on this question.
