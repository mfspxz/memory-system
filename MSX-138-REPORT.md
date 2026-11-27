# MSX-138 — Stratified metric reporting by question type in mneme-bench

- Acceptance (verbatim): "temporal, multi-hop, negation, and entity-dense strata each reported with n and a CI."
- What was built: `stratified` subcommand in `crates/mneme-bench/src/main.rs` over an existing bench result joined to the frozen set. Strata are deterministic tags (a question may carry several): temporal = type current|past; multi-hop = type multi; negation = type absent or a negation token in the text; entity-dense = ≥2 distinct capitalised entity tokens in the text. Each stratum reports n, top-1 with a Wilson 95% CI, and mean recall@10 with a bootstrap 95% CI (answerable subset; `mean_bootstrap_ci` in `stats.rs`).
- Run: hybrid on Blind-Estate v1 (`results/estate-v1_hybrid_question.json`; log `queue-exec-evidence/msx138/run.log`, JSON `queue-exec-evidence/msx138/stratified.json`):
  - temporal: n=131, top1 62.6% [54.1–70.4] (82/131), recall@10 0.8092 [0.7405–0.8740]
  - multi-hop: n=36, top1 55.6% [39.6–70.5] (20/36), recall@10 0.7153 [0.6042–0.8194]
  - negation: n=26, top1 0.0% [0.0–12.9] (0/26), recall@10 n=1 — the stratum is 25 absent-type questions (top-1 is undefined for them in the harness's own convention; they are scored on empty-result rate) plus 1 token-matched answerable question; reported as measured, not smoothed.
  - entity-dense: n=56, top1 62.5% [49.4–74.0] (35/56), recall@10 0.8958 [0.8125–0.9688] (n=48)
- Verdict: EXECUTED — all four named strata reported with n and a CI.
