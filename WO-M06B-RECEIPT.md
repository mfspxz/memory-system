# WO-M06B receipt — LongMemEval extraction-F1 for both mneme-write lanes (closes census D12)

**Dataset boundary, stated first: the full LongMemEval set is ABSENT from the estate and nothing was downloaded.** `longmemeval_oracle.json` is not on disk (`~/workspace/city/memory-system/system_one/data/external/` does not exist; a find for `*longmemeval*` across `~/workspace/city` and `~/workspace/remote-repos` returns only unrelated diogenes seed-generator scripts; WO-M01 ambiguity A2 recorded the same absence). What exists is the donor-built oracle derivative: `~/workspace/city/memory-system/system_one/data/lme_e2e/lme_e2e.json` (sha256 `7389ca446328738a9147193c589f07a400a393c45a4ce646d6c2fa2ddf48e555`) — 136 scenarios, question types knowledge-update (72) + single-session-user (64) only, 2,147 statements. **Every number below is measured on that derivative, under the reconstruction boundary in §2 — not on the original LongMemEval messages.** The full-fidelity form of WO-M06's acceptance (extraction over the original user turns) remains unmeasured; the exact missing input is `longmemeval_oracle.json`.

## 1. What was built

Harness only, no mneme-write behaviour change: `crates/mneme-write/examples/lme_extract_bench.rs`. It loads the derivative, reconstructs per-turn cases, runs a lane as implemented in mneme-write, checkpoints per-turn records as JSONL (resumable; errored turns re-attempted on rerun), and scores with mneme-write's own `eval::score_cases`. Post-change suite: `cargo test -p mneme-write -j 1 --offline` → **21/21** (10 unit + 11 acceptance), identical to WO-M06's count.

## 2. The measurement, and its boundary

The derivative's statements were produced by the donor's `lme_e2e.py build` step: the donor's rule-splitter (`system_one/extract.py`) run over the original user turns, statements >240 chars dropped. Statement ids encode provenance (`s{session:02}t{turn:03}f{fact:02}`). The harness reconstructs each turn's input by joining that turn's surviving facts with spaces, and takes the turn's facts as gold. Yield: **1,219 turns** (624 single-fact, 595 multi-fact, max 9 facts/turn), **2,147 gold facts**.

Boundary, with its consequences named:

- The original turns also contained sentences the donor's splitter dropped (questions, requests, non-first-person sentences, <15-char fragments, >240-char statements). Those are unrecoverable from the derivative. **Inputs therefore contain no distractor sentences: precision is structurally inflated for any keep-everything lane, and every score here is an upper-bound-flavoured variant of the true task.**
- **The gold is splitter-shaped** — it is the donor rule-splitter's own output. The deterministic lane (a sibling implementation of the same splitter design) is thus scored against its own family's output: a named circularity. The model lane is scored against a segmentation it did not produce, in wording it did not choose, by a lexical matcher that punishes paraphrase.

## 3. Scoring method

`mneme_write::eval::score_cases`, threshold 0.5: two facts match when the Jaccard similarity of their lowercase token sets is ≥ 0.5; matching is greedy best-first, one gold fact consumed per prediction; micro-averaged over turns. **Identical matcher and threshold to WO-M06's seeded eval** — the only changed variable is the dataset. Predicted fact = the lane proposal's `text`. Model-lane predictions are the lane's raw proposals (pre-validation), matching how WO-M06 framed lane F1.

## 4. Results

### Deterministic lane — `RuleSplitter` (min_chars 15, keep_all_if_none true; the pipeline's own config)

| subset | n turns | tp | fp | fn | P | R | F1 |
|---|---|---|---|---|---|---|---|
| all | 1,219 | 2,135 | 0 | 12 | 1.0000 | 0.9944 | **0.9972** |
| multi-fact | 595 | 1,511 | 0 | 12 | 1.0000 | 0.9921 | 0.9960 |
| single-fact | 624 | 624 | 0 | 0 | 1.0000 | 1.0000 | 1.0000 |

