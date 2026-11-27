# MSX-139 REPORT — Negative-control random-retrieval baseline in every bench report

- Order: MSX-139 (QUEUE-NEXT-1000 Q0133, Wave 6)
- Acceptance (verbatim): "random baseline R@10 <= 0.05 on v1 and printed beside the hybrid numbers."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was built

`crates/mneme-bench/src/runner.rs` — `random_baseline(scenarios)`:
for every question, 10 statement ids drawn uniformly at random from the
**whole set's** statement pool (all scenarios pooled — a retriever with
no scoping, no ranking signal, no temporal resolution), scored with the
same `score_question` as every real system. The sampler is a splitmix64
PRNG seeded by an FNV-1a hash of (scenario, question id): fully
deterministic, reproducible run-to-run (asserted in the test).

`crates/mneme-bench/src/main.rs` — `cmd_score` now runs the baseline on
every question-mode scored run and prints it beside the system's numbers:

```
random baseline (negative control): answerable top-1 …  mean recall@10 …%  (n=…)
```

and embeds it in the `--json` output as `random_baseline` (config,
mean_recall10, per-question records) beside the system's own records.

## Acceptance check

- Expected value on v1 by construction: pool = 343 statements, 10 draws
  → E[recall@10] ≈ 10/343 ≈ 0.029 ≤ 0.05.
- Integration test `random_baseline_r10_within_budget_on_v1`
  (`crates/mneme-bench/tests/msx_wave6.rs`) loads the frozen v1 set,
  runs the baseline, and asserts mean recall@10 ≤ 0.05, plus
  run-to-run determinism.
- Test run: EVIDENCE PENDING (see the wave-6 partD file — the box's exec
  write layer was in an EPERM outage during this lane; run outcome and
  the printed-beside-the-hybrid demonstration are recorded there).

Verdict: **PENDING-RUN** (implementation complete; measured evidence in the part file)
