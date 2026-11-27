# MSX-151 REPORT — Stale-first regression alarm in mneme-bench

- Order: MSX-151 (QUEUE-NEXT-1000 Q0144, Wave 6)
- Acceptance (verbatim): "the harness fails any run whose v1 stale-first exceeds 6.0%."
- Executed: 2026-11-24 (queue-exec wave-6 partD lane)

## What was built

- `crates/mneme-bench/src/runner.rs`: `stale_first_rate(qs)` and
  `stale_first_alarm(qs)` with the budget constant
  `V1_STALE_FIRST_BUDGET = 0.06`. The alarm fires strictly above 6.0%
  ("exceeds"); exactly 6.0% passes.
- `crates/mneme-bench/src/main.rs` (`cmd_score`): after scoring (and
  after the JSON is written, so the failing run's records survive), if
  the set's verified freeze hash is the frozen Blind-Estate v1 hash
  (`d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a`)
  and the alarm fires, the harness prints
  `STALE-FIRST ALARM (MSX-151): v1 stale-first …% exceeds the 6.0% budget — run FAILED`
  and exits with code 3. Keying on the freeze hash means no other set
  can trip it, and an edited v1 fails the freeze check before scoring.
- Unit/integration proof (`crates/mneme-bench/tests/msx_wave6.rs`,
  `stale_first_alarm_boundary`): 5/84 = 5.95% (the frozen WO-M04 level)
  → no alarm; exactly 3/50 = 6.0% → no alarm; 6/84 = 7.1% → alarm fires
  carrying the rate; no stale-bearing questions → no verdict.

## Expected behaviour on the frozen set

- `hybrid` on v1 (stale-first 5/84 = 5.95%): passes, exit 0.
- `sim` on v1 (stale-first 37/84 = 44.0%): the alarm fires, exit 3 —
  the floor baselines now fail the harness on v1, which is the point
  of a regression alarm set at the pipeline-of-record's level.

## Evidence

- Demonstration runs: EVIDENCE PENDING (see the wave-6 partD file —
  the box's exec write layer was in an EPERM outage during this lane;
  run outcomes are recorded there).

Verdict: **PENDING-RUN** (implementation + boundary tests complete; live demonstrations in the part file)
