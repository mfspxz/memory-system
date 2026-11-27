# MSX-115 — Measure consolidation's effect on Blind-Estate v1 top-1

- Order: QUEUE-NEXT-1000 Q0109 · MSX-115 (Memory System, expansion wave 1)
- Acceptance (verbatim): "before/after top-1 recorded (the acceptance WO-M14 explicitly did not claim)."
- Verdict: **BLOCKED** — measurement harness implemented; the runs could not execute (environment, exact missing input below). No before/after numbers are claimed.
- Executed: 2026-11-24, queue-exec wave-5 part-B lane.

## Live-status re-check (2026-11-24 ~06:30 PST)

- Board mirror: MSX-115 Status=QUEUED. Ledger: no MSX-115 entry.

## What was implemented (in the tree, unverified)

A new bench system `hybrid-consol` in `crates/mneme-bench/src/systems.rs`
(deps `mneme-consolidate` + `mneme-spine` added to `crates/mneme-bench/Cargo.toml`),
modelled on WO-M04B's `hybrid-reopen`: per scenario it ingests with the frozen
hybrid config, then at the first search it (a) saves the index state and drops
the ingesting index, (b) opens the scenario spine directly and runs one
`mneme_consolidate::Consolidator::run_pass` (verifier/lessons absent;
caller knob `slot_change_threshold = 2`), printing a `CONSOL-PASS` line per
scenario with the pass's contestation/duplicate/lesson-candidate/recheck
counts, and (c) reopens the index, restores the saved state over the
consolidated spine, and serves every search from the restored read model.
Before = the existing `hybrid` system on the same set (frozen reference:
top-1 102/167 = 61.1% per `results/estate-v1_hybrid_question.json`,
verifier-recomputed in BUILD-STATE Census 1/2).

## Exact missing input / recovery commands

The exec sandbox's write layer failed estate-wide mid-run at ~14:5xZ and
had not recovered after ~45 min of probing (14 cycles): new-file creation
returns EPERM on every probed path (`~/workspace`, `~/workspace/memory-system`,
its `.tmp` and `target` dirs) while appends succeed and `df` shows 111G free —
the overlay outage documented in AGENTS.md (2026-11-20/21 lessons; known cure
is the outage clearing or VM replacement). Cargo cannot create artifacts, so
neither score run could execute. On recovery, run exactly:

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.97.0-x86_64-unknown-linux-gnu
export CARGO_TARGET_DIR=~/workspace/memory-system/.tmp/msx-target TMPDIR=~/workspace/memory-system/.tmp/msx
cd ~/workspace/memory-system
cargo run -p mneme-bench -j 1 --offline -- score --set blind-estate/v1/test.json --system hybrid       --mode question --json results/msx115-before.json
cargo run -p mneme-bench -j 1 --offline -- score --set blind-estate/v1/test.json --system hybrid-consol --mode question --json results/msx115-after.json
```

(The pinned 1.99.0 toolchain is damaged — "missing manifest in toolchain
'1.99.0-x86_64-unknown-linux-gnu'" — hence 1.97.0; the shared target dir was
lock-piled by ~12 lanes, hence the private target dir.) Then record both
top-1 rates and the summed CONSOL-PASS counts in this report and flip the
verdict. Expected shape (NOT a result): consolidation files only link
assertions and queue entries and never re-states a fact, so any nonzero
delta would itself be a finding to investigate, not to smooth over.
