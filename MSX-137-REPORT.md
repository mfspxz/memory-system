# MSX-137 — reproduce.sh (toolchain, seeds, dataset hashes pinned)

- Acceptance (verbatim): "two runs produce byte-identical results.json (sha256 equal)."
- Deliverable: `~/workspace/memory-system/reproduce.sh` — pins and asserts before running:
  - Toolchain: `rustc 1.99.0 (b940084d7 2026-09-28)`, asserted against `rustc --version`. The repo's `rust-toolchain.toml` names channel 1.99.0, whose rustc manifest on this box was damaged by a rustup auto-sync rollback on 2026-11-24 (see the script header); the script therefore defaults `RUSTUP_TOOLCHAIN=stable` — the identical version string, enforced by the assert — unless the caller sets it.
  - Dataset: `blind-estate/v1/test.json` sha256 pinned to `d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a` and checked before the runs.
  - Seeds: the score path is deterministic (hashed-ngram-v1 encoder, no RNG consulted) — documented in the script; the only RNG in the harness is the explicitly seeded bootstrap, not used here.
- Run (log `queue-exec-evidence/msx137-run.log`): the full benchmark (hybrid, question mode, Blind-Estate v1) ran twice into the same `results.json` path:
  - run1 sha256 `cab6adf12402e67cfc75362aca9efa2ddde7cf96cfe1e1f9ea0caad2142fd324`
  - run2 sha256 `cab6adf12402e67cfc75362aca9efa2ddde7cf96cfe1e1f9ea0caad2142fd324`
  - **REPRODUCE PASS — byte-identical**, exit 0.
- Verdict: EXECUTED — acceptance met exactly.
