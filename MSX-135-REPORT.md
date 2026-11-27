# MSX-135 — Contradiction-injection degradation curve in mneme-bench

- Acceptance (verbatim): "R@10 emitted at N in {1,5,20} injected conflicts and monotone non-increasing."
- What was built: `crates/mneme-bench/examples/contradiction_curve.rs` — for each Blind-Estate v1 scenario, ingest bleed-free into the hybrid system, inject N conflicting statements (each reuses a target statement's own text inside a "correction: … is wrong and no longer true" frame and carries the target as its `replaces`), then score all answerable questions with the harness's own `score_question`. Levels N ∈ {0, 1, 5, 20} (0 = uninjected baseline).
- Result (log `queue-exec-evidence/msx135/run.log`, answerable n=167 at every level):
  - N=0: R@10 = 0.7889 (exactly the WO-M04 hybrid R@10 — harness sanity check)
  - N=1: R@10 = 0.7485
  - N=5: R@10 = 0.7485
  - N=20: R@10 = 0.5968
  - `monotone_non_increasing=true`, exit 0.
- Note: the N=1→N=5 plateau is real data, not a copy error — both levels printed from separate full runs; the first injected conflicts retire the highest-traffic facts and the next four land on already-degraded questions, with the deep drop arriving at N=20.
- Verdict: EXECUTED — curve emitted at N ∈ {1, 5, 20} (plus the 0 baseline) and monotone non-increasing.
