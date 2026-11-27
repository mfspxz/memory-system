#!/usr/bin/env bash
# reproduce.sh — MSX-137: pinned reproduction of the full
# Blind-Estate v1 benchmark (hybrid system, question mode).
#
# Pins:
#   * toolchain: rustc 1.99.0 (b940084d7 2026-09-28) — asserted
#     against `rustc --version` before anything runs. The repo
#     rust-toolchain.toml names channel 1.99.0; on this box that
#     named toolchain's rustc manifest was damaged by a rustup
#     auto-sync rollback (2026-11-24), so the identical `stable`
#     toolchain (same version string, asserted below) is used
#     unless RUSTUP_TOOLCHAIN is already set by the caller.
#   * dataset: blind-estate/v1/test.json sha256 pinned below
#     and checked before every run (the set is frozen;
#     FREEZE.json in the same directory carries the same hash).
#   * seeds: the harness is deterministic — the hybrid system's
#     encoder is the hashed-ngram-v1 deterministic embedder and
#     no RNG is consulted anywhere in the score path, so there
#     is no seed to vary. (The only RNG in mneme-bench is the
#     explicitly seeded bootstrap in stats.rs, not used here.)
#
# Proof: the benchmark runs twice into the same output path;
# the two results.json files must be byte-identical (sha256
# equal), or this script exits non-zero.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"
export CARGO_NET_OFFLINE=true

PINNED_RUSTC="rustc 1.99.0 (b940084d7 2026-09-28)"
PINNED_SET_SHA256="d84c6314b5dd799bdd9f8731b8ab425f1c4ebe0dfaa753184ab19989a25da00a"
SET="blind-estate/v1/test.json"
OUT_DIR="queue-exec-evidence/msx137"
mkdir -p "$OUT_DIR" .tmp

actual_rustc="$(rustc --version)"
echo "rustc: $actual_rustc"
if [ "$actual_rustc" != "$PINNED_RUSTC" ]; then
  echo "TOOLCHAIN PIN MISMATCH: expected '$PINNED_RUSTC'" >&2
  exit 1
fi
actual_set_sha="$(sha256sum "$SET" | awk '{print $1}')"
echo "dataset $SET sha256: $actual_set_sha"
if [ "$actual_set_sha" != "$PINNED_SET_SHA256" ]; then
  echo "DATASET PIN MISMATCH: expected $PINNED_SET_SHA256" >&2
  exit 1
fi

export TMPDIR="$PWD/.tmp"
cargo build -p mneme-bench -j 1 --offline 2>&1 | tail -1
BENCH="${CARGO_TARGET_DIR:-./target}/debug/mneme-bench"

"$BENCH" score --set "$SET" --system hybrid --mode question --json "$OUT_DIR/results.json" > "$OUT_DIR/run1.log" 2>&1
sha1="$(sha256sum "$OUT_DIR/results.json" | awk '{print $1}')"
echo "run1 results.json sha256: $sha1"
"$BENCH" score --set "$SET" --system hybrid --mode question --json "$OUT_DIR/results.json" > "$OUT_DIR/run2.log" 2>&1
sha2="$(sha256sum "$OUT_DIR/results.json" | awk '{print $1}')"
echo "run2 results.json sha256: $sha2"
if [ "$sha1" != "$sha2" ]; then
  echo "REPRODUCIBILITY FAILURE: run hashes differ" >&2
  exit 1
fi
echo "REPRODUCE PASS: two runs byte-identical (sha256 $sha1)"