The 12 misses sit in 11 turns and are enumerated in `results/lme-extract-splitter.jsonl`: mneme-write's splitter drops gold facts the donor's kept — facts opening "That way, …" (7 of 12, request-lead divergence), "We'll probably…" / "We'd like…" (first-person tokenization divergence), and one emoji-prefixed turn (3 facts). This lane's number is a **cross-implementation consistency measurement** (two splitter generations agree on 2,135/2,147 facts over identical sentence inputs), not extraction quality against independent gold.

### Model lane — `ModelExtractor` over org-035, pin `deepseek/deepseek-chat`, served `deepseek-flash`

Wiring: org-035 lane at `https://api.deepseek.com/v1`, credential via the authd surrogate for `custom.deepseek` (the M04C pattern; `hsurr:*` value only, real key never on this side of the proxy), `HostTransport` (org-026), NoGuard, MemorySink, max_tokens 1024, temperature unset (the extractor as implemented does not set it), request starts paced 1.2 s, ≤3 attempts per turn. **1,219/1,219 turns completed, 0 errored.** Attribution per org-035's honesty fields: model_requested `deepseek-chat`, model_served `deepseek-flash` on 1219/1219 calls, `substituted=true` on all — that flag is DeepSeek's own alias resolution (the API serves `deepseek-chat` requests from the model it names `deepseek-flash` in its response body), reported loudly by org-035 as designed; no estate component swapped anything. The quality measured is therefore deepseek-flash's. Mean latency 2,245 ms/call (median 2,065, p95 3,572); 2,859 predictions vs 2,147 gold; 116 turns with empty predictions.

| subset | n turns | tp | fp | fn | P | R | F1 |
|---|---|---|---|---|---|---|---|
| all | 1,219 | 1,270 | 1,589 | 877 | 0.4442 | 0.5915 | **0.5074** |
| multi-fact | 595 | 907 | 1,156 | 616 | 0.4397 | 0.5955 | 0.5059 |
| single-fact | 624 | 363 | 433 | 261 | 0.4560 | 0.5817 | 0.5113 |

The fp-heavy profile is real lane behaviour under this matcher: the model over-splits compound gold sentences (one gold fact → two predictions) and paraphrases (gold "it's crazy how long it took for my asylum application to get approved" → predicted "My asylum application took a crazy long time to get approved"), and token-Jaccard at 0.5 fails a share of those paraphrase pairs.

### Reference lane — whole reconstructed turn as the single prediction (SPEC lane c shape)

All: P 0.9007 / R 0.5114 / **F1 0.6524** (multi-fact 0.4476; single-fact 1.0000 by construction). Recorded only to expose the reconstruction's inflation: on the true task this lane is the donor's 0.11-class floor; here the "whole message" contains nothing but gold sentences, so it cannot score low.

### Probe history (why the model lane is DeepSeek, all verified live 2026-11-23)

- NIM direct, pin `nim/meta/llama-3.3-70b-instruct` → **HTTP 410**: model EOL on NIM 2026-08-26.
- NIM direct, `google/gemma-3-12b-it` → **HTTP 404** (listed in /models, not servable; reproduced via the connector CLI).
- NIM direct, `nvidia/nemotron-3.5-lightning-30b-a3b` → serves, but extraction-degenerate through this seam ([] on a 2-fact input; unparseable content on a 6-fact input). `mistralai/mistral-large-4-1t-a52b` and `meta/muse-glimmer-30b` → `content: null` with reasoning tokens (CLI probes). `z-ai/glm-5.3-flash` → no turn completed inside 280 s. The account's current NIM catalog is reasoning models whose answers land in `reasoning_content`; no clean instruct pin was measurable there.
- ai-router, pin `router/groq/llama-3.3-70b-versatile` → **HTTP 502** "pinned lane unavailable: groq (no key…)"; `router/deepseek/deepseek-chat` → same for deepseek. The Worker's groq/deepseek lanes are unkeyed; its mistral lane answered a pin with 429 (rate-limited) at probe time.
- DeepSeek direct (above) was the first route that served a clean non-reasoning chat model with exact attribution — and is the estate's first-choice generation provider under standing routing.

