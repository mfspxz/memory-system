# MSX-132 — Paired bootstrap significance testing in mneme-bench

- Acceptance (verbatim): "the report emits a p-value and 95% CI per metric (brainstorm wave, adapted to the bench harness)."
- What was built: `paired_bootstrap` in `crates/mneme-bench/src/stats.rs` (deterministic xorshift64* resampling — same seed, byte-identical result; unit test `paired_bootstrap_deterministic_and_sane` passes) and a `paired-bootstrap A.json B.json` subcommand in `crates/mneme-bench/src/main.rs` that pairs two bench result files by (scenario, question id) and emits, per metric: A rate, B rate, mean paired difference, 95% bootstrap CI, two-sided bootstrap p-value (10,000 resamples).
- Run: MNEME hybrid vs Mem0 on Blind-Estate v1 (`results/estate-v1_hybrid_question.json` vs `results/estate-v1_mem0_question.json`, 192 paired questions; log `queue-exec-evidence/msx132/run2.log`, JSON `queue-exec-evidence/msx132/paired-bootstrap.json`):
  - top1: A 0.5312 vs B 0.3906, diff +0.1406, 95% CI [+0.0469, +0.2344], **p=0.0050**
  - top3: A 0.6823 vs B 0.7188, diff −0.0365, 95% CI [−0.1042, +0.0312], p=0.3332
  - hit@10 (n=167 answerable): A 0.8323 vs B 0.9401, diff −0.1078, 95% CI [−0.1737, −0.0479], p=0.0010
  - recall@10 (n=167): A 0.7889 vs B 0.9182, diff −0.1292, 95% CI [−0.1931, −0.0674], p=0.0000
- Note: rates are over the file's full question set (top1/top3 over all 192 incl. absent-type; hit/recall over the 167 answerable) — the pairing and the per-metric n are printed with the numbers. Consistent with WO-M15's column: hybrid wins top-1 significantly; Mem0 wins recall depth significantly.
- Verdict: EXECUTED — p-value and 95% CI emitted per metric.
