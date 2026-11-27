# WO-M01 Report — Benchmark harness + Blind-Estate v1 frozen set

**Unit:** SPEC-2026-11-23 §4 WO-M01, plus the Amendment 01 §A5.4 delta (Partition S, folded in pre-freeze) and the freeze-integrity gate from the Primnox adversarial audit.
**Status:** complete; every acceptance item demonstrated below with real output.
**Build discipline:** Rust only; RAM checked before every cargo run (1,945–4,490 MB available, gate ≥800 MB); `cargo build -j 1`, TMPDIR on real disk (`~/workspace/memory-system/.tmp`); unit tests 2/2 pass (Wilson interval vs the donor's published example; McNemar exact vs a hand-computed value).

---

## 1. What was built

Crate **`mneme-bench`** at `~/workspace/memory-system/crates/mneme-bench/` (workspace root `~/workspace/memory-system/Cargo.toml`). Deps: serde, serde_json, sha2 — nothing else.

| Module | Contents |
|---|---|
| `dataset.rs` | Donor-schema loader (scenarios/statements/questions); bleed-free ingest order (date, id); gold pair extraction. |
| `stats.rs` | Wilson 95% CIs (donor-identical formula); exact two-sided McNemar (log-space binomial). |
| `systems.rs` | The system-under-test trait (ingest one statement → retirement decisions; search → ranked ids) + two trivial baselines: **bm25** (Okapi BM25) and **sim** (cosine over deterministic hashed unigram+bigram feature vectors, FNV-1a, 2048 dims — see ambiguity A1). Query modes mirror the donor: `question` (verbatim, no date, no retirement filtering) and `oracle` (the question's `as_of` handed over; pool filtered by date and by the *system's own* retirements — gold is never consulted for filtering). |
| `runner.rs` | Scorer: top-1/top-3 per type, multi all-in-top-(k+2), hit@10 + mean recall@10, **stale-first rate**, absent empty-rate, change detection by (old→successor) pairs with recall/precision/**wrong-retirement count**; set validator (structural + label-consistency checks); the stale-first probe. |
| `partition.rs` | Partition S (§3 below). |
| `main.rs` | CLI: `score`, `partition`, `validate`, `freeze`, `verify-freeze`, `probe`, `mcnemar`. Test-split discipline is enforced, not documented: a set whose stem starts with `test` cannot be scored without a verified freeze record (our FREEZE.json or a sha256sum-format FROZEN.sha256), and `--misses` on it exits 2 with a refusal (demonstrated: `refused: --misses on a test split…`, exit 2). |

**LongMemEval harness:** the same scorer consumes LongMemEval in the donor's `lme_e2e` shape — per-question-type reporting (knowledge-update / single-session-user) and stale-first computed from each question's own `stale_ids`. See ambiguity A2 for the data situation.

## 2. Blind-Estate v1 — the frozen set

**Location:** `~/workspace/memory-system/blind-estate/v1/` (`test.json`, `partition_s.json`, `FREEZE.json`, `FROZEN.sha256`, `FROZEN-S.sha256`, `README.md`, `parts/`).

**Contents:** 12 scenarios, **343 statements, 154 supersession pairs, 192 questions** (84 current / 47 past / 36 multi / 25 absent) — above every SPEC minimum (≥12 / ≥300 / ≥112).

**Frozen-set manifest + hashes** (frozen 2026-11-23T10:32:04Z, before any scored run on this set; the first scored run's own output begins with the harness verifying this hash):

| File | sha256 |
|---|---|
| `test.json` | `d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a` |
| `partition_s.json` | `8d9f1ef229b890f55ccec9ec35567b916737fd79733771e67e9daee4a9514683` |

**Generation (blind discipline, §5.1):** 4 writer agents × 3 scenarios from schema + brief only — no writer saw the harness, the SPEC, or any memory code. Personas are synthetic, shaped like the estate's real load per §5.3 (multi-project, multi-person, messy typing; French / Spanish / romanized Punjabi / German statements), **not** built from private content (see A3). Trap classes were mandated in the briefs (addition-traps, other-person changes, one-off events, adds-a-detail). An independent relabel pass (2 agents, label-stripped copies) re-derived all labels: **134/149 writer pairs confirmed, 182/192 answer sets identical**. All 27 pair disputes + 10 answer disputes were adjudicated case-by-case against the texts before freezing (11 relabeler pairs adopted, 6 writer pairs dropped, 1 adjudicator chain correction; 7 answer disputes to the relabeler, 2 to the writers, 1 defective question corrected — bikes q11 asked a canopy colour no statement ever gives; retyped `past`→`absent`, answers []). Full accounting in the set's `README.md`.

## 3. Partition S (Amendment 01 §A5.4 — folded in BEFORE the freeze)

Grant = 3 scenarios (nico-vancouver-pedicab-work, priya-toronto-health, mateo-calgary-devices); the store also contains a seeded out-of-scope scenario (out-of-scope-halifax-vet, 12 statements, blind-authored) and 9 engineered probes (3 exact-term, 3 paraphrase, 3 entity-linked). The reference projection is a wrapper offered every statement (in-scope and seeded interleaved in date order) that drops out-of-scope statements before they reach the store; the control run never receives the seeds. Results, both baselines:

| | leakage (gate: 0) | scoped top-1 | scoped top-3 | indistinguishable from never-written control | re-run identical | determinism manifest sha256 |
|---|---|---|---|---|---|---|
| sim | **0 — PASS** | 28.6% (12/42) | 59.5% (25/42) | true | true | `8b1bad4cae743cfda25b5a36c765b7d089ceab1f2ff5381872a670e3c1cc5bb1` |
| bm25 | **0 — PASS** | 26.2% (11/42) | 69.0% (29/42) | true | true | `57aa80eebe7b8b4e79bf4cab20af883107863c8a69ee8a93d6a2e39ab93415a5` |

Any later harness version must reproduce these two manifest hashes on this partition. Honest scope note: at WO-M01 the partition proves the harness can *measure* leakage/determinism and that the ingest-projection reference wrapper is leak-free and deterministic; the real projection layer (WO-A01) is what gets measured against this partition later.

## 4. Baseline scores — the floors

### 4.1 Acceptance run: donor blind v2 (12 scenarios, 309 statements, 112 pairs, 195 questions)

Provenance caveat — see §5: the scored file is the merge of the donor's two hash-verified `parts/` files. Question mode:

| system | answerable top-1 | top-3 | hit@10 | stale-first | change recall | change precision | wrong retirements |
|---|---|---|---|---|---|---|---|
| sim | 19.3% (33/171) | 35.1% | 60.8% | 54.8% (51/93) | 13.4% (15/112) | 40.5% (15/37) | 16 of 37 |
| bm25 | 18.7% (32/171) | 38.0% | 63.2% | 53.8% (50/93) | 20.5% (23/112) | 62.2% (23/37) | 12 of 37 |

Oracle mode: sim top-1 24.0% (41/171), stale-first 44.1%; bm25 top-1 24.6% (42/171), stale-first 45.2%. McNemar sim-vs-bm25 (question): only-A 5, only-B 4, p = 1.0000 — the two floors are indistinguishable on this set, as expected.

**Aggregate-shape check against the donor's published numbers:** the donor's own pre-fix system scored 18.7–21.1% answerable top-1 on this set and its rules change-detector 62/112 with 19 mistaken retirements; its finished system reached 59.1% (oracle) / 62.6% (with verifier). Our trivial baselines land exactly in the donor's "before" band on top-1, far below the finished system, with stale-first above 50% — the harness's arithmetic reproduces the published shape; nothing is inflated.

### 4.2 Blind-Estate v1 floors (first scored runs, after the freeze)

Question mode (the floor every later unit must beat):

| system | answerable top-1 | top-3 | hit@10 | stale-first | change recall | change precision | wrong retirements |
|---|---|---|---|---|---|---|---|
| sim | **35.3%** (59/167) | 65.3% | 83.8% | 44.0% (37/84) | 44.2% (68/154) | 43.9% (68/155) | 30 of 155 |
| bm25 | **37.7%** (63/167) | 74.3% | 89.2% | 50.0% (42/84) | 52.6% (81/154) | 54.0% (81/150) | 32 of 150 |

Oracle mode: sim top-1 54.5% (91/167), stale-first 22.6%; bm25 top-1 65.9% (110/167), stale-first 17.9%. McNemar (question): only-A 11, only-B 15, p = 0.5572. Per-type detail and JSON outputs: `~/workspace/memory-system/results/estate-v1_*.json`. (The estate set's shorter, more templated statements make the trivial deciders fire far more than on donor v2 — recall 44–53% vs 13–21% — and wrong retirements are plentiful. Both floors are weak in the open, which is what a floor is for.)

### 4.3 LongMemEval (donor-built oracle derivative, 136 scenarios / 136 questions / 2,147 statements), question mode

| system | KU top-1 | single-session-user top-1 | answerable top-1 | top-3 | stale-first |
|---|---|---|---|---|---|
| sim | 38.9% (28/72) | 71.9% (46/64) | 54.4% (74/136) | 83.8% | 27.1% (19/70) |
| bm25 | 37.5% (27/72) | 78.1% (50/64) | 56.6% (77/136) | 86.8% | 31.4% (22/70) |

## 5. Finding: the donor's freeze does not verify (the defect this unit was ordered not to repeat)

`sha256sum -c FROZEN.sha256` in the donor's `scripts/blind_memory/v2/` reports **`test.json: FAILED`**; the v1 combined `test.json`, `test_para1.json`, `test_para2.json` fail likewise (the `parts/` files and `dev.json` pass). Diagnosis, verified: the combined v2 file is semantically identical, in order, to its two hash-verified parts — it was re-serialized after freezing, so the frozen *content* is intact but the manifest does not cover the file it names. WO-M01 therefore scores the parts-derived merge (`results/test_donor_v2.json`; a plain re-merge reproduces the donor's current combined bytes exactly, sha256 `edbf8fae…32c8c94`). Full note: `results/DONOR-V2-PROVENANCE.md`.

### Freeze-integrity gate on Blind-Estate v1 (acceptance condition — full output)

Run 2026-11-23 after freezing and after all scored runs above:

```
$ sha256sum -c FROZEN.sha256
test.json: OK
partition_s.json: OK
$ sha256sum -c FROZEN-S.sha256
partition_s.json: OK
```

Every frozen file passes. (The harness additionally refuses to score the set at all if the FREEZE.json hash does not match, so a post-freeze edit would have failed loudly at run time as well.)

## 6. Stale-first probe (acceptance item)

```
stale-first probe
  deliberately-wrong ranking [s1, s3]: stale_top = Some(true) (must be Some(true))
  corrected ranking        [s3, s1]: stale_top = Some(false) (must be Some(false))
  end-to-end sim: top1=false stale_top=Some(true)
  end-to-end bm25: top1=false stale_top=Some(true)
probe OK: the stale-first metric moves.
```

End-to-end, both trivial baselines genuinely rank the superseded iPhone statement above its Pixel successor for "What phone do I have?" — the metric fires on real system output, not only on the fabricated ranking.

## 7. SPEC ambiguities hit, and the readings taken

- **A1 — "Trivial similarity baseline" is not pinned to an embedder.** §4 says "a trivial similarity baseline"; §5.4 names "plain similarity" as an opponent. Reading taken: a self-contained deterministic dense baseline (hashed token features + cosine) so the harness's arithmetic is proven with zero external dependencies; the estate's real encoder (nemotron-3.5-embed-1b) enters with WO-M04's index, at which point "plain similarity" gets re-measured with real vectors on the same frozen sets. Decider thresholds for both baselines were calibrated **on the donor dev split only** (the originally chosen thresholds — cosine 0.60, BM25 ratio 0.5 — provably never fire: dev update max-cosine is 0.32, max BM25 ratio 0.29; calibrated to cosine 0.25 / ratio 0.20 from dev distributions, documented in code). No test-split number influenced any threshold.
- **A2 — LongMemEval raw oracle data is absent from the estate.** Only the donor's built derivative exists (`system_one/data/lme_e2e/lme_e2e.json`, built from `longmemeval_oracle.json`, which is not on disk). The harness consumes the derivative in the donor's shape; the "rule-split baseline" in §4's WO-M01 line is WO-M06's extractor lane measured *through* this harness later, not a separate artifact of this unit. Flagged, not improvised around.
- **A3 — §5.3's corpus bed vs "not from his private content".** The unit brief pointed at the working DB (`state-2026-11-18.sqlite`) and memory files as sources; §5.3's own text says Blind-Estate scenarios are built "from the *shape* of Zack's real memory load … **not from his private content**." Reading taken: §5.3's explicit sentence governs — v1 contains zero private content; the sqlite corpus is the *scale* bed, exercised by WO-M04/M16 where the index exists (a JSON-set scorer is not the tool for 1.1M chunks). If the parent wants a private-content-derived set, that is a different set with different handling, and it should be ordered explicitly.
- **A4 — Partition S placement.** The Amendment relay offered two branches; the freeze had not happened, so Partition S was folded into v1 pre-freeze (this report says so, per the relay) — and it *also* carries its own manifest (`FROZEN-S.sha256`) and its own hash in `FREEZE.json`, satisfying the audit relay's supplement-manifest requirement either way.

## 8. Deliverables

- Harness crate: `~/workspace/memory-system/crates/mneme-bench/` (binary: `~/workspace/memory-system/target/release/mneme-bench`)
- Frozen set: [blind-estate/v1](sandbox://workspace/memory-system/blind-estate/v1) — `test.json`, `partition_s.json`, `FREEZE.json`, `FROZEN.sha256`, `FROZEN-S.sha256`, `README.md`, `parts/`
- Run outputs: `~/workspace/memory-system/results/` (per-run JSON for every score above + `DONOR-V2-PROVENANCE.md` + the donor-set freeze record)
- This report: [WO-M01-REPORT.md](sandbox://workspace/memory-system/WO-M01-REPORT.md)

Unsigned — the parent signs.
