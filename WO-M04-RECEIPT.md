# WO-M04 RECEIPT — hybrid retrieval v1 (mneme-index)

Unit: crate `crates/mneme-index` (date / when / text / embed / bm25 / pipeline)
over `mneme-spine` + `mneme-raw`; bench systems `hybrid`, `hybrid-lex`,
`hybrid-sem`, `hybrid-fuseall` registered in `mneme-bench`.
Verdict: **acceptance met** (top-1 beats both floors, stale-first below
both, tests green) — with the recorded negatives in §4.

## 1. Pipeline as built (SPEC §1.4, this unit's stages)

1. Question modes, deterministic: `when` (donor `when.py` ported rule-for-
   rule, donor test suite ported with it — thirds, seasons, ago tolerances,
   poison-on-unresolvable-match) resolves a time phrase → `dated`
   (point = span pick) or `now` (span reaches today); history markers
   (`ever`, `did/was/were/had`, `how many`, `used to`, `back then`,
   `a while ago`, `previously`, `originally`) → `history`; else `now`.
2. Arms over the date pool: BM25 (baseline's exact Okapi arithmetic) +
   dense cosine.
3. Fusion: RRF (k caller-supplied) over the dense arm and the lexical arm
   gated to **trusted hits only** — the SPEC's measured configuration.
   `Fusion::FuseAll` remains as a caller knob (ablated in §3).
4. Temporal filter: `now`/`dated` resolve every hit through the spine
   successor chain to the version standing at the reference date, deduped;
   `history` admits all versions.
5. Recency × provenance(state) weighting, all caller-supplied.
   `RetrievalConfig` has no `Default`; the crate ships no thresholds.

Ingest files a raw record + provenance assertion in the spine; the
hybrid decider (dense AND lexical AND trusted-token evidence) retires via
spine supersession only. No delete path exists in the crate.

## 2. Guard collision (fixed, per parent steer)

`mneme-bench/src/systems.rs` no longer carries any delete-class token:
the HybridSystem's scratch spine is a unique directory per run
(pid + sequence + nanosecond stamp) under the memory system's own tmp
area (`.tmp/bench-runs/`), **left in place** — no `Drop` cleanup, no
`remove_dir_all`, nothing. Final full-workspace run:
`cargo test -j 1 --offline` → **156 passed, 0 failed**, including
`mneme-spine/tests/workspace_guard.rs` (2/2: workspace scan clean +
plant-detection self-test). Note: mid-session the guard fired once on
`crates/comms-link/src/lib.rs` (`truncate(` — a concurrent lane's crate,
not this unit); that lane removed it within the minute and the final run
is green end to end.

## 3. Calibration (donor dev split ONLY — 45 answerable, 27 gold pairs)

Frozen config: fusion TrustedLexical, rrf_k 60, pick Mid,
recency_weight 0.15, state weights 1.0/1.0/1.0, trusted_max_df_frac 0.34,
decider { min_cosine 0.12, min_bm25_ratio 0.15, require_trusted true }.
Decider sweep (6 points) recorded in the adapter's source comment;
(0.12, 0.15) is the knee — highest dev top-1, stale below both dev
baselines, wrong retirements in single digits. Never tuned on v1.

Dev, question mode (top-1 / top-3 / R@10 / stale / change R / P / wrong):

| system | top-1 | top-3 | R@10 | stale | R | P | wrong |
|---|---|---|---|---|---|---|---|
| hybrid | 42.2 | 66.7 | 78.9 | 20.8 | 33.3 | 56.2 | 4 |
| bm25 | 31.1 | 55.6 | 68.9 | 45.8 | 14.8 | 80.0 | 1 |
| sim | 24.4 | 51.1 | 66.7 | 25.0 | 11.1 | 50.0 | 3 |
| hybrid-lex (no dense) | 31.1 | 42.2 | 38.9 | 25.0 | — same decider — |||
| hybrid-sem (no lexical) | 20.0 | 57.8 | 78.9 | 8.3 ||||
| hybrid-fuseall | 22.2 | 66.7 | 78.9 | 8.3 ||||

The trusted-lexical configuration is the dev winner by 20 pts of top-1
over fuse-everything — the SPEC's measurement reproduces here.

## 4. Blind-Estate v1 (frozen; freeze verified by the harness,
sha256 d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a)

Question mode — the acceptance row (answerable n=167, current n=84,
gold pairs 154):

| system | top-1 | top-3 | R@10 | stale-first | change R | change P | wrong retirements |
|---|---|---|---|---|---|---|---|
| **hybrid** | **61.1** (102) | **78.4** | 78.9 | **6.0** (5/84) | 61.7 (95/154) | 52.8 (95/180) | 54 |
| sim floor | 35.3 (59) | 65.3 | 79.9 | 44.0 (37/84) | 44.2 (68/154) | 43.9 (68/155) | 30 |
| bm25 floor | 37.7 (63) | 74.3 | 86.3 | 50.0 (42/84) | 52.6 (81/154) | 54.0 (81/150) | 32 |

Per-type top-1 (hybrid): current 57.1, past 72.3, multi 55.6.
McNemar (answerable top-1): vs bm25 only-hybrid 53 / only-bm25 14,
p ≈ 0.0000; vs sim 62 / 19, p ≈ 0.0000.
Oracle mode (context): top-1 59.9, top-3 79.0, R@10 77.2, stale 6.0 —
the mode machinery, not the handed date, does the work.
Absent questions: empty-result 0/25 for hybrid and both baselines (parity).

Recorded negatives, plainly:
- **Mean recall@10 78.9 is BELOW both floors** (sim 79.9, bm25 86.3):
  the ranking is top-heavy — wins at rank 1 and 3, loses recall depth.
- **Wrong retirements 54 > both baselines (30 / 32)** in absolute count:
  the decider predicts more (180 pairs) at much higher recall (61.7 vs
  44.2 / 52.6) and mid precision (52.8). Retirements the real conflict
  engine (WO-M05) exists to discipline.

Result JSONs: `results/estate-v1_hybrid_{question,oracle}.json`,
`results/dev_hybrid*_question.json`.

## 5. Honest substitutions and limits

- **Dense encoder v1 is a deterministic hashed n-gram embedder**
  (tag `hashed-ngram-v1`: unigrams + bigrams + char trigrams, signed
  FNV-1a, 2048 dims) behind the `Encoder` seam — offline and
  reproducible, which the bench requires. It is NOT the estate nemotron
  encoder (SPEC A1 anticipated it entering here); it enters behind the
  same seam with its own tag, and vectors are never mixed across tags.
- **Trusted = idf-specificity**, not topic/slot labels: `mneme-filter`'s
  `label()` is private and its public `filter()` is a write-path verdict.
  A lexical hit is trusted when it shares a content token whose document
  frequency ≤ `trusted_max_df_frac` × N (caller knob).
- **Index state is session state.** The spine exposes no enumerate-
  assertions API, so an index is built by ingest (or replay-ingest);
  the spine underneath remains the durable store of record.
- SPEC §1.4 steps 2 and 8 (safety pre-load, prompt-block assembly) are
  not in this unit: safety labels are WO-M03 outputs consumed by
  surfaces; the reranker is WO-M07.
- Bench scratch spines accumulate under `.tmp/bench-runs/` by design
  (the guard bans deleting them); they are small and reapable by hand
  outside the codebase.

## 6. Boundary compliance

Retrieval reads the memory store + read-only sources only; the only
writes are inside spines the index itself owns. No erase/delete call is
made anywhere (the spine's refusal-returning erasure-shaped APIs are
never invoked). Ledger / hypertimeline / evidence stores are untouched.