Probe records: `results/lme-extract-model.jsonl` (NIM), `results/lme-extract-model-router.jsonl` (router). Measured runs: `results/lme-extract-splitter.{json,jsonl}`, `results/lme-extract-whole.{json,jsonl}`, `results/lme-extract-model-deepseek.{json,jsonl}`.

## 5. Comparability — read before citing any number above

- **vs the SPEC's 0.51 (donor rule-split F1): NOT the same measurement.** The donor's 0.51 was reported from the donor's own LongMemEval harness against normalized gold facts over the original messages; that extraction scorer is not on disk (the donor's on-disk F1 code — `external_eval.py`, `rules_external.py`, `screen.py` — scores change-detection pairs, not extraction), so its matcher and gold provenance are `unknown` from estate evidence. Our splitter number (0.9972) shares neither the inputs (reconstructed, distractor-free), nor the gold (donor-splitter output — the lane's own family), nor a verified-identical matcher. Citing 0.9972 as "the splitter beats its 0.51 target" would be exactly the overclaim this receipt exists to prevent. What is proven: the two splitter implementations are near-identical in behaviour (12 enumerated divergences), so *if* the donor's splitter scores 0.51-class on the true task, mneme-write's splitter is the same instrument, 12 facts in 2,147 notwithstanding.
- **vs WO-M06's seeded 0.9091: NOT comparable as quality.** Same matcher, same lane, different dataset: 12 hand-written messages / 17 gold facts, with distractor sentences present in the inputs (which is why it is *lower* despite the easier provenance). The seeded number remains the local regression floor; this run is the LME-derivative floor. Neither is the donor's harness number.
- **Model lane 0.5074 vs the donor's 0.78: NOT comparable.** Different gold (splitter-shaped vs normalized), different inputs (reconstructed vs original), a paraphrase-punishing lexical matcher, and a different served model (deepseek-flash, 2026-11) than the donor's cloud extractor. The inverted ordering against the donor's (splitter ≫ model here; model ≫ splitter there) is an artifact of gold provenance: splitter-shaped gold crowns the splitter. The honest content of the 0.5074: against verbatim-style gold under a lexical matcher, a paraphrasing model lane loses roughly half its credit to wording and over-splitting — a matcher/gold property as much as a lane property.
- **What closes the acceptance at full fidelity:** `longmemeval_oracle.json` on disk (original turns as inputs). The harness takes `--data` in the derivative's schema; the oracle file would still leave gold splitter-shaped — fully independent gold does not exist in LongMemEval fact form anywhere in the estate, and the donor's gold provenance is not on disk. That residual is recorded, not smoothed.

## 6. Ladder boundary (ten-state)

WO-M06 after this unit: SPECIFIED yes · IMPLEMENTED yes (WO-M06) · **TEST-VERIFIED: the extraction-F1 leg of its acceptance is now measured for both lanes on the only LongMemEval data the estate holds, with the dataset boundary and the non-comparability of the donor numbers stated on the record** · INTEGRATION-VERIFIED no · SECURITY-VERIFIED no · PERFORMANCE-VERIFIED no · OPERATIONALLY-VERIFIED no · COMPLETE no. This receipt is TEST-VERIFIED evidence for M06 and nothing more; it awards no state above TEST-VERIFIED to anything. Census item D12 closes on this evidence; WO-M06's remaining open item is the full-fidelity LME run, blocked on the named missing input (`longmemeval_oracle.json`, not downloaded — flagged per brief).

Unsigned — the parent signs.
